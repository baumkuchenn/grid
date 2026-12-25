use std::collections::HashMap;

use futures_util::TryStreamExt;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::error::CoreResult;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseSchema {
    pub name: String,
    pub tables: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaOverview {
    pub databases: Vec<DatabaseSchema>,
}

/// Read all databases and their tables in one overview, matching
/// `get_mysql_schema_overview` in the Flutter Rust bridge.
pub async fn get_schema_overview(pool: &MySqlPool) -> CoreResult<SchemaOverview> {
    let mut databases = Vec::new();
    let mut database_rows = sqlx::query(
        "SELECT SCHEMA_NAME
         FROM INFORMATION_SCHEMA.SCHEMATA
         ORDER BY SCHEMA_NAME",
    )
    .fetch(pool);

    while let Some(row) = database_rows.try_next().await? {
        let name = row.try_get::<String, usize>(0)?;
        databases.push(DatabaseSchema {
            name,
            tables: Vec::new(),
        });
    }
    drop(database_rows);

    let mut index_by_name = HashMap::with_capacity(databases.len());
    for (index, database) in databases.iter().enumerate() {
        index_by_name.insert(database.name.clone(), index);
    }

    let mut table_rows = sqlx::query(
        "SELECT TABLE_SCHEMA, TABLE_NAME
         FROM INFORMATION_SCHEMA.TABLES
         ORDER BY TABLE_SCHEMA, TABLE_NAME",
    )
    .fetch(pool);

    while let Some(row) = table_rows.try_next().await? {
        let schema = row.try_get::<String, usize>(0)?;
        let table = row.try_get::<String, usize>(1)?;
        if let Some(index) = index_by_name.get(&schema) {
            databases[*index].tables.push(table);
        }
    }

    Ok(SchemaOverview { databases })
}
