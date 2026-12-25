use super::identifier::quote_mysql_identifier;

/// SQL used by the read-only table schema inspector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableInspectorSql {
    pub describe_query: String,
    pub show_index_query: String,
}

/// Build `DESCRIBE` and `SHOW INDEX` statements for one table.
///
/// Identifiers are quoted with `quote_mysql_identifier`; the database is
/// selected by the table's connection pool, matching the Flutter inspector.
pub fn build_table_inspector_sql(table_name: &str) -> TableInspectorSql {
    TableInspectorSql {
        describe_query: build_describe_table_sql(table_name),
        show_index_query: build_show_index_sql(table_name),
    }
}

pub fn build_describe_table_sql(table_name: &str) -> String {
    format!("DESCRIBE {}", quote_mysql_identifier(table_name))
}

pub fn build_show_index_sql(table_name: &str) -> String {
    format!("SHOW INDEX FROM {}", quote_mysql_identifier(table_name))
}

#[cfg(test)]
mod tests {
    use super::{
        build_describe_table_sql, build_show_index_sql, build_table_inspector_sql,
        TableInspectorSql,
    };

    #[test]
    fn builds_describe_and_show_index_queries() {
        assert_eq!(build_describe_table_sql("orders"), "DESCRIBE `orders`");
        assert_eq!(build_show_index_sql("orders"), "SHOW INDEX FROM `orders`");
    }

    #[test]
    fn inspector_sql_quotes_embedded_backticks() {
        let sql = build_table_inspector_sql("order`lines");
        assert_eq!(
            sql,
            TableInspectorSql {
                describe_query: "DESCRIBE `order``lines`".to_string(),
                show_index_query: "SHOW INDEX FROM `order``lines`".to_string(),
            }
        );
    }
}
