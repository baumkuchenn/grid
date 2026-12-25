use super::export::is_active_table_filter;
use super::filters::TableFilter;
use super::identifier::quote_mysql_identifier;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TablePageSql {
    pub data_query: String,
    pub count_query: String,
}

/// Build SQL for the paged table-browser path only.
///
/// Custom SQL execution intentionally stays on the full-result query path
/// until a UX explicitly adds paging or result limits for ad hoc queries.
pub fn build_table_page_sql(
    table_name: &str,
    filters: &[TableFilter],
    sort_column: Option<&str>,
    sort_ascending: bool,
    limit: i64,
    offset: i64,
) -> TablePageSql {
    let table_ref = quote_mysql_identifier(table_name);
    let where_clause = build_table_page_where_clause(filters);
    let order_by_clause = build_table_page_order_by_clause(sort_column, sort_ascending);

    TablePageSql {
        data_query: format!(
            "SELECT * FROM {table_ref}{where_clause}{order_by_clause} LIMIT {limit} OFFSET {offset}"
        ),
        count_query: format!("SELECT COUNT(*) FROM {table_ref}{where_clause}"),
    }
}

pub fn build_table_page_where_clause(filters: &[TableFilter]) -> String {
    let conditions: Vec<String> = filters
        .iter()
        .filter(|filter| is_active_table_filter(filter))
        .map(TableFilter::to_sql)
        .collect();
    if conditions.is_empty() {
        return String::new();
    }
    format!(" WHERE {}", conditions.join(" AND "))
}

pub fn build_table_page_order_by_clause(sort_column: Option<&str>, sort_ascending: bool) -> String {
    let Some(column) = sort_column else {
        return String::new();
    };
    let direction = if sort_ascending { "ASC" } else { "DESC" };
    format!(" ORDER BY {} {direction}", quote_mysql_identifier(column))
}

#[cfg(test)]
mod tests {
    use super::build_table_page_sql;
    use crate::sql::filters::{FilterOperator, TableFilter};

    #[test]
    fn builds_paged_data_and_count_queries_without_filters() {
        let sql = build_table_page_sql("orders", &[], None, true, 50, 100);

        assert_eq!(sql.data_query, "SELECT * FROM `orders` LIMIT 50 OFFSET 100");
        assert_eq!(sql.count_query, "SELECT COUNT(*) FROM `orders`");
    }

    #[test]
    fn applies_active_filters_to_both_queries_and_sort_only_to_data() {
        let filters = [
            TableFilter::new("status", FilterOperator::Equals, "paid"),
            TableFilter::new("notes", FilterOperator::Contains, ""),
            TableFilter::new("archived_at", FilterOperator::IsNull, ""),
        ];
        let sql = build_table_page_sql("orders", &filters, Some("created_at"), false, 50, 0);

        assert_eq!(
            sql.data_query,
            "SELECT * FROM `orders` WHERE `status` = 'paid' AND `archived_at` IS NULL ORDER BY `created_at` DESC LIMIT 50 OFFSET 0"
        );
        assert_eq!(
            sql.count_query,
            "SELECT COUNT(*) FROM `orders` WHERE `status` = 'paid' AND `archived_at` IS NULL"
        );
    }

    #[test]
    fn escapes_identifiers_and_filter_values() {
        let filters = [TableFilter::new(
            "buyer`name",
            FilterOperator::Equals,
            "O'Hara",
        )];
        let sql = build_table_page_sql("order`lines", &filters, Some("total`gross"), true, 25, 50);

        assert_eq!(
            sql.data_query,
            "SELECT * FROM `order``lines` WHERE `buyer``name` = 'O''Hara' ORDER BY `total``gross` ASC LIMIT 25 OFFSET 50"
        );
        assert_eq!(
            sql.count_query,
            "SELECT COUNT(*) FROM `order``lines` WHERE `buyer``name` = 'O''Hara'"
        );
    }
}
