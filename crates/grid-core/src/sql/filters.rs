use std::fmt;

use serde::{Deserialize, Serialize};

use super::identifier::quote_mysql_identifier;

/// Filter operators in the same order and with the same wire names as the
/// Flutter `TableFilter.operators` list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterOperator {
    #[default]
    Contains,
    NotContains,
    Equals,
    NotEquals,
    StartsWith,
    EndsWith,
    GreaterThan,
    LessThan,
    GreaterEquals,
    LessEquals,
    IsNull,
    IsNotNull,
}

impl FilterOperator {
    pub const ALL: [FilterOperator; 12] = [
        FilterOperator::Contains,
        FilterOperator::NotContains,
        FilterOperator::Equals,
        FilterOperator::NotEquals,
        FilterOperator::StartsWith,
        FilterOperator::EndsWith,
        FilterOperator::GreaterThan,
        FilterOperator::LessThan,
        FilterOperator::GreaterEquals,
        FilterOperator::LessEquals,
        FilterOperator::IsNull,
        FilterOperator::IsNotNull,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            FilterOperator::Contains => "contains",
            FilterOperator::NotContains => "not_contains",
            FilterOperator::Equals => "equals",
            FilterOperator::NotEquals => "not_equals",
            FilterOperator::StartsWith => "starts_with",
            FilterOperator::EndsWith => "ends_with",
            FilterOperator::GreaterThan => "greater_than",
            FilterOperator::LessThan => "less_than",
            FilterOperator::GreaterEquals => "greater_equals",
            FilterOperator::LessEquals => "less_equals",
            FilterOperator::IsNull => "is_null",
            FilterOperator::IsNotNull => "is_not_null",
        }
    }

    /// Human-readable label, matching the Flutter dropdown labels.
    pub fn label(self) -> &'static str {
        match self {
            FilterOperator::Contains => "contains",
            FilterOperator::NotContains => "does not contain",
            FilterOperator::Equals => "equals",
            FilterOperator::NotEquals => "does not equal",
            FilterOperator::StartsWith => "starts with",
            FilterOperator::EndsWith => "ends with",
            FilterOperator::GreaterThan => ">",
            FilterOperator::LessThan => "<",
            FilterOperator::GreaterEquals => ">=",
            FilterOperator::LessEquals => "<=",
            FilterOperator::IsNull => "is empty",
            FilterOperator::IsNotNull => "is not empty",
        }
    }

    /// `NULL` checks ignore the value field.
    pub fn ignores_value(self) -> bool {
        matches!(self, FilterOperator::IsNull | FilterOperator::IsNotNull)
    }
}

impl fmt::Display for FilterOperator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableFilter {
    pub column_name: String,
    #[serde(default)]
    pub operator: FilterOperator,
    #[serde(default)]
    pub value: String,
}

impl TableFilter {
    pub fn new(
        column_name: impl Into<String>,
        operator: FilterOperator,
        value: impl Into<String>,
    ) -> Self {
        Self {
            column_name: column_name.into(),
            operator,
            value: value.into(),
        }
    }

    /// Build the filter condition, escaping embedded single quotes as `''`.
    pub fn to_sql(&self) -> String {
        let escaped_value = self.value.replace('\'', "''");
        let quoted_column = quote_mysql_identifier(&self.column_name);
        match self.operator {
            FilterOperator::Equals => format!("{quoted_column} = '{escaped_value}'"),
            FilterOperator::NotEquals => format!("{quoted_column} != '{escaped_value}'"),
            FilterOperator::Contains => format!("{quoted_column} LIKE '%{escaped_value}%'"),
            FilterOperator::NotContains => format!("{quoted_column} NOT LIKE '%{escaped_value}%'"),
            FilterOperator::StartsWith => format!("{quoted_column} LIKE '{escaped_value}%'"),
            FilterOperator::EndsWith => format!("{quoted_column} LIKE '%{escaped_value}'"),
            FilterOperator::GreaterThan => format!("{quoted_column} > '{escaped_value}'"),
            FilterOperator::LessThan => format!("{quoted_column} < '{escaped_value}'"),
            FilterOperator::GreaterEquals => format!("{quoted_column} >= '{escaped_value}'"),
            FilterOperator::LessEquals => format!("{quoted_column} <= '{escaped_value}'"),
            FilterOperator::IsNull => format!("{quoted_column} IS NULL"),
            FilterOperator::IsNotNull => format!("{quoted_column} IS NOT NULL"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FilterOperator, TableFilter};

    #[test]
    fn every_operator_renders_expected_sql() {
        let cases = [
            (FilterOperator::Contains, "`name` LIKE '%aki%'"),
            (FilterOperator::NotContains, "`name` NOT LIKE '%aki%'"),
            (FilterOperator::Equals, "`name` = 'aki'"),
            (FilterOperator::NotEquals, "`name` != 'aki'"),
            (FilterOperator::StartsWith, "`name` LIKE 'aki%'"),
            (FilterOperator::EndsWith, "`name` LIKE '%aki'"),
            (FilterOperator::GreaterThan, "`name` > 'aki'"),
            (FilterOperator::LessThan, "`name` < 'aki'"),
            (FilterOperator::GreaterEquals, "`name` >= 'aki'"),
            (FilterOperator::LessEquals, "`name` <= 'aki'"),
            (FilterOperator::IsNull, "`name` IS NULL"),
            (FilterOperator::IsNotNull, "`name` IS NOT NULL"),
        ];

        for (operator, expected) in cases {
            let filter = TableFilter::new("name", operator, "aki");
            assert_eq!(filter.to_sql(), expected, "operator {operator}");
        }
    }

    #[test]
    fn escapes_quotes_and_identifiers() {
        let filter = TableFilter::new("buyer`name", FilterOperator::Equals, "O'Hara");
        assert_eq!(filter.to_sql(), "`buyer``name` = 'O''Hara'");
    }

    #[test]
    fn null_operators_ignore_value() {
        let filter = TableFilter::new("archived_at", FilterOperator::IsNull, "ignored");
        assert_eq!(filter.to_sql(), "`archived_at` IS NULL");
    }

    #[test]
    fn operator_list_matches_flutter_order() {
        let names: Vec<&str> = FilterOperator::ALL.iter().map(|op| op.as_str()).collect();
        assert_eq!(
            names,
            [
                "contains",
                "not_contains",
                "equals",
                "not_equals",
                "starts_with",
                "ends_with",
                "greater_than",
                "less_than",
                "greater_equals",
                "less_equals",
                "is_null",
                "is_not_null",
            ]
        );
        assert_eq!(FilterOperator::default(), FilterOperator::Contains);
        assert_eq!(FilterOperator::NotContains.label(), "does not contain");
    }

    #[test]
    fn serde_uses_snake_case_operator_names() {
        let json = r#"{"column_name":"status","operator":"greater_equals","value":"100"}"#;
        let filter: TableFilter = serde_json::from_str(json).unwrap();
        assert_eq!(filter.operator, FilterOperator::GreaterEquals);
        assert_eq!(
            serde_json::to_string(&filter.operator).unwrap(),
            "\"greater_equals\""
        );
    }
}
