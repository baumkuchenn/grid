//! UI-agnostic MySQL core for Grid.
//!
//! This crate must never depend on a UI toolkit. The Iced app (and any future
//! egui fallback) talks to MySQL only through these types.

pub mod connection;
pub mod error;
pub mod query;
pub mod schema;
pub mod sql;
pub mod storage;
pub mod table;
pub mod value;

pub use connection::{test_connection, ConnectionProfile, PoolManager};
pub use error::{CoreError, CoreResult};
pub use query::{execute_action, run_query, server_version, ColumnMeta, QueryResult};
pub use schema::{get_schema_overview, DatabaseSchema, SchemaOverview};
pub use sql::{
    build_filtered_select_sql, build_sql_export_file_name, build_table_page_order_by_clause,
    build_table_page_sql, build_table_page_where_clause, is_active_table_filter,
    quote_mysql_identifier, FilterOperator, TableFilter, TablePageSql,
};
pub use storage::{
    default_config_path, default_legacy_path, import_legacy, inspect_legacy_import, KeyringStore,
    LegacyImportReport, LegacySummary, ProfileStore, SecretStore, KEYRING_SERVICE,
};
pub use table::{run_table_page, PageRequest, SortSpec, TablePage};
pub use value::CellValue;
