use sqlx::mysql::MySqlPool;

use crate::connection::{ConnectionProfile, PoolManager};
use crate::error::{CoreError, CoreResult};
use crate::query::execute_action;
use crate::sql::{
    build_clone_table_sql, build_create_database_sql, build_create_table_sql,
    build_delete_rows_sql, build_drop_database_sql, build_drop_table_sql, build_insert_row_sql,
    build_rename_database_sql, build_truncate_table_sql, build_update_cell_sql, EditValue,
};
use crate::value::CellValue;

async fn database_pool(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    database: &str,
) -> CoreResult<MySqlPool> {
    pools.pool(profile, password, Some(database)).await
}

async fn server_pool(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
) -> CoreResult<MySqlPool> {
    pools.pool(profile, password, None).await
}

/// Insert one row from the add-row dialog. Empty inputs were omitted by the
/// builder so defaults apply.
pub async fn insert_row_for_database(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    database: &str,
    table: &str,
    values: &[(String, String)],
) -> CoreResult<u64> {
    let pool = database_pool(pools, profile, password, database).await?;
    let sql = build_insert_row_sql(table, values);
    execute_action(&pool, &sql, false).await
}

/// One inline-cell update: the target cell plus the original full row used
/// for the NULL-safe match.
#[derive(Debug, Clone, PartialEq)]
pub struct CellUpdate {
    pub database: String,
    pub table: String,
    pub column: String,
    pub new_value: EditValue,
    pub columns: Vec<String>,
    pub original_row: Vec<CellValue>,
}

/// Update one cell matched by the full original row (`<=>` + `LIMIT 1`).
pub async fn update_cell_for_database(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    update: &CellUpdate,
) -> CoreResult<u64> {
    let sql = build_update_cell_sql(
        &update.table,
        &update.column,
        &update.new_value,
        &update.columns,
        &update.original_row,
    )
    .ok_or_else(|| CoreError::InvalidInput("row match requires at least one column".into()))?;
    let pool = database_pool(pools, profile, password, &update.database).await?;
    execute_action(&pool, &sql, false).await
}

/// Delete the selected rows matched by full original row values.
pub async fn delete_rows_for_database(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    database: &str,
    table: &str,
    columns: &[String],
    rows: &[Vec<CellValue>],
) -> CoreResult<u64> {
    let sql = build_delete_rows_sql(table, columns, rows).ok_or_else(|| {
        CoreError::InvalidInput("delete requires at least one matched row".into())
    })?;
    let pool = database_pool(pools, profile, password, database).await?;
    execute_action(&pool, &sql, false).await
}

pub async fn create_database_for_server(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    name: &str,
) -> CoreResult<u64> {
    let pool = server_pool(pools, profile, password).await?;
    execute_action(&pool, &build_create_database_sql(name), false).await
}

/// Rename a database by creating the new database, moving every table with
/// qualified `RENAME TABLE` statements, then dropping the old database
/// (matching the Flutter `DatabaseService.renameDatabase` sequence).
pub async fn rename_database_for_server(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    old_db: &str,
    new_db: &str,
    tables: &[String],
) -> CoreResult<u64> {
    let pool = server_pool(pools, profile, password).await?;
    let sql = build_rename_database_sql(old_db, new_db, tables);
    let mut affected = execute_action(&pool, &sql.create_database_query, false).await?;
    for query in &sql.rename_table_queries {
        affected += execute_action(&pool, query, false).await?;
    }
    affected += execute_action(&pool, &sql.drop_database_query, false).await?;
    Ok(affected)
}

pub async fn drop_database_for_server(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    database: &str,
) -> CoreResult<u64> {
    let pool = server_pool(pools, profile, password).await?;
    execute_action(&pool, &build_drop_database_sql(database), false).await
}

pub async fn create_table_for_database(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    database: &str,
    table: &str,
) -> CoreResult<u64> {
    let pool = database_pool(pools, profile, password, database).await?;
    execute_action(&pool, &build_create_table_sql(table), false).await
}

pub async fn clone_table_for_database(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    database: &str,
    table: &str,
    new_name: &str,
    duplicate_data: bool,
) -> CoreResult<u64> {
    let pool = database_pool(pools, profile, password, database).await?;
    let sql = build_clone_table_sql(table, new_name, duplicate_data);
    let mut affected = execute_action(&pool, &sql.create_query, false).await?;
    if let Some(copy_query) = sql.copy_query {
        affected += execute_action(&pool, &copy_query, false).await?;
    }
    Ok(affected)
}

pub async fn truncate_table_for_database(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    database: &str,
    table: &str,
    disable_fk: bool,
) -> CoreResult<u64> {
    let pool = database_pool(pools, profile, password, database).await?;
    execute_action(&pool, &build_truncate_table_sql(table), disable_fk).await
}

pub async fn drop_table_for_database(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    database: &str,
    table: &str,
    disable_fk: bool,
) -> CoreResult<u64> {
    let pool = database_pool(pools, profile, password, database).await?;
    execute_action(&pool, &build_drop_table_sql(table), disable_fk).await
}
