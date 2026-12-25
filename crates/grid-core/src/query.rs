use std::time::{Duration, Instant};

use futures_util::TryStreamExt;
use sqlx::mysql::{MySqlPool, MySqlQueryResult, MySqlRow};
use sqlx::{Column, Either, Row, TypeInfo};
use tokio::sync::watch;

use crate::connection::{ConnectionProfile, PoolManager};
use crate::error::{CoreError, CoreResult};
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
/// in `table.rs` instead. Statements without a result set (INSERT/UPDATE/
/// DELETE/DDL) return their affected-row count with no columns; statements
/// with a result set return every row (never a silent LIMIT) and zero
/// affected rows. If a statement produces multiple result sets (e.g. a
/// stored procedure), rows are appended using the first set's columns,
/// matching the previous collector behavior.
pub async fn run_query(pool: &MySqlPool, sql: &str) -> CoreResult<QueryResult> {
    run_query_inner(pool, sql, None).await
}

/// Like [`run_query`], but returns [`CoreError::Cancelled`] as soon as the
/// watch channel is set (or its sender is dropped), abandoning the query
/// instead of collecting the rest of the result.
pub async fn run_query_cancellable(
    pool: &MySqlPool,
    sql: &str,
    cancel: &mut watch::Receiver<bool>,
) -> CoreResult<QueryResult> {
    run_query_inner(pool, sql, Some(cancel)).await
}

/// Resolve/create the pool for `database` (`None` selects the profile default
/// database) and run arbitrary SQL against it.
pub async fn run_query_for_database(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    database: Option<&str>,
    sql: &str,
) -> CoreResult<QueryResult> {
    let pool = pools.pool(profile, password, database).await?;
    run_query(&pool, sql).await
}

/// Cancellable variant of [`run_query_for_database`].
pub async fn run_query_for_database_cancellable(
    pools: &PoolManager,
    profile: &ConnectionProfile,
    password: Option<&str>,
    database: Option<&str>,
    sql: &str,
    cancel: &mut watch::Receiver<bool>,
) -> CoreResult<QueryResult> {
    let pool = pools.pool(profile, password, database).await?;
    run_query_cancellable(&pool, sql, cancel).await
}

#[derive(Default)]
struct Collected {
    columns: Vec<ColumnMeta>,
    rows: Vec<Vec<CellValue>>,
    affected_rows: u64,
}

impl Collected {
    fn push(&mut self, item: Either<MySqlQueryResult, MySqlRow>) {
        match item {
            Either::Left(done) => self.affected_rows += done.rows_affected(),
            Either::Right(row) => {
                if self.columns.is_empty() {
                    self.columns = row
                        .columns()
                        .iter()
                        .map(|column| ColumnMeta {
                            name: column.name().to_string(),
                            type_name: column.type_info().name().to_string(),
                        })
                        .collect();
                }
                let column_count = self.columns.len();
                self.rows.push(decode_row(&row, column_count));
            }
        }
    }

    fn finish(self, elapsed: Duration) -> QueryResult {
        QueryResult {
            columns: self.columns,
            rows: self.rows,
            affected_rows: self.affected_rows,
            elapsed,
        }
    }
}

// `fetch_many` yields an `Either<QueryResult, Row>` per statement/result set,
// which is how affected rows survive for DML/DDL. It is deprecated only
// because multiple statements per prepared statement are SQLite-specific;
// the MySQL text-protocol path used here is the supported single-statement
// flow.
#[allow(deprecated)]
async fn run_query_inner(
    pool: &MySqlPool,
    sql: &str,
    mut cancel: Option<&mut watch::Receiver<bool>>,
) -> CoreResult<QueryResult> {
    let started = Instant::now();
    let mut collected = Collected::default();
    // Audited dynamic SQL: arbitrary editor SQL is intentional here, and all
    // builder-generated SQL escapes identifiers/literals in `sql::*`.
    let mut stream = sqlx::query(sqlx::AssertSqlSafe(sql)).fetch_many(pool);

    if let Some(cancel) = cancel.as_mut() {
        if *cancel.borrow() || cancel.is_closed() {
            return Err(CoreError::Cancelled);
        }
        loop {
            tokio::select! {
                biased;
                changed = cancel.changed() => {
                    if changed.is_err() || *cancel.borrow() || cancel.is_closed() {
                        return Err(CoreError::Cancelled);
                    }
                }
                item = stream.try_next() => {
                    match item? {
                        Some(item) => collected.push(item),
                        None => break,
                    }
                }
            }
        }
    } else {
        while let Some(item) = stream.try_next().await? {
            collected.push(item);
        }
    }

    Ok(collected.finish(started.elapsed()))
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

    // Audited dynamic SQL: see `run_query_inner`.
    let result = sqlx::query(sqlx::AssertSqlSafe(sql))
        .execute(&mut *conn)
        .await;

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
