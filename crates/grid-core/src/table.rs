use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::connection::{ConnectionProfile, PoolManager};
use crate::error::CoreResult;
use crate::query::{run_query, QueryResult};
use crate::sql::{
    build_describe_table_sql, build_show_index_sql, build_table_page_sql, TableFilter,
};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SortSpec {
    pub column: String,
    pub ascending: bool,
}

impl SortSpec {
    pub fn new(column: impl Into<String>, ascending: bool) -> Self {
        Self {
            column: column.into(),
            ascending,
        }
    }
}

/// Everything needed to load one table-browser page. `database` selects the
/// pool/connection; the SQL itself runs against the table in that database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageRequest {
    pub database: String,
    pub table: String,
    pub offset: i64,
    pub limit: i64,
    pub sort: Option<SortSpec>,
    pub filters: Vec<TableFilter>,
}

impl PageRequest {
    pub fn new(database: impl Into<String>, table: impl Into<String>) -> Self {
        Self {
            database: database.into(),
            table: table.into(),
            offset: 0,
            limit: 50,
            sort: None,
            filters: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TablePage {
    pub result: QueryResult,
    pub total_rows: i64,
}

/// Build the page/count SQL from a request and run both queries.
///
/// The count query runs first (as in the Flutter app); filters apply to both,
/// sort only to the data query.
pub async fn run_table_page(pool: &MySqlPool, request: &PageRequest) -> CoreResult<TablePage> {
    let sort_column = request.sort.as_ref().map(|sort| sort.column.as_str());
    let sort_ascending = request.sort.as_ref().is_none_or(|sort| sort.ascending);
    let sql = build_table_page_sql(
        &request.table,
        &request.filters,
        sort_column,
        sort_ascending,
        request.limit,
        request.offset,
    );

    // Audited dynamic SQL: built by `build_table_page_sql` (quoted identifiers,
    // escaped literals; see `sql::table_page` tests).
    let count_row = sqlx::query(sqlx::AssertSqlSafe(sql.count_query.clone()))
        .fetch_one(pool)
        .await?;
    let total_rows = count_row
        .try_get::<i64, usize>(0)
        .or_else(|_| count_row.try_get::<u64, usize>(0).map(|value| value as i64))
        .unwrap_or(0);

    let result = run_query(pool, &sql.data_query).await?;
    Ok(TablePage { result, total_rows })
}

/// Resolve/create the pool for `database` and load one table-browser page.
/// Callers are responsible for reading any saved password off the UI thread.
pub async fn run_table_page_for_database(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    database: &str,
    request: &PageRequest,
) -> CoreResult<TablePage> {
    let pool = pools.pool(profile, password, Some(database)).await?;
    run_table_page(&pool, request).await
}

/// Run `DESCRIBE \`table\`` for the read-only schema inspector against the
/// pool for `database`.
pub async fn describe_table_for_database(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    database: &str,
    table: &str,
) -> CoreResult<QueryResult> {
    let pool = pools.pool(profile, password, Some(database)).await?;
    run_describe_table(&pool, table).await
}

/// Run `SHOW INDEX FROM \`table\`` for the read-only schema inspector against
/// the pool for `database`.
pub async fn show_indexes_for_database(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    database: &str,
    table: &str,
) -> CoreResult<QueryResult> {
    let pool = pools.pool(profile, password, Some(database)).await?;
    run_show_indexes(&pool, table).await
}

/// Run `DESCRIBE \`table\`` for the read-only schema inspector.
pub async fn run_describe_table(pool: &MySqlPool, table: &str) -> CoreResult<QueryResult> {
    run_query(pool, &build_describe_table_sql(table)).await
}

/// Run `SHOW INDEX FROM \`table\`` for the read-only schema inspector.
pub async fn run_show_indexes(pool: &MySqlPool, table: &str) -> CoreResult<QueryResult> {
    run_query(pool, &build_show_index_sql(table)).await
}
