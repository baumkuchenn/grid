use std::time::{Duration, Instant};

use futures_util::TryStreamExt;
use sqlx::mysql::MySqlPool;
use sqlx::{Column, Row, TypeInfo};

use crate::error::CoreResult;
use crate::value::{decode_cell, CellValue};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnMeta {
    pub name: String,
    pub type_name: String,
}

#[derive(Debug, Clone, Default)]
pub struct QueryResult {
    pub columns: Vec<ColumnMeta>,
    pub rows: Vec<Vec<CellValue>>,
    pub affected_rows: u64,
    pub elapsed: Duration,
}

impl QueryResult {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Tab-separated text for clipboard export.
    pub fn to_tsv(&self) -> String {
        let mut out = String::new();
        out.push_str(
            &self
                .columns
                .iter()
                .map(|column| column.name.as_str())
                .collect::<Vec<_>>()
                .join("\t"),
        );
        for row in &self.rows {
            out.push('\n');
            out.push_str(
                &row.iter()
                    .map(|cell| cell.display())
                    .collect::<Vec<_>>()
                    .join("\t"),
            );
        }
        out
    }
}

/// Read the MySQL server version (`SELECT VERSION()`). Used by connection
/// probes and the workspace status.
pub async fn server_version(pool: &MySqlPool) -> CoreResult<String> {
    Ok(sqlx::query_scalar::<_, String>("SELECT VERSION()")
        .fetch_one(pool)
        .await?)
}

/// Execute arbitrary SQL and collect the full result set.
///
/// Full-result behavior is intentional for the query editor (parity with the
/// Flutter app until a paging UX exists). Table browsing uses the paged path
/// in `table.rs` instead.
pub async fn run_query(pool: &MySqlPool, sql: &str) -> CoreResult<QueryResult> {
    let started = Instant::now();

    let mut rows = sqlx::query(sql).fetch(pool);
    let Some(first_row) = rows.try_next().await? else {
        return Ok(QueryResult {
            elapsed: started.elapsed(),
            ..QueryResult::default()
        });
    };

    let columns: Vec<ColumnMeta> = first_row
        .columns()
        .iter()
        .map(|column| ColumnMeta {
            name: column.name().to_string(),
            type_name: column.type_info().name().to_string(),
        })
        .collect();

    let column_count = columns.len();
    let mut result_rows = Vec::new();
    result_rows.push(decode_row(&first_row, column_count));
    while let Some(row) = rows.try_next().await? {
        result_rows.push(decode_row(&row, column_count));
    }

    Ok(QueryResult {
        columns,
        rows: result_rows,
        affected_rows: 0,
        elapsed: started.elapsed(),
    })
}

fn decode_row(row: &sqlx::mysql::MySqlRow, column_count: usize) -> Vec<CellValue> {
    (0..column_count)
        .map(|index| decode_cell(row, index))
        .collect()
}

/// Run one unbound statement on an acquired connection. When `disable_fk` is
/// set, `FOREIGN_KEY_CHECKS` is toggled off and restored on the same
/// connection, even if the statement fails.
pub async fn execute_action(pool: &MySqlPool, sql: &str, disable_fk: bool) -> CoreResult<u64> {
    let mut conn = pool.acquire().await?;

    if disable_fk {
        sqlx::query("SET FOREIGN_KEY_CHECKS=0")
            .execute(&mut *conn)
            .await?;
    }

    let result = sqlx::query(sql).execute(&mut *conn).await;

    if disable_fk {
        let restore = sqlx::query("SET FOREIGN_KEY_CHECKS=1")
            .execute(&mut *conn)
            .await;
        if let Err(error) = restore {
            if result.is_ok() {
                return Err(error.into());
            }
            tracing::warn!("failed to restore FOREIGN_KEY_CHECKS: {error}");
        }
    }

    Ok(result?.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::QueryResult;
    use crate::query::ColumnMeta;
    use crate::value::CellValue;

    fn result() -> QueryResult {
        QueryResult {
            columns: vec![
                ColumnMeta {
                    name: "id".into(),
                    type_name: "INT".into(),
                },
                ColumnMeta {
                    name: "note".into(),
                    type_name: "TEXT".into(),
                },
            ],
            rows: vec![
                vec![CellValue::Int(1), CellValue::Text("a\tb".into())],
                vec![CellValue::Null, CellValue::Bytes(vec![0xff])],
            ],
            affected_rows: 0,
            elapsed: Default::default(),
        }
    }

    #[test]
    fn to_tsv_formats_header_and_rows() {
        let tsv = result().to_tsv();
        assert_eq!(tsv, "id\tnote\n1\ta\tb\nNULL\t[BLOB]");
    }

    #[test]
    fn is_empty_checks_rows() {
        assert!(!result().is_empty());
        assert!(QueryResult::default().is_empty());
    }
}
