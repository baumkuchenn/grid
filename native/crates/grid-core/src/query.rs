use std::time::{Duration, Instant};

use futures_util::TryStreamExt;
use sqlx::mysql::MySqlRow;
use sqlx::{Column, Row, TypeInfo, ValueRef};

use crate::error::CoreResult;
use crate::value::CellValue;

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
                .map(|c| c.name.as_str())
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

/// Execute arbitrary SQL and collect the full result set.
///
/// Full-result behavior is intentional for the query editor (parity with the
/// Flutter app until a paging UX exists). Table browsing uses a separate
/// paged query in Phase 4.
pub async fn run_query(pool: &sqlx::MySqlPool, sql: &str) -> CoreResult<QueryResult> {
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

fn decode_row(row: &MySqlRow, column_count: usize) -> Vec<CellValue> {
    (0..column_count)
        .map(|index| decode_cell(row, index))
        .collect()
}

fn decode_cell(row: &MySqlRow, index: usize) -> CellValue {
    match row.try_get_raw(index) {
        Ok(raw) if raw.is_null() => return CellValue::Null,
        Ok(_) => {}
        Err(_) => return CellValue::Unknown("ERROR".to_string()),
    }

    let type_name = row.column(index).type_info().name();

    match type_name {
        "CHAR" | "VARCHAR" | "TEXT" | "LONGTEXT" | "MEDIUMTEXT" | "TINYTEXT" | "ENUM" | "SET"
        | "GEOMETRY" => row
            .try_get::<String, _>(index)
            .map(CellValue::Text)
            .unwrap_or_else(|_| CellValue::Unknown(format!("[{type_name}]"))),

        "JSON" => row
            .try_get::<serde_json::Value, _>(index)
            .map(|value| CellValue::Json(value.to_string()))
            .unwrap_or_else(|_| CellValue::Unknown("[JSON]".to_string())),

        "TINYINT" | "BOOLEAN" => row
            .try_get::<i8, _>(index)
            .map(|value| CellValue::Int(i64::from(value)))
            .unwrap_or_else(|_| CellValue::Unknown("[TINYINT]".to_string())),
        "TINYINT UNSIGNED" => row
            .try_get::<u8, _>(index)
            .map(|value| CellValue::UInt(u64::from(value)))
            .unwrap_or_else(|_| CellValue::Unknown("[TINYINT UNSIGNED]".to_string())),

        "SMALLINT" => row
            .try_get::<i16, _>(index)
            .map(|value| CellValue::Int(i64::from(value)))
            .unwrap_or_else(|_| CellValue::Unknown("[SMALLINT]".to_string())),
        "SMALLINT UNSIGNED" => row
            .try_get::<u16, _>(index)
            .map(|value| CellValue::UInt(u64::from(value)))
            .unwrap_or_else(|_| CellValue::Unknown("[SMALLINT UNSIGNED]".to_string())),

        "INT" | "MEDIUMINT" => row
            .try_get::<i32, _>(index)
            .map(|value| CellValue::Int(i64::from(value)))
            .unwrap_or_else(|_| CellValue::Unknown("[INT]".to_string())),
        "INT UNSIGNED" | "MEDIUMINT UNSIGNED" => row
            .try_get::<u32, _>(index)
            .map(|value| CellValue::UInt(u64::from(value)))
            .unwrap_or_else(|_| CellValue::Unknown("[INT UNSIGNED]".to_string())),

        "BIGINT" => row
            .try_get::<i64, _>(index)
            .map(CellValue::Int)
            .unwrap_or_else(|_| CellValue::Unknown("[BIGINT]".to_string())),
        "BIGINT UNSIGNED" => row
            .try_get::<u64, _>(index)
            .map(CellValue::UInt)
            .unwrap_or_else(|_| CellValue::Unknown("[BIGINT UNSIGNED]".to_string())),

        "FLOAT" => row
            .try_get::<f32, _>(index)
            .map(|value| CellValue::Float(f64::from(value)))
            .unwrap_or_else(|_| CellValue::Unknown("[FLOAT]".to_string())),
        "DOUBLE" => row
            .try_get::<f64, _>(index)
            .map(CellValue::Float)
            .unwrap_or_else(|_| CellValue::Unknown("[DOUBLE]".to_string())),

        "DECIMAL" | "NUMERIC" => row
            .try_get::<bigdecimal::BigDecimal, _>(index)
            .map(|value| CellValue::Decimal(value.to_string()))
            .unwrap_or_else(|_| CellValue::Unknown("[DECIMAL]".to_string())),

        "DATE" => row
            .try_get::<chrono::NaiveDate, _>(index)
            .map(|value| CellValue::Date(value.format("%Y-%m-%d").to_string()))
            .unwrap_or_else(|_| CellValue::Unknown("[DATE]".to_string())),

        "DATETIME" | "TIMESTAMP" => row
            .try_get::<chrono::NaiveDateTime, _>(index)
            .map(|value| CellValue::DateTime(value.format("%Y-%m-%d %H:%M:%S").to_string()))
            .or_else(|_| {
                row.try_get::<chrono::DateTime<chrono::Utc>, _>(index)
                    .map(|value| {
                        CellValue::DateTime(
                            value
                                .with_timezone(&chrono::Local)
                                .format("%Y-%m-%d %H:%M:%S")
                                .to_string(),
                        )
                    })
            })
            .unwrap_or_else(|_| CellValue::Unknown("[DATETIME]".to_string())),

        "TIME" => row
            .try_get::<chrono::NaiveTime, _>(index)
            .map(|value| CellValue::Time(value.format("%H:%M:%S").to_string()))
            .unwrap_or_else(|_| CellValue::Unknown("[TIME]".to_string())),

        "BLOB" | "TINYBLOB" | "MEDIUMBLOB" | "LONGBLOB" | "BINARY" | "VARBINARY" => row
            .try_get::<Vec<u8>, _>(index)
            .map(CellValue::Bytes)
            .unwrap_or_else(|_| CellValue::Unknown("[BLOB]".to_string())),

        other => row
            .try_get::<String, _>(index)
            .map(CellValue::Unknown)
            .unwrap_or_else(|_| CellValue::Unknown(format!("[{other}]"))),
    }
}
