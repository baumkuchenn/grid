use super::filters::{FilterOperator, TableFilter};
use super::identifier::quote_mysql_identifier;

/// Match the Flutter `isActiveTableFilter` rule: NULL checks are always active,
/// every other operator requires a non-empty value (untrimmed).
pub fn is_active_table_filter(filter: &TableFilter) -> bool {
    if matches!(
        filter.operator,
        FilterOperator::IsNull | FilterOperator::IsNotNull
    ) {
        return true;
    }
    !filter.value.is_empty()
}

/// Full `SELECT` for filter export: no LIMIT/OFFSET, optional ORDER BY, and a
/// trailing semicolon.
pub fn build_filtered_select_sql(
    database_name: &str,
    table_name: &str,
    filters: &[TableFilter],
    sort_column: Option<&str>,
    sort_ascending: bool,
) -> String {
    let table_ref = format!(
        "{}.{}",
        quote_mysql_identifier(database_name),
        quote_mysql_identifier(table_name)
    );
    let mut sql = format!("SELECT * FROM {table_ref}");

    let active_conditions: Vec<String> = filters
        .iter()
        .filter(|filter| is_active_table_filter(filter))
        .map(TableFilter::to_sql)
        .collect();
    if !active_conditions.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(&active_conditions.join(" AND "));
    }

    if let Some(column) = sort_column {
        let direction = if sort_ascending { "ASC" } else { "DESC" };
        sql.push_str(&format!(
            " ORDER BY {} {direction}",
            quote_mysql_identifier(column)
        ));
    }

    sql.push(';');
    sql
}

/// Build the save-dialog default filename: `{database}_{table}_filter.sql`,
/// with every run of characters outside `[A-Za-z0-9._-]` replaced by `_`.
pub fn build_sql_export_file_name(database_name: &str, table_name: &str) -> String {
    let raw_name = format!("{database_name}_{table_name}_filter.sql");
    let mut safe_name = String::with_capacity(raw_name.len());
    let mut in_invalid_run = false;
    for ch in raw_name.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
            safe_name.push(ch);
            in_invalid_run = false;
        } else if !in_invalid_run {
            safe_name.push('_');
            in_invalid_run = true;
        }
    }
    if safe_name.is_empty() {
        "table_filter.sql".to_string()
    } else {
        safe_name
    }
}

#[cfg(test)]
mod tests {
    use super::{build_filtered_select_sql, build_sql_export_file_name, is_active_table_filter};
    use crate::sql::filters::{FilterOperator, TableFilter};

    #[test]
    fn builds_full_select_with_one_active_filter() {
        let filters = [TableFilter::new("status", FilterOperator::Equals, "paid")];
        let sql = build_filtered_select_sql("shop", "orders", &filters, None, true);
        assert_eq!(
            sql,
            "SELECT * FROM `shop`.`orders` WHERE `status` = 'paid';"
        );
    }

    #[test]
    fn joins_multiple_active_filters_with_and() {
        let filters = [
            TableFilter::new("customer", FilterOperator::Contains, "Aki"),
            TableFilter::new("total", FilterOperator::GreaterEquals, "100"),
        ];
        let sql = build_filtered_select_sql("shop", "orders", &filters, None, true);
        assert_eq!(
            sql,
            "SELECT * FROM `shop`.`orders` WHERE `customer` LIKE '%Aki%' AND `total` >= '100';"
        );
    }

    #[test]
    fn escapes_filter_values_and_identifiers() {
        let filters = [TableFilter::new(
            "buyer`name",
            FilterOperator::Equals,
            "O'Hara",
        )];
        let sql = build_filtered_select_sql("client`db", "order`lines", &filters, None, true);
        assert_eq!(
            sql,
            "SELECT * FROM `client``db`.`order``lines` WHERE `buyer``name` = 'O''Hara';"
        );
    }

    #[test]
    fn keeps_null_filters_active_without_values() {
        let filters = [
            TableFilter::new("archived_at", FilterOperator::IsNull, ""),
            TableFilter::new("notes", FilterOperator::Contains, ""),
        ];
        let sql = build_filtered_select_sql("shop", "orders", &filters, None, true);
        assert_eq!(
            sql,
            "SELECT * FROM `shop`.`orders` WHERE `archived_at` IS NULL;"
        );
    }

    #[test]
    fn includes_optional_order_by_without_pagination() {
        let filters = [TableFilter::new("status", FilterOperator::Equals, "paid")];
        let sql = build_filtered_select_sql("shop", "orders", &filters, Some("created_at"), false);
        assert_eq!(
            sql,
            "SELECT * FROM `shop`.`orders` WHERE `status` = 'paid' ORDER BY `created_at` DESC;"
        );
        assert!(!sql.contains("LIMIT"));
        assert!(!sql.contains("OFFSET"));
    }

    #[test]
    fn active_filter_rules_match_flutter() {
        assert!(is_active_table_filter(&TableFilter::new(
            "a",
            FilterOperator::IsNull,
            ""
        )));
        assert!(is_active_table_filter(&TableFilter::new(
            "a",
            FilterOperator::IsNotNull,
            ""
        )));
        assert!(!is_active_table_filter(&TableFilter::new(
            "a",
            FilterOperator::Contains,
            ""
        )));
        assert!(is_active_table_filter(&TableFilter::new(
            "a",
            FilterOperator::Contains,
            " "
        )));
    }

    #[test]
    fn builds_safe_export_filenames() {
        assert_eq!(
            build_sql_export_file_name("shop", "orders"),
            "shop_orders_filter.sql"
        );
        assert_eq!(
            build_sql_export_file_name("my db!", "order/lines"),
            "my_db__order_lines_filter.sql"
        );
        assert_eq!(
            build_sql_export_file_name("client-db.v2", "data_2026"),
            "client-db.v2_data_2026_filter.sql"
        );
    }
}
