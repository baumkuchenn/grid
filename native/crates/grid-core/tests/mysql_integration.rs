//! MySQL integration tests. Ignored by default; run with a disposable database:
//!
//! ```text
//! GRID_TEST_MYSQL_URL='mysql://root:root@127.0.0.1:3306/grid_test' \
//!   cargo test -p grid-core -- --ignored
//! ```

use grid_core::{
    describe_table_for_database, execute_action, get_schema_overview, quote_mysql_identifier,
    run_describe_table, run_query, run_show_indexes, run_table_page, run_table_page_for_database,
    show_indexes_for_database, test_connection, CellValue, ConnectionProfile, FilterOperator,
    PageRequest, PoolManager, SortSpec, TableFilter,
};

struct Target {
    host: String,
    port: u16,
    user: String,
    password: Option<String>,
    database: String,
}

fn target_from_env() -> Option<Target> {
    let raw = std::env::var("GRID_TEST_MYSQL_URL").ok()?;
    let rest = raw
        .strip_prefix("mysql://")
        .expect("GRID_TEST_MYSQL_URL must start with mysql://");
    let (authority, database) = match rest.split_once('/') {
        Some((authority, database)) => (authority, database.to_string()),
        None => (rest, String::new()),
    };
    assert!(
        !database.is_empty(),
        "GRID_TEST_MYSQL_URL must include a disposable database name"
    );

    let (userinfo, hostport) = match authority.rsplit_once('@') {
        Some((userinfo, hostport)) => (userinfo, hostport),
        None => ("root", authority),
    };
    let (user, password) = match userinfo.split_once(':') {
        Some((user, password)) => (user.to_string(), Some(password.to_string())),
        None => (userinfo.to_string(), None),
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((host, port)) => (
            host.to_string(),
            port.parse().expect("invalid port in GRID_TEST_MYSQL_URL"),
        ),
        None => (hostport.to_string(), 3306),
    };

    Some(Target {
        host,
        port,
        user,
        password,
        database,
    })
}

async fn run_query_ok(pool: &sqlx::MySqlPool, sql: &str) -> grid_core::QueryResult {
    run_query(pool, sql).await.expect("query failed")
}

#[tokio::test]
#[ignore = "requires GRID_TEST_MYSQL_URL pointing at a disposable MySQL 8 database"]
async fn connect_schema_page_query_action_roundtrip() {
    let target = target_from_env().expect("set GRID_TEST_MYSQL_URL to run integration tests");
    let profile = ConnectionProfile {
        id: format!("phase1-integration-{}", std::process::id()),
        name: "Phase 1 integration".to_string(),
        host: target.host,
        port: target.port,
        user: target.user,
        database: Some(target.database.clone()),
    };
    let manager = PoolManager::new();
    let pool = manager
        .pool(&profile, target.password.as_deref(), None)
        .await
        .expect("connect failed");

    assert!(test_connection(&pool).await);
    assert!(
        manager
            .test_connection(&profile, target.password.as_deref(), None)
            .await
    );
    assert!(manager.check_cached_connection(&profile, None).await);

    // Unsaved-profile probe (Phase 2 test button): throwaway connection,
    // returns server version, does not populate the pool cache.
    let version = manager
        .probe_connection(&profile, target.password.as_deref(), None)
        .await
        .expect("probe failed");
    assert!(!version.is_empty());
    assert!(manager
        .probe_connection(&profile, Some("definitely-wrong-password"), None)
        .await
        .is_err());

    let table = format!("_grid_core_phase1_test_{}", std::process::id());
    let quoted = quote_mysql_identifier(&table);

    execute_action(&pool, &format!("DROP TABLE IF EXISTS {quoted}"), false)
        .await
        .unwrap();
    execute_action(
        &pool,
        &format!(
            "CREATE TABLE {quoted} (
                id INT UNSIGNED NOT NULL PRIMARY KEY,
                name VARCHAR(50) NOT NULL,
                amount DECIMAL(10,2) NULL,
                note TEXT NULL,
                payload BLOB NULL,
                meta JSON NULL,
                created_at DATETIME NULL,
                happened_at TIMESTAMP NULL,
                day DATE NULL,
                at_time TIME NULL
            )"
        ),
        false,
    )
    .await
    .unwrap();

    execute_action(
        &pool,
        &format!(
            "INSERT INTO {quoted}
                (id, name, amount, note, payload, meta, created_at, happened_at, day, at_time)
             VALUES
                (1, 'Aki', 12.50, 'first', X'68656C6C6F',
                 JSON_OBJECT('a', 1), '2026-12-21 09:30:00',
                 '2026-12-21 09:30:00', '2026-12-21', '09:30:00'),
                (2, 'O''Hara', NULL, NULL, X'FFFE', NULL, NULL, NULL, NULL, NULL),
                (3, 'Budi', 99.95, 'third', X'776F726C64',
                 JSON_OBJECT('b', 2), '2026-12-20 08:15:00',
                 '2026-12-20 08:15:00', '2026-12-20', '08:15:00')"
        ),
        false,
    )
    .await
    .unwrap();

    // Schema overview includes the fixture database and table.
    let overview = get_schema_overview(&pool).await.unwrap();
    let database = overview
        .databases
        .iter()
        .find(|database| database.name == target.database)
        .expect("fixture database missing from schema overview");
    assert!(database.tables.contains(&table));

    // Arbitrary query decodes typed cells with Flutter display semantics.
    let result = run_query_ok(
        &pool,
        &format!(
            "SELECT id, name, amount, note, payload, meta, created_at, happened_at, day, at_time
             FROM {quoted} ORDER BY id"
        ),
    )
    .await;
    assert_eq!(result.columns.len(), 10);
    assert_eq!(
        result
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .collect::<Vec<_>>(),
        [
            "id",
            "name",
            "amount",
            "note",
            "payload",
            "meta",
            "created_at",
            "happened_at",
            "day",
            "at_time"
        ]
    );
    assert_eq!(result.rows.len(), 3);

    let first = &result.rows[0];
    assert_eq!(first[0], CellValue::UInt(1));
    assert_eq!(first[1], CellValue::Text("Aki".to_string()));
    assert!(matches!(&first[2], CellValue::Decimal(value) if value == "12.50"));
    assert_eq!(first[3], CellValue::Text("first".to_string()));
    assert_eq!(first[4], CellValue::Bytes(b"hello".to_vec()));
    assert_eq!(first[4].display(), "hello");
    assert!(matches!(&first[5], CellValue::Json(value) if value.contains("\"a\"")));
    assert_eq!(first[6].display(), "2026-12-21 09:30:00");
    assert!(matches!(&first[7], CellValue::DateTime(value) if !value.is_empty()));
    assert!(first[7].display().starts_with("2026-12-2"));
    assert_eq!(first[8], CellValue::Date("2026-12-21".to_string()));
    assert_eq!(first[9].display(), "09:30:00");

    let second = &result.rows[1];
    assert_eq!(second[0], CellValue::UInt(2));
    assert_eq!(second[1], CellValue::Text("O'Hara".to_string()));
    assert_eq!(second[2], CellValue::Null);
    assert_eq!(second[3], CellValue::Null);
    assert_eq!(second[4].display(), "[BLOB]");
    assert_eq!(second[5], CellValue::Null);

    // Paged table browsing with active + inactive filters and server-side sort.
    let request = PageRequest {
        database: target.database.clone(),
        table: table.clone(),
        offset: 0,
        limit: 1,
        sort: Some(SortSpec::new("id", false)),
        filters: vec![
            TableFilter::new("note", FilterOperator::IsNotNull, ""),
            TableFilter::new("name", FilterOperator::Contains, ""),
        ],
    };
    let page = run_table_page(&pool, &request).await.unwrap();
    assert_eq!(page.total_rows, 2);
    assert_eq!(page.result.rows.len(), 1);
    assert_eq!(page.result.rows[0][0], CellValue::UInt(3));

    // Profile/database wrapper resolves the cached pool without reconnecting.
    let page_via_profile = run_table_page_for_database(
        &manager,
        &profile,
        target.password.as_deref(),
        &target.database,
        &request,
    )
    .await
    .unwrap();
    assert_eq!(page_via_profile.total_rows, 2);
    assert_eq!(page_via_profile.result.rows[0][0], CellValue::UInt(3));

    // Read-only schema inspector queries: DESCRIBE + SHOW INDEX.
    let described = run_describe_table(&pool, &table).await.unwrap();
    let field_index = described
        .columns
        .iter()
        .position(|column| column.name == "Field")
        .expect("DESCRIBE must include Field");
    let described_fields: Vec<String> = described
        .rows
        .iter()
        .map(|row| row[field_index].display())
        .collect();
    assert_eq!(
        described_fields,
        [
            "id",
            "name",
            "amount",
            "note",
            "payload",
            "meta",
            "created_at",
            "happened_at",
            "day",
            "at_time"
        ]
    );
    let described_via_profile = describe_table_for_database(
        &manager,
        &profile,
        target.password.as_deref(),
        &target.database,
        &table,
    )
    .await
    .unwrap();
    assert_eq!(described_via_profile.rows.len(), described.rows.len());

    let indexes = run_show_indexes(&pool, &table).await.unwrap();
    assert!(!indexes.rows.is_empty());
    let key_name_index = indexes
        .columns
        .iter()
        .position(|column| column.name == "Key_name")
        .expect("SHOW INDEX must include Key_name");
    assert!(indexes
        .rows
        .iter()
        .any(|row| row[key_name_index].display() == "PRIMARY"));
    let indexes_via_profile = show_indexes_for_database(
        &manager,
        &profile,
        target.password.as_deref(),
        &target.database,
        &table,
    )
    .await
    .unwrap();
    assert_eq!(indexes_via_profile.rows.len(), indexes.rows.len());

    // Execute action with FK toggle on one connection.
    let affected = execute_action(
        &pool,
        &format!("UPDATE {quoted} SET note = 'updated' WHERE id = 2"),
        true,
    )
    .await
    .unwrap();
    assert_eq!(affected, 1);

    let updated = run_query(&pool, &format!("SELECT note FROM {quoted} WHERE id = 2"))
        .await
        .unwrap();
    assert_eq!(updated.rows[0][0], CellValue::Text("updated".to_string()));

    execute_action(&pool, &format!("DROP TABLE IF EXISTS {quoted}"), false)
        .await
        .unwrap();

    // Synchronous detach (used when leaving the workspace) forgets the pool
    // immediately; the caller closes the returned handles off the UI thread.
    let detached = manager.take_profile(&profile.id);
    assert_eq!(detached.len(), 1);
    assert!(manager.cached_pool(&profile, None).await.is_none());
    assert!(!manager.check_cached_connection(&profile, None).await);
    for pool in detached {
        pool.close().await;
    }
    manager.close_all().await;
}
