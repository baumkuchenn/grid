use super::identifier::quote_mysql_identifier;
use crate::value::CellValue;

/// Escape a value for a single-quoted MySQL string literal.
///
/// Single quotes are doubled and MySQL backslash escapes are applied so user
/// input cannot break out of the literal under the default SQL mode.
pub fn escape_mysql_string(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\'' => escaped.push_str("''"),
            '\\' => escaped.push_str("\\\\"),
            '\0' => escaped.push_str("\\0"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\u{1a}' => escaped.push_str("\\Z"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

/// Quote a string as a SQL string literal, escaping embedded quotes/backslashes.
pub fn mysql_string_literal(value: &str) -> String {
    format!("'{}'", escape_mysql_string(value))
}

/// A validated value typed for the inline cell editor.
#[derive(Debug, Clone, PartialEq)]
pub enum EditValue {
    Null,
    Int(i64),
    UInt(u64),
    Float(f64),
    Decimal(String),
    Text(String),
}

impl EditValue {
    /// SQL literal for an `UPDATE ... SET column = ...`.
    pub fn sql_literal(&self) -> String {
        match self {
            EditValue::Null => "NULL".to_string(),
            EditValue::Int(value) => value.to_string(),
            EditValue::UInt(value) => value.to_string(),
            EditValue::Float(value) => {
                if value.is_finite() {
                    value.to_string()
                } else {
                    mysql_string_literal(&value.to_string())
                }
            }
            EditValue::Decimal(value) => value.clone(),
            EditValue::Text(value) => mysql_string_literal(value),
        }
    }

    /// Convert the validated edit value into the typed value applied locally
    /// after a successful update (before the page refetch reconciles).
    pub fn to_cell_value(&self) -> CellValue {
        match self {
            EditValue::Null => CellValue::Null,
            EditValue::Int(value) => CellValue::Int(*value),
            EditValue::UInt(value) => CellValue::UInt(*value),
            EditValue::Float(value) => CellValue::Float(*value),
            EditValue::Decimal(value) => CellValue::Decimal(value.clone()),
            EditValue::Text(value) => CellValue::Text(value.clone()),
        }
    }
}

fn column_type_base(column_type: &str) -> String {
    column_type
        .trim()
        .split(|ch: char| ch == '(' || ch.is_ascii_whitespace())
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase()
}

/// Whether the inline editor supports editing cells of this MySQL type.
/// Binary columns stay read-only because free-text input cannot represent
/// arbitrary bytes safely.
pub fn is_editable_type(column_type: &str) -> bool {
    !matches!(
        column_type_base(column_type).as_str(),
        "BLOB"
            | "TINYBLOB"
            | "MEDIUMBLOB"
            | "LONGBLOB"
            | "BINARY"
            | "VARBINARY"
            | "BIT"
            | "GEOMETRY"
    )
}

/// Parse and validate inline-editor text using the column's MySQL type.
///
/// Numeric types are emitted unquoted, decimals keep their exact digits and
/// everything else is quoted with `escape_mysql_string`. Empty input is valid
/// for text columns (empty string) but rejected for numeric/temporal columns;
/// setting NULL is expressed explicitly with `EditValue::Null`.
pub fn parse_edit_value(column_type: &str, input: &str) -> Result<EditValue, String> {
    let upper = column_type.trim().to_ascii_uppercase();
    let base = column_type_base(column_type);
    let unsigned = upper.contains("UNSIGNED");
    let trimmed = input.trim();

    match base.as_str() {
        "TINYINT" | "SMALLINT" | "MEDIUMINT" | "INT" | "INTEGER" | "BIGINT" => {
            if trimmed.is_empty() {
                return Err(format!("Enter an integer for {base}."));
            }
            if unsigned {
                trimmed
                    .parse::<u64>()
                    .map(EditValue::UInt)
                    .map_err(|_| format!("Invalid unsigned integer for {base}: {input}"))
            } else {
                trimmed
                    .parse::<i64>()
                    .map(EditValue::Int)
                    .map_err(|_| format!("Invalid integer for {base}: {input}"))
            }
        }
        "BOOLEAN" | "BOOL" => {
            if trimmed.is_empty() {
                return Err(format!("Enter an integer for {base}."));
            }
            trimmed
                .parse::<i64>()
                .map(EditValue::Int)
                .map_err(|_| format!("Invalid integer for {base}: {input}"))
        }
        "FLOAT" | "DOUBLE" | "REAL" => {
            if trimmed.is_empty() {
                return Err(format!("Enter a number for {base}."));
            }
            let value = trimmed
                .parse::<f64>()
                .map_err(|_| format!("Invalid number for {base}: {input}"))?;
            if !value.is_finite() {
                return Err(format!("{base} value must be finite."));
            }
            Ok(EditValue::Float(value))
        }
        "DECIMAL" | "NUMERIC" => {
            if trimmed.is_empty() {
                return Err(format!("Enter a decimal number for {base}."));
            }
            trimmed
                .parse::<bigdecimal::BigDecimal>()
                .map(|_| EditValue::Decimal(trimmed.to_string()))
                .map_err(|_| format!("Invalid decimal number for {base}: {input}"))
        }
        "DATE" | "DATETIME" | "TIMESTAMP" | "TIME" | "YEAR" => {
            if trimmed.is_empty() {
                return Err(format!("Enter a value for {base}."));
            }
            Ok(EditValue::Text(trimmed.to_string()))
        }
        "BLOB" | "TINYBLOB" | "MEDIUMBLOB" | "LONGBLOB" | "BINARY" | "VARBINARY" | "BIT"
        | "GEOMETRY" => Err(format!("{base} cells are read-only.")),
        // CHAR/VARCHAR/TEXT/ENUM/SET/JSON and unknown string-like types.
        _ => Ok(EditValue::Text(input.to_string())),
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn is_numeric_decimal(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, '.' | '-' | '+'))
}

/// Render a typed cell as a SQL literal for row matching.
pub fn cell_value_sql_literal(value: &CellValue) -> String {
    match value {
        CellValue::Null => "NULL".to_string(),
        CellValue::Int(value) => value.to_string(),
        CellValue::UInt(value) => value.to_string(),
        CellValue::Float(value) if value.is_finite() => value.to_string(),
        CellValue::Decimal(value) if is_numeric_decimal(value) => value.clone(),
        CellValue::Bytes(bytes) => format!("X'{}'", hex_encode(bytes)),
        CellValue::Float(value) => mysql_string_literal(&value.to_string()),
        CellValue::Decimal(value)
        | CellValue::Text(value)
        | CellValue::Date(value)
        | CellValue::DateTime(value)
        | CellValue::Time(value)
        | CellValue::Json(value)
        | CellValue::Unknown(value) => mysql_string_literal(value),
    }
}

fn row_match_condition(columns: &[String], row: &[CellValue]) -> Option<String> {
    if columns.is_empty() || columns.len() != row.len() {
        return None;
    }
    let conditions: Vec<String> = columns
        .iter()
        .zip(row.iter())
        .map(|(column, value)| {
            format!(
                "{} <=> {}",
                quote_mysql_identifier(column),
                cell_value_sql_literal(value)
            )
        })
        .collect();
    Some(conditions.join(" AND "))
}

/// Build an `INSERT` statement for the add-row dialog.
///
/// Empty inputs are omitted so MySQL applies column defaults, matching the
/// Flutter `_addNewRow` behavior (`INSERT INTO t () VALUES ()` when all fields
/// are empty).
pub fn build_insert_row_sql(table: &str, values: &[(String, String)]) -> String {
    let table_ref = quote_mysql_identifier(table);
    let provided: Vec<&(String, String)> = values
        .iter()
        .filter(|(_, value)| !value.is_empty())
        .collect();
    if provided.is_empty() {
        return format!("INSERT INTO {table_ref} () VALUES ()");
    }
    let columns = provided
        .iter()
        .map(|(column, _)| quote_mysql_identifier(column))
        .collect::<Vec<_>>()
        .join(", ");
    let literals = provided
        .iter()
        .map(|(_, value)| mysql_string_literal(value))
        .collect::<Vec<_>>()
        .join(", ");
    format!("INSERT INTO {table_ref} ({columns}) VALUES ({literals})")
}

/// Build an inline-cell `UPDATE` using a full-row NULL-safe match against the
/// original row values. `LIMIT 1` keeps duplicate rows from being mass-updated.
pub fn build_update_cell_sql(
    table: &str,
    column: &str,
    new_value: &EditValue,
    columns: &[String],
    original_row: &[CellValue],
) -> Option<String> {
    let condition = row_match_condition(columns, original_row)?;
    Some(format!(
        "UPDATE {} SET {} = {} WHERE {condition} LIMIT 1",
        quote_mysql_identifier(table),
        quote_mysql_identifier(column),
        new_value.sql_literal()
    ))
}

/// Build a `DELETE` for the selected rows using full-row NULL-safe matches
/// against the original values. `LIMIT` caps the delete at the selected count.
pub fn build_delete_rows_sql(
    table: &str,
    columns: &[String],
    rows: &[Vec<CellValue>],
) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    let mut conditions = Vec::with_capacity(rows.len());
    for row in rows {
        conditions.push(format!("({})", row_match_condition(columns, row)?));
    }
    Some(format!(
        "DELETE FROM {} WHERE {} LIMIT {}",
        quote_mysql_identifier(table),
        conditions.join(" OR "),
        rows.len()
    ))
}

pub fn build_create_database_sql(name: &str) -> String {
    format!("CREATE DATABASE {}", quote_mysql_identifier(name))
}

pub fn build_drop_database_sql(name: &str) -> String {
    format!("DROP DATABASE {}", quote_mysql_identifier(name))
}

pub fn build_create_table_sql(name: &str) -> String {
    format!(
        "CREATE TABLE {} (id INT PRIMARY KEY AUTO_INCREMENT)",
        quote_mysql_identifier(name)
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloneTableSql {
    pub create_query: String,
    pub copy_query: Option<String>,
}

pub fn build_clone_table_sql(table: &str, new_name: &str, duplicate_data: bool) -> CloneTableSql {
    let table_ref = quote_mysql_identifier(table);
    let new_ref = quote_mysql_identifier(new_name);
    CloneTableSql {
        create_query: format!("CREATE TABLE {new_ref} LIKE {table_ref}"),
        copy_query: duplicate_data
            .then(|| format!("INSERT INTO {new_ref} SELECT * FROM {table_ref}")),
    }
}

pub fn build_truncate_table_sql(table: &str) -> String {
    format!("TRUNCATE TABLE {}", quote_mysql_identifier(table))
}

pub fn build_drop_table_sql(table: &str) -> String {
    format!("DROP TABLE {}", quote_mysql_identifier(table))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameDatabaseSql {
    pub create_database_query: String,
    pub rename_table_queries: Vec<String>,
    pub drop_database_query: String,
}

pub fn build_rename_database_sql(
    old_db: &str,
    new_db: &str,
    tables: &[String],
) -> RenameDatabaseSql {
    let old_ref = quote_mysql_identifier(old_db);
    let new_ref = quote_mysql_identifier(new_db);
    RenameDatabaseSql {
        create_database_query: build_create_database_sql(new_db),
        rename_table_queries: tables
            .iter()
            .map(|table| {
                let quoted_table = quote_mysql_identifier(table);
                format!("RENAME TABLE {old_ref}.{quoted_table} TO {new_ref}.{quoted_table}")
            })
            .collect(),
        drop_database_query: build_drop_database_sql(old_db),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns() -> Vec<String> {
        vec!["id".to_string(), "note".to_string()]
    }

    #[test]
    fn escapes_mysql_strings_including_quotes_and_backslashes() {
        assert_eq!(escape_mysql_string("O'Hara"), "O''Hara");
        assert_eq!(escape_mysql_string("C:\\temp"), "C:\\\\temp");
        assert_eq!(escape_mysql_string("a' OR 1=1 -- \\"), "a'' OR 1=1 -- \\\\");
        assert_eq!(escape_mysql_string("line\nnext"), "line\\nnext");
        assert_eq!(mysql_string_literal(""), "''");
    }

    #[test]
    fn cell_literals_cover_typed_values_without_injection() {
        assert_eq!(cell_value_sql_literal(&CellValue::Null), "NULL");
        assert_eq!(cell_value_sql_literal(&CellValue::Int(-4)), "-4");
        assert_eq!(cell_value_sql_literal(&CellValue::UInt(9)), "9");
        assert_eq!(cell_value_sql_literal(&CellValue::Float(1.5)), "1.5");
        assert_eq!(
            cell_value_sql_literal(&CellValue::Decimal("12.50".into())),
            "12.50"
        );
        assert_eq!(
            cell_value_sql_literal(&CellValue::Bytes(vec![0xde, 0xad])),
            "X'DEAD'"
        );
        assert_eq!(
            cell_value_sql_literal(&CellValue::Text("O'Hara\\x".into())),
            "'O''Hara\\\\x'"
        );
        assert_eq!(
            cell_value_sql_literal(&CellValue::Json("{\"a\":1}".into())),
            "'{\"a\":1}'"
        );
    }

    #[test]
    fn edit_value_parsing_is_type_aware_and_rejects_bad_input() {
        assert_eq!(parse_edit_value("INT", " 42 ").unwrap(), EditValue::Int(42));
        assert_eq!(
            parse_edit_value("BIGINT UNSIGNED", "18446744073709551615").unwrap(),
            EditValue::UInt(u64::MAX)
        );
        assert!(parse_edit_value("INT", "4.2").is_err());
        assert!(parse_edit_value("INT", "").is_err());
        assert!(parse_edit_value("INT UNSIGNED", "-1").is_err());
        assert_eq!(
            parse_edit_value("DOUBLE", "1.25").unwrap(),
            EditValue::Float(1.25)
        );
        assert!(parse_edit_value("DOUBLE", "NaN").is_err());
        assert!(parse_edit_value("DOUBLE", "inf").is_err());
        assert_eq!(
            parse_edit_value("DECIMAL(10,2)", "12.50").unwrap(),
            EditValue::Decimal("12.50".into())
        );
        assert!(parse_edit_value("DECIMAL(10,2)", "12,5").is_err());
        assert_eq!(
            parse_edit_value("VARCHAR(50)", " O'Hara ").unwrap(),
            EditValue::Text(" O'Hara ".into())
        );
        assert_eq!(
            parse_edit_value("VARCHAR(50)", "").unwrap(),
            EditValue::Text(String::new())
        );
        assert_eq!(
            parse_edit_value("DATETIME", "2026-12-22 10:00:00").unwrap(),
            EditValue::Text("2026-12-22 10:00:00".into())
        );
        assert!(parse_edit_value("DATE", "").is_err());
        assert!(parse_edit_value("BLOB", "abc").is_err());
        assert!(!is_editable_type("BLOB"));
        assert!(!is_editable_type("VARBINARY(16)"));
        assert!(is_editable_type("VARCHAR(20)"));
        assert!(is_editable_type("INT UNSIGNED"));
    }

    #[test]
    fn edit_value_literals_and_local_cells_match_types() {
        assert_eq!(EditValue::Null.sql_literal(), "NULL");
        assert_eq!(EditValue::Int(-7).sql_literal(), "-7");
        assert_eq!(EditValue::UInt(7).sql_literal(), "7");
        assert_eq!(EditValue::Float(1.5).sql_literal(), "1.5");
        assert_eq!(EditValue::Decimal("12.50".into()).sql_literal(), "12.50");
        assert_eq!(
            EditValue::Text("O'Hara\\".into()).sql_literal(),
            "'O''Hara\\\\'"
        );
        assert_eq!(EditValue::Int(-7).to_cell_value(), CellValue::Int(-7));
        assert_eq!(EditValue::Null.to_cell_value(), CellValue::Null);
        assert_eq!(
            EditValue::Text("Ada".into()).to_cell_value(),
            CellValue::Text("Ada".into())
        );
    }

    #[test]
    fn insert_row_omits_empty_inputs_and_escapes_columns_and_values() {
        assert_eq!(
            build_insert_row_sql("orders", &[]),
            "INSERT INTO `orders` () VALUES ()"
        );
        assert_eq!(
            build_insert_row_sql(
                "or`ders",
                &[
                    ("id".into(), "".into()),
                    ("buyer`name".into(), "O'Hara".into()),
                    ("note".into(), "a\\b".into()),
                ]
            ),
            "INSERT INTO `or``ders` (`buyer``name`, `note`) VALUES ('O''Hara', 'a\\\\b')"
        );
    }

    #[test]
    fn update_cell_matches_full_row_with_null_safe_equality() {
        let row = [CellValue::Int(1), CellValue::Null];
        let sql = build_update_cell_sql(
            "or`ders",
            "note`x",
            &EditValue::Text("O'Hara\\".into()),
            &columns(),
            &row,
        )
        .unwrap();
        assert_eq!(
            sql,
            "UPDATE `or``ders` SET `note``x` = 'O''Hara\\\\' WHERE `id` <=> 1 AND `note` <=> NULL LIMIT 1"
        );
        let numeric = build_update_cell_sql(
            "orders",
            "id",
            &EditValue::Int(9),
            &columns(),
            &[CellValue::UInt(2), CellValue::Text("Aki".into())],
        )
        .unwrap();
        assert_eq!(
            numeric,
            "UPDATE `orders` SET `id` = 9 WHERE `id` <=> 2 AND `note` <=> 'Aki' LIMIT 1"
        );
        let null = build_update_cell_sql(
            "orders",
            "note",
            &EditValue::Null,
            &columns(),
            &[CellValue::UInt(2), CellValue::Text("Aki".into())],
        )
        .unwrap();
        assert_eq!(
            null,
            "UPDATE `orders` SET `note` = NULL WHERE `id` <=> 2 AND `note` <=> 'Aki' LIMIT 1"
        );
        assert!(build_update_cell_sql("orders", "note", &EditValue::Null, &[], &row).is_none());
        assert!(
            build_update_cell_sql("orders", "note", &EditValue::Null, &columns(), &[]).is_none()
        );
    }

    #[test]
    fn delete_rows_uses_or_conditions_and_limits_to_selected_count() {
        let rows = vec![
            vec![CellValue::Int(1), CellValue::Text("Aki".into())],
            vec![CellValue::UInt(2), CellValue::Null],
        ];
        let sql = build_delete_rows_sql("or`ders", &columns(), &rows).unwrap();
        assert_eq!(
            sql,
            "DELETE FROM `or``ders` WHERE (`id` <=> 1 AND `note` <=> 'Aki') OR (`id` <=> 2 AND `note` <=> NULL) LIMIT 2"
        );
        assert!(build_delete_rows_sql("orders", &columns(), &[]).is_none());
        let mismatched = vec![vec![CellValue::Int(1)]];
        assert!(build_delete_rows_sql("orders", &columns(), &mismatched).is_none());
    }

    #[test]
    fn ddl_builders_escape_identifiers() {
        assert_eq!(
            build_create_database_sql("my`db"),
            "CREATE DATABASE `my``db`"
        );
        assert_eq!(build_drop_database_sql("my`db"), "DROP DATABASE `my``db`");
        assert_eq!(
            build_create_table_sql("t`1"),
            "CREATE TABLE `t``1` (id INT PRIMARY KEY AUTO_INCREMENT)"
        );
        assert_eq!(
            build_clone_table_sql("or`ders", "or`ders_copy", true),
            CloneTableSql {
                create_query: "CREATE TABLE `or``ders_copy` LIKE `or``ders`".into(),
                copy_query: Some("INSERT INTO `or``ders_copy` SELECT * FROM `or``ders`".into()),
            }
        );
        assert_eq!(
            build_clone_table_sql("orders", "orders_copy", false).copy_query,
            None
        );
        assert_eq!(
            build_truncate_table_sql("or`ders"),
            "TRUNCATE TABLE `or``ders`"
        );
        assert_eq!(build_drop_table_sql("or`ders"), "DROP TABLE `or``ders`");
    }

    #[test]
    fn rename_database_builds_qualified_renames_and_escapes_every_identifier() {
        let sql = build_rename_database_sql(
            "old`db",
            "new`db",
            &["a`b".to_string(), "plain".to_string()],
        );
        assert_eq!(
            sql,
            RenameDatabaseSql {
                create_database_query: "CREATE DATABASE `new``db`".into(),
                rename_table_queries: vec![
                    "RENAME TABLE `old``db`.`a``b` TO `new``db`.`a``b`".into(),
                    "RENAME TABLE `old``db`.`plain` TO `new``db`.`plain`".into(),
                ],
                drop_database_query: "DROP DATABASE `old``db`".into(),
            }
        );
    }
}
