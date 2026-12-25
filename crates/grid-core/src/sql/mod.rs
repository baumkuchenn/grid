//! Pure MySQL SQL builders.
//!
//! The UI must never assemble SQL by hand; everything lives here and is unit
//! tested with the same escaping expectations as the Flutter app.

pub mod export;
pub mod filters;
pub mod identifier;
pub mod inspector;
pub mod mutation;
pub mod table_page;

pub use export::{build_filtered_select_sql, build_sql_export_file_name, is_active_table_filter};
pub use filters::{FilterOperator, TableFilter};
pub use identifier::quote_mysql_identifier;
pub use inspector::{
    build_describe_table_sql, build_show_index_sql, build_table_inspector_sql, TableInspectorSql,
};
pub use mutation::{
    build_clone_table_sql, build_create_database_sql, build_create_table_sql,
    build_delete_rows_sql, build_drop_database_sql, build_drop_table_sql, build_insert_row_sql,
    build_rename_database_sql, build_truncate_table_sql, build_update_cell_sql,
    cell_value_sql_literal, escape_mysql_string, is_editable_type, mysql_string_literal,
    parse_edit_value, CloneTableSql, EditValue, RenameDatabaseSql,
};
pub use table_page::{
    build_table_page_order_by_clause, build_table_page_sql, build_table_page_where_clause,
    TablePageSql,
};
