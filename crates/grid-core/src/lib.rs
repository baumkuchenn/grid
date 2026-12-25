//! UI-agnostic MySQL core for Grid.
//!
//! This crate must never depend on a UI toolkit. The Iced app (and any future
//! egui fallback) talks to MySQL only through these types.

pub mod connection;
pub mod error;
pub mod mutation;
pub mod query;
pub mod schema;
pub mod sql;
pub mod storage;
pub mod table;
pub mod value;

pub use connection::{test_connection, ConnectionProfile, PoolManager};
pub use error::{CoreError, CoreResult};
pub use mutation::{
    clone_table_for_database, create_database_for_server, create_table_for_database,
    delete_rows_for_database, drop_database_for_server, drop_table_for_database,
    insert_row_for_database, rename_database_for_server, truncate_table_for_database,
    update_cell_for_database, CellUpdate,
};
pub use query::{
    execute_action, run_query, run_query_cancellable, run_query_for_database,
    run_query_for_database_cancellable, server_version, ColumnMeta, QueryResult,
};
pub use schema::{get_schema_overview, DatabaseSchema, SchemaOverview};
pub use sql::{
    build_clone_table_sql, build_create_database_sql, build_create_table_sql,
    build_delete_rows_sql, build_describe_table_sql, build_drop_database_sql, build_drop_table_sql,
    build_filtered_select_sql, build_insert_row_sql, build_rename_database_sql,
    build_show_index_sql, build_sql_export_file_name, build_table_inspector_sql,
    build_table_page_order_by_clause, build_table_page_sql, build_table_page_where_clause,
    build_truncate_table_sql, build_update_cell_sql, cell_value_sql_literal, escape_mysql_string,
    is_active_table_filter, is_editable_type, mysql_string_literal, parse_edit_value,
    quote_mysql_identifier, CloneTableSql, EditValue, FilterOperator, RenameDatabaseSql,
    TableFilter, TableInspectorSql, TablePageSql,
};
pub use storage::{
    default_config_path, default_legacy_path, import_legacy, inspect_legacy_import, KeyringStore,
    LegacyImportReport, LegacySummary, ProfileStore, SecretStore, KEYRING_SERVICE,
};
pub use table::{
    describe_table_for_database, run_describe_table, run_show_indexes, run_table_page,
    run_table_page_for_database, show_indexes_for_database, PageRequest, SortSpec, TablePage,
};
pub use value::CellValue;
