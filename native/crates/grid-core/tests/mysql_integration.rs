//! MySQL integration tests. Ignored by default; run with a disposable database:
//!
//! ```text
//! GRID_TEST_MYSQL_URL='mysql://root:root@127.0.0.1:3306/grid_test' \
//!   cargo test -p grid-core -- --ignored
//! ```

use grid_core::{
    clone_table_for_database, create_database_for_server, create_table_for_database,
    delete_rows_for_database, describe_table_for_database, drop_database_for_server,
    drop_table_for_database, execute_action, get_schema_overview, insert_row_for_database,
    quote_mysql_identifier, rename_database_for_server, run_describe_table, run_query,
    run_query_cancellable, run_query_for_database, run_show_indexes, run_table_page,
    run_table_page_for_database, show_indexes_for_database, test_connection,
    truncate_table_for_database, update_cell_for_database, CellUpdate, CellValue,
    ConnectionProfile, CoreError, EditValue, FilterOperator, PageRequest, PoolManager, SortSpec,
    TableFilter,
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

#[tokio::test]
#[ignore = "requires GRID_TEST_MYSQL_URL pointing at a disposable MySQL 8 database"]
async fn mutation_and_ddl_roundtrip() {
    let target = target_from_env().expect("set GRID_TEST_MYSQL_URL to run integration tests");
    let pid = std::process::id();
    let profile = ConnectionProfile {
        id: format!("phase5-integration-{pid}"),
        name: "Phase 5 integration".to_string(),
        host: target.host,
        port: target.port,
        user: target.user,
        database: Some(target.database.clone()),
    };
    let manager = PoolManager::new();
    let password = target.password.as_deref();
    let server_pool = manager
        .pool(&profile, password, None)
        .await
        .expect("connect failed");

    let old_db = format!("_grid_phase5_old_{pid}");
    let new_db = format!("_grid_phase5_new_{pid}");
    for db in [&old_db, &new_db] {
        execute_action(
            &server_pool,
            &format!("DROP DATABASE IF EXISTS {}", quote_mysql_identifier(db)),
            false,
        )
        .await
        .unwrap();
    }

    create_database_for_server(&manager, &profile, password, &old_db)
        .await
        .unwrap();
    create_table_for_database(&manager, &profile, password, &old_db, "created_default")
        .await
        .unwrap();
    let db_pool = manager
        .pool(&profile, password, Some(&old_db))
        .await
        .expect("database pool");
    let described =
        describe_table_for_database(&manager, &profile, password, &old_db, "created_default")
            .await
            .unwrap();
    let field_index = described
        .columns
        .iter()
        .position(|column| column.name == "Field")
        .expect("DESCRIBE must include Field");
    assert_eq!(described.rows.len(), 1);
    assert_eq!(described.rows[0][field_index].display(), "id");

    execute_action(
        &db_pool,
        "CREATE TABLE items (
            id INT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
            name VARCHAR(80) NOT NULL,
            note TEXT NULL,
            amount DECIMAL(10,2) NULL
        )",
        false,
    )
    .await
    .unwrap();
    execute_action(
        &db_pool,
        "CREATE TABLE parent (
            id INT PRIMARY KEY,
            label VARCHAR(20) NOT NULL
        )",
        false,
    )
    .await
    .unwrap();
    execute_action(
        &db_pool,
        "CREATE TABLE child (
            id INT PRIMARY KEY,
            parent_id INT NOT NULL,
            CONSTRAINT fk_child_parent FOREIGN KEY (parent_id) REFERENCES parent(id)
        )",
        false,
    )
    .await
    .unwrap();
    execute_action(&db_pool, "INSERT INTO parent VALUES (1, 'p')", false)
        .await
        .unwrap();
    execute_action(&db_pool, "INSERT INTO child VALUES (1, 1)", false)
        .await
        .unwrap();

    // Insert: empty inputs are omitted (auto-increment id, NULL amount) and
    // quotes/backslashes are escaped.
    let inserted = insert_row_for_database(
        &manager,
        &profile,
        password,
        &old_db,
        "items",
        &[
            ("id".into(), String::new()),
            ("name".into(), "Ada".into()),
            ("note".into(), "O'Brien\\path".into()),
            ("amount".into(), String::new()),
        ],
    )
    .await
    .unwrap();
    assert_eq!(inserted, 1);
    assert_eq!(
        insert_row_for_database(
            &manager,
            &profile,
            password,
            &old_db,
            "items",
            &[
                ("name".into(), "Grace".into()),
                ("note".into(), String::new()),
                ("amount".into(), "12.50".into()),
            ],
        )
        .await
        .unwrap(),
        1
    );
    execute_action(
        &db_pool,
        "INSERT INTO items (name, note, amount) VALUES ('Linus', NULL, NULL)",
        false,
    )
    .await
    .unwrap();

    let page = run_table_page_for_database(
        &manager,
        &profile,
        password,
        &old_db,
        &PageRequest {
            database: old_db.clone(),
            table: "items".into(),
            offset: 0,
            limit: 50,
            sort: Some(SortSpec::new("id", true)),
            filters: Vec::new(),
        },
    )
    .await
    .unwrap();
    assert_eq!(page.total_rows, 3);
    assert_eq!(
        page.result.rows[0][2],
        CellValue::Text("O'Brien\\path".to_string())
    );
    assert_eq!(page.result.rows[1][2], CellValue::Null);
    assert_eq!(page.result.rows[2][2], CellValue::Null);

    let columns: Vec<String> = page
        .result
        .columns
        .iter()
        .map(|column| column.name.clone())
        .collect();

    // Update a text cell matched by the full original row.
    let first_row = page.result.rows[0].clone();
    let affected = update_cell_for_database(
        &manager,
        &profile,
        password,
        &CellUpdate {
            database: old_db.clone(),
            table: "items".into(),
            column: "note".into(),
            new_value: EditValue::Text("updated 'quote' \\ path".into()),
            columns: columns.clone(),
            original_row: first_row,
        },
    )
    .await
    .unwrap();
    assert_eq!(affected, 1);

    // Update a NULL cell (row with NULL note) using NULL-safe row matching,
    // then set it back to NULL explicitly.
    let null_row = page.result.rows[2].clone();
    assert_eq!(null_row[2], CellValue::Null);
    let affected = update_cell_for_database(
        &manager,
        &profile,
        password,
        &CellUpdate {
            database: old_db.clone(),
            table: "items".into(),
            column: "note".into(),
            new_value: EditValue::Text("filled".into()),
            columns: columns.clone(),
            original_row: null_row.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(affected, 1);
    let mut filled_row = null_row;
    filled_row[2] = CellValue::Text("filled".into());
    let affected = update_cell_for_database(
        &manager,
        &profile,
        password,
        &CellUpdate {
            database: old_db.clone(),
            table: "items".into(),
            column: "note".into(),
            new_value: EditValue::Null,
            columns: columns.clone(),
            original_row: filled_row,
        },
    )
    .await
    .unwrap();
    assert_eq!(affected, 1);

    let page = run_table_page_for_database(
        &manager,
        &profile,
        password,
        &old_db,
        &PageRequest {
            database: old_db.clone(),
            table: "items".into(),
            offset: 0,
            limit: 50,
            sort: Some(SortSpec::new("id", true)),
            filters: Vec::new(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        page.result.rows[0][2],
        CellValue::Text("updated 'quote' \\ path".to_string())
    );
    assert_eq!(page.result.rows[2][2], CellValue::Null);

    // Delete one selected row via full-row match, then the remaining two.
    let one_deleted = delete_rows_for_database(
        &manager,
        &profile,
        password,
        &old_db,
        "items",
        &columns,
        &[page.result.rows[1].clone()],
    )
    .await
    .unwrap();
    assert_eq!(one_deleted, 1);
    let remaining = run_table_page_for_database(
        &manager,
        &profile,
        password,
        &old_db,
        &PageRequest {
            database: old_db.clone(),
            table: "items".into(),
            offset: 0,
            limit: 50,
            sort: Some(SortSpec::new("id", true)),
            filters: Vec::new(),
        },
    )
    .await
    .unwrap();
    assert_eq!(remaining.total_rows, 2);
    let deleted = delete_rows_for_database(
        &manager,
        &profile,
        password,
        &old_db,
        "items",
        &columns,
        &remaining.result.rows,
    )
    .await
    .unwrap();
    assert_eq!(deleted, 2);

    // Clone structure + data, clone structure only, truncate with FK toggle off.
    execute_action(
        &db_pool,
        "INSERT INTO items (name, note, amount) VALUES ('Aki', 'note', 1.25)",
        false,
    )
    .await
    .unwrap();
    clone_table_for_database(
        &manager,
        &profile,
        password,
        &old_db,
        "items",
        "items_copy",
        true,
    )
    .await
    .unwrap();
    clone_table_for_database(
        &manager,
        &profile,
        password,
        &old_db,
        "items",
        "items_struct",
        false,
    )
    .await
    .unwrap();
    let copied = run_table_page_for_database(
        &manager,
        &profile,
        password,
        &old_db,
        &PageRequest {
            database: old_db.clone(),
            table: "items_copy".into(),
            offset: 0,
            limit: 50,
            sort: None,
            filters: Vec::new(),
        },
    )
    .await
    .unwrap();
    assert_eq!(copied.total_rows, 1);
    let struct_only = run_table_page_for_database(
        &manager,
        &profile,
        password,
        &old_db,
        &PageRequest {
            database: old_db.clone(),
            table: "items_struct".into(),
            offset: 0,
            limit: 50,
            sort: None,
            filters: Vec::new(),
        },
    )
    .await
    .unwrap();
    assert_eq!(struct_only.total_rows, 0);
    let struct_columns =
        describe_table_for_database(&manager, &profile, password, &old_db, "items_struct")
            .await
            .unwrap();
    assert_eq!(struct_columns.rows.len(), 4);

    truncate_table_for_database(&manager, &profile, password, &old_db, "items_copy", true)
        .await
        .unwrap();
    let truncated = run_table_page_for_database(
        &manager,
        &profile,
        password,
        &old_db,
        &PageRequest {
            database: old_db.clone(),
            table: "items_copy".into(),
            offset: 0,
            limit: 50,
            sort: None,
            filters: Vec::new(),
        },
    )
    .await
    .unwrap();
    assert_eq!(truncated.total_rows, 0);

    // Drop a parent table while FK checks are off on one connection.
    drop_table_for_database(&manager, &profile, password, &old_db, "parent", true)
        .await
        .unwrap();
    drop_table_for_database(&manager, &profile, password, &old_db, "items_copy", true)
        .await
        .unwrap();

    // Rename database: creates the new schema, moves every table, drops old.
    let overview = get_schema_overview(&db_pool).await.unwrap();
    let tables = overview
        .databases
        .iter()
        .find(|database| database.name == old_db)
        .map(|database| database.tables.clone())
        .expect("old database missing");
    assert!(!tables.is_empty());
    rename_database_for_server(&manager, &profile, password, &old_db, &new_db, &tables)
        .await
        .unwrap();
    let overview = get_schema_overview(&db_pool).await.unwrap();
    assert!(overview
        .databases
        .iter()
        .all(|database| database.name != old_db));
    assert!(overview
        .databases
        .iter()
        .any(|database| database.name == new_db));

    let renamed_page = run_table_page_for_database(
        &manager,
        &profile,
        password,
        &new_db,
        &PageRequest {
            database: new_db.clone(),
            table: "items".into(),
            offset: 0,
            limit: 50,
            sort: None,
            filters: Vec::new(),
        },
    )
    .await
    .unwrap();
    assert_eq!(renamed_page.total_rows, 1);

    drop_database_for_server(&manager, &profile, password, &new_db)
        .await
        .unwrap();
    assert!(manager.cached_pool(&profile, None).await.is_some());
    manager.close_all().await;
}

#[tokio::test]
#[ignore = "requires GRID_TEST_MYSQL_URL pointing at a disposable MySQL 8 database"]
async fn query_editor_roundtrip_and_cancel() {
    let target = target_from_env().expect("set GRID_TEST_MYSQL_URL to run integration tests");
    let profile = ConnectionProfile {
        id: format!("phase6-integration-{}", std::process::id()),
        name: "Phase 6 integration".to_string(),
        host: target.host.clone(),
        port: target.port,
        user: target.user.clone(),
        database: Some(target.database.clone()),
    };
    let manager = PoolManager::new();
    let pool = manager
        .pool(&profile, target.password.as_deref(), None)
        .await
        .expect("connect failed");

    let table = format!("_grid_query_phase6_{}", std::process::id());
    let quoted = quote_mysql_identifier(&table);
    execute_action(&pool, &format!("DROP TABLE IF EXISTS {quoted}"), false)
        .await
        .unwrap();

    // DDL through the arbitrary-query path: no columns, zero affected rows.
    let created = run_query(
        &pool,
        &format!(
            "CREATE TABLE {quoted} (
                id INT UNSIGNED NOT NULL PRIMARY KEY,
                name VARCHAR(50) NOT NULL
            )"
        ),
    )
    .await
    .unwrap();
    assert!(created.columns.is_empty());
    assert!(created.rows.is_empty());
    assert_eq!(created.affected_rows, 0);

    // DML reports affected rows instead of an empty result set.
    let inserted = run_query(
        &pool,
        &format!("INSERT INTO {quoted} (id, name) VALUES (1, 'Aki'), (2, 'Budi')"),
    )
    .await
    .unwrap();
    assert!(inserted.columns.is_empty());
    assert_eq!(inserted.affected_rows, 2);

    // SELECT collects the full result (no silent limit) with typed cells.
    let selected = run_query(&pool, &format!("SELECT id, name FROM {quoted} ORDER BY id"))
        .await
        .unwrap();
    assert_eq!(selected.columns.len(), 2);
    assert_eq!(selected.rows.len(), 2);
    assert_eq!(selected.affected_rows, 0);
    assert_eq!(selected.rows[1][1], CellValue::Text("Budi".to_string()));

    let updated = run_query(
        &pool,
        &format!("UPDATE {quoted} SET name = 'Budi2' WHERE id = 2"),
    )
    .await
    .unwrap();
    assert_eq!(updated.affected_rows, 1);

    let deleted = run_query(&pool, &format!("DELETE FROM {quoted} WHERE id = 2"))
        .await
        .unwrap();
    assert_eq!(deleted.affected_rows, 1);

    // The profile/database wrapper runs against the resolved pool.
    let via_profile = run_query_for_database(
        &manager,
        &profile,
        target.password.as_deref(),
        Some(&target.database),
        &format!("SELECT COUNT(*) FROM {quoted}"),
    )
    .await
    .unwrap();
    assert_eq!(via_profile.rows.len(), 1);
    assert_eq!(via_profile.rows[0][0].display(), "1");

    // Errors surface the readable MySQL message.
    let missing_table = quote_mysql_identifier(&format!("{table}_missing"));
    let missing = format!("SELECT * FROM {missing_table}");
    let error = run_query(&pool, &missing).await.unwrap_err();
    let message = error.to_string();
    assert!(
        message.contains("1146") || message.contains("doesn't exist"),
        "expected a readable MySQL error, got: {message}"
    );

    // Cancellation abandons a running query promptly and the pool stays
    // usable (the connection the server was sleeping on is discarded).
    let (sender, mut receiver) = tokio::sync::watch::channel(false);
    let cancel_pool = pool.clone();
    let handle = tokio::spawn(async move {
        run_query_cancellable(&cancel_pool, "SELECT SLEEP(30)", &mut receiver).await
    });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    sender.send_replace(true);
    let joined = tokio::time::timeout(std::time::Duration::from_secs(5), handle)
        .await
        .expect("cancelled query did not stop")
        .expect("cancel task panicked");
    assert!(
        matches!(joined, Err(CoreError::Cancelled)),
        "expected Cancelled, got {joined:?}"
    );
    for _ in 0..5 {
        let ping = run_query(&pool, "SELECT 1 AS ok").await.unwrap();
        assert_eq!(ping.rows.len(), 1);
    }

    execute_action(&pool, &format!("DROP TABLE IF EXISTS {quoted}"), false)
        .await
        .unwrap();
    manager.close_all().await;
}
