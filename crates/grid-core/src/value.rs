use std::fmt;

/// A typed MySQL cell value.
///
/// The Flutter app rendered every cell as a `String`; keeping the type allows
/// right-aligned numbers, type-aware editing, and cheap re-formatting later.
#[derive(Debug, Clone, PartialEq)]
pub enum CellValue {
    Null,
    Int(i64),
    UInt(u64),
    Float(f64),
    Decimal(String),
    Text(String),
    Bytes(Vec<u8>),
    Date(String),
    DateTime(String),
    Time(String),
    Json(String),
    Unknown(String),
}

impl CellValue {
    /// Text shown in the grid, matching the Flutter app's display rules
    /// (`NULL`, `[BLOB]`, decoded text) until the UI formats values itself.
    pub fn display(&self) -> String {
        match self {
            CellValue::Null => "NULL".to_string(),
            CellValue::Int(v) => v.to_string(),
            CellValue::UInt(v) => v.to_string(),
            CellValue::Float(v) => v.to_string(),
            CellValue::Decimal(v) | CellValue::Text(v) => v.clone(),
            CellValue::Bytes(bytes) => {
                String::from_utf8(bytes.clone()).unwrap_or_else(|_| "[BLOB]".to_string())
            }
            CellValue::Date(v) | CellValue::DateTime(v) | CellValue::Time(v) => v.clone(),
            CellValue::Json(v) => v.clone(),
            CellValue::Unknown(v) => v.clone(),
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, CellValue::Null)
    }

    /// True for values that should be right-aligned in the grid.
    pub fn is_numeric(&self) -> bool {
        matches!(
            self,
            CellValue::Int(_) | CellValue::UInt(_) | CellValue::Float(_) | CellValue::Decimal(_)
        )
    }
}

impl fmt::Display for CellValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display())
    }
}

/// Decode one MySQL cell, matching the Flutter app's display semantics:
/// `NULL`, `[BLOB]` for undecodable binary, and placeholders / `ERROR` on
/// decode failure.
pub(crate) fn decode_cell(row: &sqlx::mysql::MySqlRow, index: usize) -> CellValue {
    use sqlx::{Column, Row, TypeInfo, ValueRef};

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
            .unwrap_or_else(|_| CellValue::Unknown("ERROR".to_string())),

        "JSON" => row
            .try_get::<serde_json::Value, _>(index)
            .map(|value| CellValue::Json(value.to_string()))
            .unwrap_or_else(|_| CellValue::Unknown("ERROR".to_string())),

        "TINYINT" | "BOOLEAN" => row
            .try_get::<i8, _>(index)
            .map(|value| CellValue::Int(i64::from(value)))
            .unwrap_or_else(|_| CellValue::Unknown("ERROR".to_string())),
        "TINYINT UNSIGNED" => row
            .try_get::<u8, _>(index)
            .map(|value| CellValue::UInt(u64::from(value)))
            .unwrap_or_else(|_| CellValue::Unknown("ERROR".to_string())),

        "SMALLINT" => row
            .try_get::<i16, _>(index)
            .map(|value| CellValue::Int(i64::from(value)))
            .unwrap_or_else(|_| CellValue::Unknown("ERROR".to_string())),
        "SMALLINT UNSIGNED" => row
            .try_get::<u16, _>(index)
            .map(|value| CellValue::UInt(u64::from(value)))
            .unwrap_or_else(|_| CellValue::Unknown("ERROR".to_string())),

        "INT" | "MEDIUMINT" => row
            .try_get::<i32, _>(index)
            .map(|value| CellValue::Int(i64::from(value)))
            .unwrap_or_else(|_| CellValue::Unknown("ERROR".to_string())),
        "INT UNSIGNED" | "MEDIUMINT UNSIGNED" => row
            .try_get::<u32, _>(index)
            .map(|value| CellValue::UInt(u64::from(value)))
            .unwrap_or_else(|_| CellValue::Unknown("ERROR".to_string())),

        "BIGINT" => row
            .try_get::<i64, _>(index)
            .map(CellValue::Int)
            .unwrap_or_else(|_| CellValue::Unknown("ERROR".to_string())),
        "BIGINT UNSIGNED" => row
            .try_get::<u64, _>(index)
            .map(CellValue::UInt)
            .unwrap_or_else(|_| CellValue::Unknown("ERROR".to_string())),

        "FLOAT" => row
            .try_get::<f32, _>(index)
            .map(|value| CellValue::Float(f64::from(value)))
            .unwrap_or_else(|_| CellValue::Unknown("ERROR".to_string())),
        "DOUBLE" => row
            .try_get::<f64, _>(index)
            .map(CellValue::Float)
            .unwrap_or_else(|_| CellValue::Unknown("ERROR".to_string())),

        "DECIMAL" | "NUMERIC" => row
            .try_get::<bigdecimal::BigDecimal, _>(index)
            .map(|value| CellValue::Decimal(value.to_string()))
            .unwrap_or_else(|_| CellValue::Unknown("DECIMAL".to_string())),

        "DATE" => decode_date(row, index)
            .map(CellValue::Date)
            .unwrap_or_else(|| CellValue::Unknown("DATE".to_string())),
        "DATETIME" | "TIMESTAMP" => decode_datetime(row, index)
            .map(CellValue::DateTime)
            .unwrap_or_else(|| CellValue::Unknown("DATE".to_string())),

        "TIME" => row
            .try_get::<chrono::NaiveTime, _>(index)
            .map(|value| CellValue::Time(value.to_string()))
            .unwrap_or_else(|_| CellValue::Unknown("TIME".to_string())),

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

fn decode_date(row: &sqlx::mysql::MySqlRow, index: usize) -> Option<String> {
    use sqlx::Row;

    row.try_get::<chrono::NaiveDate, _>(index)
        .map(|value| value.format("%Y-%m-%d").to_string())
        .or_else(|_| {
            row.try_get::<chrono::NaiveDateTime, _>(index)
                .map(|value| value.format("%Y-%m-%d").to_string())
        })
        .or_else(|_| row.try_get::<String, _>(index))
        .ok()
}

fn decode_datetime(row: &sqlx::mysql::MySqlRow, index: usize) -> Option<String> {
    use sqlx::Row;

    // DATETIME/TIMESTAMP values come back as wall-clock time in the MySQL
    // session timezone; decode naive first so local timezone offsets do not
    // shift the displayed value.
    row.try_get::<chrono::NaiveDateTime, _>(index)
        .map(|value| value.format("%Y-%m-%d %H:%M:%S").to_string())
        .or_else(|_| {
            row.try_get::<chrono::DateTime<chrono::Utc>, _>(index)
                .map(|value| {
                    value
                        .with_timezone(&chrono::Local)
                        .format("%Y-%m-%d %H:%M:%S")
                        .to_string()
                })
        })
        .or_else(|_| {
            row.try_get::<chrono::DateTime<chrono::Local>, _>(index)
                .map(|value| value.format("%Y-%m-%d %H:%M:%S").to_string())
        })
        .or_else(|_| row.try_get::<String, _>(index))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::CellValue;

    #[test]
    fn display_matches_flutter_semantics() {
        assert_eq!(CellValue::Null.display(), "NULL");
        assert_eq!(CellValue::Int(-42).display(), "-42");
        assert_eq!(CellValue::UInt(u64::MAX).display(), u64::MAX.to_string());
        assert_eq!(CellValue::Float(1.5).display(), "1.5");
        assert_eq!(CellValue::Decimal("12.30".into()).display(), "12.30");
        assert_eq!(CellValue::Text("Aki".into()).display(), "Aki");
        assert_eq!(CellValue::Bytes(b"hello".to_vec()).display(), "hello");
        assert_eq!(CellValue::Bytes(vec![0xff, 0xfe]).display(), "[BLOB]");
        assert_eq!(CellValue::Date("2026-12-21".into()).display(), "2026-12-21");
        assert_eq!(
            CellValue::DateTime("2026-12-21 09:30:00".into()).display(),
            "2026-12-21 09:30:00"
        );
        assert_eq!(CellValue::Time("09:30:00".into()).display(), "09:30:00");
        assert_eq!(CellValue::Json("{\"a\":1}".into()).display(), "{\"a\":1}");
        assert_eq!(CellValue::Unknown("ERROR".into()).display(), "ERROR");
    }

    #[test]
    fn null_and_numeric_helpers() {
        assert!(CellValue::Null.is_null());
        assert!(!CellValue::Text("NULL".into()).is_null());
        assert!(CellValue::Int(1).is_numeric());
        assert!(CellValue::UInt(1).is_numeric());
        assert!(CellValue::Float(1.0).is_numeric());
        assert!(CellValue::Decimal("1.0".into()).is_numeric());
        assert!(!CellValue::Text("1".into()).is_numeric());
        assert!(!CellValue::Null.is_numeric());
    }
}
