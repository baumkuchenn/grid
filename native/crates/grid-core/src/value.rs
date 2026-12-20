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
