//! Workspace shell state: schema tree, tabs, and connection health.
//!
//! Every async workspace request is tagged with the workspace session id plus
//! an epoch/request id so late results after leaving, reconnecting, or
//! refreshing are ignored instead of overwriting newer state.

use std::collections::HashSet;
use std::sync::Arc;

use grid_core::{
    clone_table_for_database, create_database_for_server, create_table_for_database,
    drop_database_for_server, drop_table_for_database, get_schema_overview,
    rename_database_for_server, truncate_table_for_database, ConnectionProfile, DatabaseSchema,
    PoolManager, SchemaOverview, SecretStore,
};

use super::query::QueryTabState;
use super::table::TableTabState;

/// Cap for the in-memory, per-session query history shared by query tabs.
pub const MAX_QUERY_HISTORY: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceStatus {
    Connecting,
    Connected(String),
    Error(String),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConnectionHealth {
    pub alive: bool,
    pub checking: bool,
}

#[derive(Debug, Default)]
pub struct SchemaState {
    pub loading: bool,
    pub error: Option<String>,
    pub databases: Vec<DatabaseSchema>,
    pub search: String,
    pub expanded: HashSet<String>,
    /// Databases manually collapsed while a search is active.
    pub search_collapsed: HashSet<String>,
    /// Monotonic id for schema load requests; stale responses are dropped.
    pub request_id: u64,
}

impl SchemaState {
    fn new() -> Self {
        Self {
            loading: true,
            error: None,
            databases: Vec::new(),
            search: String::new(),
            expanded: HashSet::new(),
            search_collapsed: HashSet::new(),
            request_id: 0,
        }
    }

    pub fn set_search(&mut self, value: String) {
        self.search = value;
        self.search_collapsed.clear();
    }

    pub fn clear_search(&mut self) {
        self.set_search(String::new());
    }

    pub fn search_active(&self) -> bool {
        !self.search.trim().is_empty()
    }

    pub fn is_expanded(&self, database: &str) -> bool {
        if self.search_active() {
            !self.search_collapsed.contains(database)
        } else {
            self.expanded.contains(database)
        }
    }

    pub fn toggle_database(&mut self, database: &str) {
        let target = if self.search_active() {
            &mut self.search_collapsed
        } else {
            &mut self.expanded
        };
        if !target.remove(database) {
            target.insert(database.to_string());
        }
    }

    /// Databases visible for the current search, with matching tables.
    /// Mirrors the Flutter sidebar filter: a database match keeps all tables.
    pub fn visible_databases(&self) -> Vec<VisibleDatabase<'_>> {
        let query = self.search.trim();
        let mut visible = Vec::new();
        for database in &self.databases {
            if query.is_empty() {
                visible.push(VisibleDatabase {
                    database,
                    tables: database.tables.iter().map(String::as_str).collect(),
                });
                continue;
            }

            let db_matches = schema_search_matches(&database.name, query);
            let tables: Vec<&str> = database
                .tables
                .iter()
                .map(String::as_str)
                .filter(|table| db_matches || schema_search_matches(table, query))
                .collect();
            if db_matches || !tables.is_empty() {
                visible.push(VisibleDatabase { database, tables });
            }
        }
        visible
    }
}

#[derive(Debug)]
pub struct VisibleDatabase<'a> {
    pub database: &'a DatabaseSchema,
    pub tables: Vec<&'a str>,
}

fn schema_search_compact(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        .collect()
}

fn schema_search_tokens(value: &str) -> Vec<String> {
    value
        .to_lowercase()
        .split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit()))
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect()
}

/// Port of the Flutter `_schemaSearchMatches` behavior: direct substring,
/// compact alphanumeric substring, then token coverage across separators.
pub fn schema_search_matches(value: &str, query: &str) -> bool {
    let trimmed_query = query.trim();
    if trimmed_query.is_empty() {
        return true;
    }

    let value_lower = value.to_lowercase();
    let query_lower = trimmed_query.to_lowercase();
    if value_lower.contains(&query_lower) {
        return true;
    }

    let value_compact = schema_search_compact(value);
    let query_compact = schema_search_compact(trimmed_query);
    if !query_compact.is_empty() && value_compact.contains(&query_compact) {
        return true;
    }

    let value_tokens = schema_search_tokens(value);
    let query_tokens = schema_search_tokens(trimmed_query);
    if query_tokens.is_empty() {
        return false;
    }

    query_tokens.iter().all(|query_token| {
        value_tokens.iter().any(|value_token| {
            value_token.contains(query_token) || value_token.starts_with(query_token)
        })
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabKind {
    Table { database: String, table: String },
    Query { database: String },
}

#[derive(Debug)]
pub struct WorkspaceTab {
    pub id: String,
    pub title: String,
    pub kind: TabKind,
    /// Per-tab state for table-browser tabs.
    pub table: Option<TableTabState>,
    /// Per-tab state for query-editor tabs.
    pub query: Option<QueryTabState>,
    /// Request id reserved for tab-scoped async results. Stale results are
    /// rejected.
    request_id: u64,
}

impl WorkspaceTab {
    fn table(database: &str, table: &str) -> Self {
        Self {
            id: format!("table_{database}_{table}"),
            title: table.to_string(),
            kind: TabKind::Table {
                database: database.to_string(),
                table: table.to_string(),
            },
            table: Some(TableTabState::new(database, table)),
            query: None,
            request_id: 0,
        }
    }

    fn query(sequence: u64, database: String) -> Self {
        Self {
            id: format!("query_{sequence}"),
            title: "New Query".to_string(),
            kind: TabKind::Query {
                database: database.clone(),
            },
            table: None,
            query: Some(QueryTabState::new(database)),
            request_id: 0,
        }
    }

    pub fn badge(&self) -> &'static str {
        match self.kind {
            TabKind::Table { .. } => "TBL",
            TabKind::Query { .. } => "SQL",
        }
    }

    pub fn table_state(&self) -> Option<&TableTabState> {
        self.table.as_ref()
    }

    pub fn query_state(&self) -> Option<&QueryTabState> {
        self.query.as_ref()
    }

    pub fn table_target(&self) -> Option<(&str, &str)> {
        match &self.kind {
            TabKind::Table { database, table } => Some((database, table)),
            TabKind::Query { .. } => None,
        }
    }

    pub fn database(&self) -> &str {
        match &self.kind {
            TabKind::Table { database, .. } | TabKind::Query { database } => database,
        }
    }

    /// Bump the tab request id so earlier in-flight async results for this
    /// tab are ignored.
    pub fn invalidate_request(&mut self) -> u64 {
        self.request_id = self.request_id.wrapping_add(1);
        self.request_id
    }

    /// Checked by table/query result handlers; covered by unit tests here
    /// as the Phase 3 request-id guard for tab data.
    #[allow(dead_code)]
    pub fn accepts_request(&self, request_id: u64) -> bool {
        request_id != 0 && self.request_id == request_id
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DdlDialogKind {
    CreateDatabase,
    RenameDatabase { old: String, tables: Vec<String> },
    DropDatabase { database: String },
    CreateTable { database: String },
    CloneTable { database: String, table: String },
    TruncateTable { database: String, table: String },
    DropTable { database: String, table: String },
}

impl DdlDialogKind {
    pub fn is_form(&self) -> bool {
        matches!(
            self,
            DdlDialogKind::CreateDatabase
                | DdlDialogKind::RenameDatabase { .. }
                | DdlDialogKind::CreateTable { .. }
                | DdlDialogKind::CloneTable { .. }
        )
    }

    pub fn is_destructive(&self) -> bool {
        matches!(
            self,
            DdlDialogKind::DropDatabase { .. }
                | DdlDialogKind::TruncateTable { .. }
                | DdlDialogKind::DropTable { .. }
        )
    }

    pub fn has_fk_checkbox(&self) -> bool {
        matches!(
            self,
            DdlDialogKind::TruncateTable { .. } | DdlDialogKind::DropTable { .. }
        )
    }
}

/// A validated DDL operation handed to the async runner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DdlRequest {
    CreateDatabase {
        name: String,
    },
    RenameDatabase {
        old: String,
        new: String,
        tables: Vec<String>,
    },
    DropDatabase {
        database: String,
    },
    CreateTable {
        database: String,
        table: String,
    },
    CloneTable {
        database: String,
        table: String,
        new_name: String,
        duplicate_data: bool,
    },
    TruncateTable {
        database: String,
        table: String,
        disable_fk: bool,
    },
    DropTable {
        database: String,
        table: String,
        disable_fk: bool,
    },
}

impl DdlRequest {
    /// Database whose cached pool can be closed after the operation succeeds.
    pub fn close_pool_database(&self) -> Option<&str> {
        match self {
            DdlRequest::DropDatabase { database }
            | DdlRequest::RenameDatabase { old: database, .. } => Some(database),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub struct DdlDialogState {
    pub kind: DdlDialogKind,
    pub name: String,
    pub duplicate_data: bool,
    pub disable_fk: bool,
    pub busy: bool,
    pub error: Option<String>,
    pub request_id: u64,
    pending: Option<DdlRequest>,
}

#[derive(Debug)]
pub struct DdlPlan {
    pub request_id: u64,
    pub request: DdlRequest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdlSuccess {
    pub message: String,
    pub close_pool_database: Option<String>,
    pub reload_tables: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DdlApply {
    Stale,
    Failed,
    Succeeded(DdlSuccess),
}

#[derive(Debug)]
pub struct WorkspaceState {
    pub session_id: u64,
    pub profile: ConnectionProfile,
    pub status: WorkspaceStatus,
    pub health: ConnectionHealth,
    pub schema: SchemaState,
    pub tabs: Vec<WorkspaceTab>,
    pub active_tab: Option<String>,
    pub sidebar_visible: bool,
    /// Bumped for every connect attempt so stale connect/heartbeat results
    /// from a previous attempt are ignored.
    pub connection_epoch: u64,
    pub heartbeat_seq: u64,
    pub ddl_dialog: Option<DdlDialogState>,
    pub ddl_seq: u64,
    /// Successful query texts, most recent first; in-memory for this
    /// workspace session only.
    pub query_history: Vec<String>,
    query_sequence: u64,
}

impl WorkspaceState {
    pub fn new(session_id: u64, profile: ConnectionProfile) -> Self {
        Self {
            session_id,
            profile,
            status: WorkspaceStatus::Connecting,
            health: ConnectionHealth::default(),
            schema: SchemaState::new(),
            tabs: Vec::new(),
            active_tab: None,
            sidebar_visible: true,
            connection_epoch: 0,
            heartbeat_seq: 0,
            ddl_dialog: None,
            ddl_seq: 0,
            query_history: Vec::new(),
            query_sequence: 0,
        }
    }

    /// Start a connect/reconnect attempt and invalidate earlier async work.
    pub fn begin_connect(&mut self) -> u64 {
        self.connection_epoch = self.connection_epoch.wrapping_add(1);
        self.heartbeat_seq = self.heartbeat_seq.wrapping_add(1);
        self.status = WorkspaceStatus::Connecting;
        self.health = ConnectionHealth::default();
        self.schema.request_id = self.schema.request_id.wrapping_add(1);
        self.schema.loading = true;
        self.schema.error = None;
        self.on_connection_lost();
        self.connection_epoch
    }

    /// Invalidate in-flight table/inspector/query work on every open tab.
    pub fn on_connection_lost(&mut self) {
        self.fail_ddl_on_connection_loss();
        for tab in &mut self.tabs {
            if let Some(table) = tab.table.as_mut() {
                table.on_connection_lost();
            }
            if let Some(query) = tab.query.as_mut() {
                query.on_connection_lost();
            }
        }
    }

    pub fn mark_connected(&mut self, version: String) {
        self.status = WorkspaceStatus::Connected(version);
        self.health = ConnectionHealth {
            alive: true,
            checking: false,
        };
    }

    pub fn mark_connect_error(&mut self, error: String) {
        self.status = WorkspaceStatus::Error(error);
        self.health = ConnectionHealth {
            alive: false,
            checking: false,
        };
    }

    pub fn begin_schema_load(&mut self) -> u64 {
        self.schema.request_id = self.schema.request_id.wrapping_add(1);
        self.schema.loading = true;
        self.schema.error = None;
        self.schema.request_id
    }

    /// Apply a schema response only if it belongs to the latest request.
    pub fn apply_schema_result(
        &mut self,
        request_id: u64,
        result: Result<SchemaOverview, String>,
    ) -> bool {
        if request_id != self.schema.request_id {
            return false;
        }
        self.schema.loading = false;
        match result {
            Ok(overview) => {
                self.schema.error = None;
                self.schema.databases = overview.databases;
            }
            Err(error) => {
                self.schema.error = Some(error);
            }
        }
        true
    }

    pub fn open_table_tab(&mut self, database: &str, table: &str) {
        let tab_id = format!("table_{database}_{table}");
        if !self.tabs.iter().any(|tab| tab.id == tab_id) {
            self.tabs.push(WorkspaceTab::table(database, table));
        }
        self.active_tab = Some(tab_id);
    }

    pub fn open_query_tab(&mut self) {
        self.query_sequence = self.query_sequence.wrapping_add(1);
        // Query tabs run against the profile's default database (empty when
        // the profile has none), matching the Flutter editor's empty
        // database name. Fully qualified SQL still works either way.
        let database = self.profile.database.clone().unwrap_or_default();
        let tab = WorkspaceTab::query(self.query_sequence, database);
        let tab_id = tab.id.clone();
        self.tabs.push(tab);
        self.active_tab = Some(tab_id);
    }

    /// Record a successful run at the front of the session history,
    /// de-duplicated and capped at [`MAX_QUERY_HISTORY`].
    pub fn record_query_history(&mut self, sql: String) {
        let sql = sql.trim().to_string();
        if sql.is_empty() {
            return;
        }
        self.query_history.retain(|entry| entry != &sql);
        self.query_history.insert(0, sql);
        self.query_history.truncate(MAX_QUERY_HISTORY);
    }

    pub fn clear_query_history(&mut self) {
        self.query_history.clear();
    }

    pub fn select_tab(&mut self, tab_id: &str) {
        if self.tabs.iter().any(|tab| tab.id == tab_id) {
            self.active_tab = Some(tab_id.to_string());
        }
    }

    pub fn close_tab(&mut self, tab_id: &str) {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == tab_id) else {
            return;
        };
        if let Some(query) = self.tabs[index].query.as_mut() {
            query.cancel_run();
        }
        self.tabs.remove(index);
        if self.active_tab.as_deref() == Some(tab_id) {
            self.active_tab = if self.tabs.is_empty() {
                None
            } else {
                Some(self.tabs[if index > 0 { index - 1 } else { 0 }].id.clone())
            };
        }
    }

    // -- DDL dialogs ---------------------------------------------------------

    pub fn open_ddl_dialog(&mut self, kind: DdlDialogKind) -> bool {
        if !matches!(self.status, WorkspaceStatus::Connected(_))
            || self.ddl_dialog.as_ref().is_some_and(|dialog| dialog.busy)
            || self.ddl_dialog.is_some()
        {
            return false;
        }
        let name = match &kind {
            DdlDialogKind::RenameDatabase { old, .. } => old.clone(),
            DdlDialogKind::CloneTable { table, .. } => format!("{table}_copy"),
            _ => String::new(),
        };
        let duplicate_data = matches!(kind, DdlDialogKind::CloneTable { .. });
        self.ddl_seq = self.ddl_seq.wrapping_add(1);
        self.ddl_dialog = Some(DdlDialogState {
            kind,
            name,
            duplicate_data,
            disable_fk: false,
            busy: false,
            error: None,
            request_id: 0,
            pending: None,
        });
        true
    }

    pub fn update_ddl_name(&mut self, value: String) -> bool {
        let Some(dialog) = self.ddl_dialog.as_mut() else {
            return false;
        };
        if dialog.busy {
            return false;
        }
        dialog.name = value;
        dialog.error = None;
        true
    }

    pub fn toggle_ddl_duplicate_data(&mut self) -> bool {
        let Some(dialog) = self.ddl_dialog.as_mut() else {
            return false;
        };
        if dialog.busy {
            return false;
        }
        dialog.duplicate_data = !dialog.duplicate_data;
        true
    }

    pub fn toggle_ddl_disable_fk(&mut self) -> bool {
        let Some(dialog) = self.ddl_dialog.as_mut() else {
            return false;
        };
        if dialog.busy {
            return false;
        }
        dialog.disable_fk = !dialog.disable_fk;
        true
    }

    pub fn close_ddl_dialog(&mut self) -> bool {
        if self.ddl_dialog.as_ref().is_none_or(|dialog| dialog.busy) {
            return false;
        }
        self.ddl_dialog = None;
        self.ddl_seq = self.ddl_seq.wrapping_add(1);
        true
    }

    pub fn ddl_busy(&self) -> bool {
        self.ddl_dialog.as_ref().is_some_and(|dialog| dialog.busy)
    }

    pub fn submit_ddl(&mut self) -> Option<DdlPlan> {
        let dialog = self.ddl_dialog.as_mut()?;
        if dialog.busy {
            return None;
        }
        let name = dialog.name.trim().to_string();
        let request = match &dialog.kind {
            DdlDialogKind::CreateDatabase => {
                if name.is_empty() {
                    dialog.error = Some("Enter a database name.".to_string());
                    return None;
                }
                DdlRequest::CreateDatabase { name }
            }
            DdlDialogKind::RenameDatabase { old, tables } => {
                if name.is_empty() {
                    dialog.error = Some("Enter a new database name.".to_string());
                    return None;
                }
                if name == *old {
                    dialog.error = Some("Enter a different database name.".to_string());
                    return None;
                }
                DdlRequest::RenameDatabase {
                    old: old.clone(),
                    new: name,
                    tables: tables.clone(),
                }
            }
            DdlDialogKind::DropDatabase { database } => DdlRequest::DropDatabase {
                database: database.clone(),
            },
            DdlDialogKind::CreateTable { database } => {
                if name.is_empty() {
                    dialog.error = Some("Enter a table name.".to_string());
                    return None;
                }
                DdlRequest::CreateTable {
                    database: database.clone(),
                    table: name,
                }
            }
            DdlDialogKind::CloneTable { database, table } => {
                if name.is_empty() {
                    dialog.error = Some("Enter a name for the cloned table.".to_string());
                    return None;
                }
                if name == *table {
                    dialog.error =
                        Some("Choose a different name for the cloned table.".to_string());
                    return None;
                }
                DdlRequest::CloneTable {
                    database: database.clone(),
                    table: table.clone(),
                    new_name: name,
                    duplicate_data: dialog.duplicate_data,
                }
            }
            DdlDialogKind::TruncateTable { database, table } => DdlRequest::TruncateTable {
                database: database.clone(),
                table: table.clone(),
                disable_fk: dialog.disable_fk,
            },
            DdlDialogKind::DropTable { database, table } => DdlRequest::DropTable {
                database: database.clone(),
                table: table.clone(),
                disable_fk: dialog.disable_fk,
            },
        };

        self.ddl_seq = self.ddl_seq.wrapping_add(1);
        let request_id = self.ddl_seq;
        let dialog = self.ddl_dialog.as_mut()?;
        dialog.busy = true;
        dialog.error = None;
        dialog.request_id = request_id;
        dialog.pending = Some(request.clone());
        Some(DdlPlan {
            request_id,
            request,
        })
    }

    pub fn apply_ddl_result(&mut self, request_id: u64, result: Result<u64, String>) -> DdlApply {
        let Some(dialog) = self.ddl_dialog.as_mut() else {
            return DdlApply::Stale;
        };
        if request_id == 0 || dialog.request_id != request_id {
            return DdlApply::Stale;
        }
        match result {
            Ok(_) => {
                let request = dialog.pending.clone();
                self.ddl_dialog = None;
                self.ddl_seq = self.ddl_seq.wrapping_add(1);
                let Some(request) = request else {
                    return DdlApply::Stale;
                };
                let (message, reload_tables) = match &request {
                    DdlRequest::CreateDatabase { name } => {
                        (format!("Database '{name}' created."), false)
                    }
                    DdlRequest::RenameDatabase { old, new, .. } => {
                        self.close_tabs_for_database(old);
                        (format!("Database renamed from '{old}' to '{new}'."), false)
                    }
                    DdlRequest::DropDatabase { database } => {
                        self.close_tabs_for_database(database);
                        (format!("Database '{database}' dropped."), false)
                    }
                    DdlRequest::CreateTable { table, .. } => {
                        (format!("Table '{table}' created."), false)
                    }
                    DdlRequest::CloneTable {
                        table, new_name, ..
                    } => (format!("Table '{table}' cloned to '{new_name}'."), false),
                    DdlRequest::TruncateTable { table, .. } => {
                        (format!("Table '{table}' truncated."), true)
                    }
                    DdlRequest::DropTable {
                        database, table, ..
                    } => {
                        self.close_table_tab(database, table);
                        (format!("Table '{table}' dropped."), false)
                    }
                };
                DdlApply::Succeeded(DdlSuccess {
                    message,
                    close_pool_database: request.close_pool_database().map(str::to_string),
                    reload_tables,
                })
            }
            Err(error) => {
                dialog.busy = false;
                dialog.error = Some(error);
                DdlApply::Failed
            }
        }
    }

    pub fn fail_ddl_on_connection_loss(&mut self) {
        if let Some(dialog) = self.ddl_dialog.as_mut() {
            if dialog.busy {
                dialog.busy = false;
                dialog.request_id = 0;
                dialog.error = Some("Connection lost. Reconnect before trying again.".to_string());
            }
        }
    }

    pub fn close_tabs_for_database(&mut self, database: &str) {
        let ids: Vec<String> = self
            .tabs
            .iter()
            .filter(|tab| tab.database() == database)
            .map(|tab| tab.id.clone())
            .collect();
        for id in ids {
            self.close_tab(&id);
        }
    }

    pub fn close_table_tab(&mut self, database: &str, table: &str) {
        let id = format!("table_{database}_{table}");
        self.close_tab(&id);
    }

    pub fn active_tab(&self) -> Option<&WorkspaceTab> {
        let active = self.active_tab.as_deref()?;
        self.tabs.iter().find(|tab| tab.id == active)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut WorkspaceTab> {
        let active = self.active_tab.clone()?;
        self.tabs.iter_mut().find(|tab| tab.id == active)
    }

    pub fn toggle_sidebar(&mut self) {
        self.sidebar_visible = !self.sidebar_visible;
    }

    pub fn schema_counts(&self) -> (usize, usize) {
        let tables = self
            .schema
            .databases
            .iter()
            .map(|database| database.tables.len())
            .sum();
        (self.schema.databases.len(), tables)
    }
}

/// Load the schema overview for a connected profile from its cached pool.
/// Reads no credentials and never creates a pool.
pub async fn load_schema(
    pool: Arc<PoolManager>,
    profile: ConnectionProfile,
) -> Result<SchemaOverview, String> {
    let Some(mysql_pool) = pool.cached_pool(&profile, None).await else {
        return Err("Connection pool is not available. Reconnect to load the schema.".to_string());
    };
    get_schema_overview(&mysql_pool)
        .await
        .map_err(|error| error.to_string())
}

async fn read_secret(
    secrets: Arc<dyn SecretStore>,
    profile_id: String,
) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || secrets.get_password(&profile_id))
        .await
        .map_err(|error| format!("Keyring task failed: {error}"))?
        .map_err(|error| format!("Could not read saved password: {error}"))
}

/// Run a DDL request, reading the saved password off the UI thread only when
/// the required pool is not cached yet.
pub async fn run_ddl(
    pool: Arc<PoolManager>,
    secrets: Arc<dyn SecretStore>,
    profile: ConnectionProfile,
    request: DdlRequest,
) -> Result<u64, String> {
    let pool_database = match &request {
        DdlRequest::CreateDatabase { .. }
        | DdlRequest::RenameDatabase { .. }
        | DdlRequest::DropDatabase { .. } => None,
        DdlRequest::CreateTable { database, .. }
        | DdlRequest::CloneTable { database, .. }
        | DdlRequest::TruncateTable { database, .. }
        | DdlRequest::DropTable { database, .. } => Some(database.as_str()),
    };
    let password = if pool.cached_pool(&profile, pool_database).await.is_some() {
        None
    } else {
        read_secret(secrets, profile.id.clone()).await?
    };
    let password = password.as_deref();
    let result = match &request {
        DdlRequest::CreateDatabase { name } => {
            create_database_for_server(&pool, &profile, password, name).await
        }
        DdlRequest::RenameDatabase { old, new, tables } => {
            rename_database_for_server(&pool, &profile, password, old, new, tables).await
        }
        DdlRequest::DropDatabase { database } => {
            drop_database_for_server(&pool, &profile, password, database).await
        }
        DdlRequest::CreateTable { database, table } => {
            create_table_for_database(&pool, &profile, password, database, table).await
        }
        DdlRequest::CloneTable {
            database,
            table,
            new_name,
            duplicate_data,
        } => {
            clone_table_for_database(
                &pool,
                &profile,
                password,
                database,
                table,
                new_name,
                *duplicate_data,
            )
            .await
        }
        DdlRequest::TruncateTable {
            database,
            table,
            disable_fk,
        } => {
            truncate_table_for_database(&pool, &profile, password, database, table, *disable_fk)
                .await
        }
        DdlRequest::DropTable {
            database,
            table,
            disable_fk,
        } => drop_table_for_database(&pool, &profile, password, database, table, *disable_fk).await,
    };
    result.map_err(|error| error.to_string())
}

/// Heartbeat check against the cached pool (`SELECT 1`).
pub async fn heartbeat(pool: Arc<PoolManager>, profile: ConnectionProfile) -> bool {
    pool.check_cached_connection(&profile, None).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> ConnectionProfile {
        ConnectionProfile {
            id: "p1".to_string(),
            name: "Local".to_string(),
            host: "127.0.0.1".to_string(),
            port: 3306,
            user: "root".to_string(),
            database: None,
        }
    }

    fn workspace() -> WorkspaceState {
        WorkspaceState::new(1, profile())
    }

    fn overview(databases: &[(&str, &[&str])]) -> SchemaOverview {
        SchemaOverview {
            databases: databases
                .iter()
                .map(|(name, tables)| DatabaseSchema {
                    name: (*name).to_string(),
                    tables: tables.iter().map(|table| (*table).to_string()).collect(),
                })
                .collect(),
        }
    }

    #[test]
    fn sidebar_search_matches_schema_names_across_separators() {
        let mut state = workspace();
        let request_id = state.begin_schema_load();
        assert!(state.apply_schema_result(
            request_id,
            Ok(overview(&[
                ("analytics", &["partner_ginee_orders", "customer_profiles"]),
                ("partner_data", &["all_orders"]),
            ])),
        ));

        let visible_tables = |state: &SchemaState| -> Vec<String> {
            state
                .visible_databases()
                .into_iter()
                .flat_map(|database| {
                    database
                        .tables
                        .into_iter()
                        .map(|table| format!("{}.{}", database.database.name, table))
                })
                .collect()
        };

        state.schema.set_search("partner ginee order".to_string());
        assert_eq!(
            visible_tables(&state.schema),
            vec!["analytics.partner_ginee_orders"]
        );

        state.schema.set_search("gineeorder".to_string());
        assert_eq!(
            visible_tables(&state.schema),
            vec!["analytics.partner_ginee_orders"]
        );

        state.schema.set_search("partner data".to_string());
        assert_eq!(
            visible_tables(&state.schema),
            vec!["partner_data.all_orders"]
        );

        state.schema.set_search("totally unrelated".to_string());
        assert!(state.schema.visible_databases().is_empty());
    }

    #[test]
    fn sidebar_database_match_keeps_all_tables_and_toggle_respects_search() {
        let mut state = workspace();
        let request_id = state.begin_schema_load();
        state.apply_schema_result(
            request_id,
            Ok(overview(&[
                ("analytics", &["orders", "profiles"]),
                ("partner_data", &["all_orders"]),
            ])),
        );

        state.schema.set_search("analytics".to_string());
        let visible = state.schema.visible_databases();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].tables, vec!["orders", "profiles"]);
        assert!(state.schema.is_expanded("analytics"));

        state.schema.toggle_database("analytics");
        assert!(!state.schema.is_expanded("analytics"));

        state.schema.clear_search();
        assert!(!state.schema.is_expanded("analytics"));
        state.schema.toggle_database("analytics");
        assert!(state.schema.is_expanded("analytics"));
    }

    #[test]
    fn schema_request_ids_drop_stale_loads() {
        let mut state = workspace();
        let first = state.begin_schema_load();
        let second = state.begin_schema_load();

        assert!(!state.apply_schema_result(first, Ok(overview(&[("stale", &["old_table"])])),));
        assert!(state.schema.loading);
        assert!(state.schema.databases.is_empty());

        assert!(state.apply_schema_result(second, Ok(overview(&[("fresh", &["table"])]))));
        assert!(!state.schema.loading);
        assert_eq!(state.schema.databases[0].name, "fresh");

        let third = state.begin_schema_load();
        assert!(state.apply_schema_result(third, Err("boom".to_string())));
        assert_eq!(state.schema.error.as_deref(), Some("boom"));
        assert_eq!(state.schema.databases[0].name, "fresh");
    }

    #[test]
    fn reconnect_invalidates_in_flight_schema_and_heartbeat_results() {
        let mut state = workspace();
        let epoch = state.begin_connect();
        state.mark_connected("9.7.1".to_string());
        let schema_request = state.begin_schema_load();

        let next_epoch = state.begin_connect();
        assert_ne!(epoch, next_epoch);
        assert_eq!(state.status, WorkspaceStatus::Connecting);
        assert!(!state.apply_schema_result(schema_request, Ok(overview(&[("old", &[])])),));
        assert!(state.schema.databases.is_empty());
    }

    #[test]
    fn opening_table_tabs_reuses_existing_tab() {
        let mut state = workspace();
        state.open_table_tab("shop", "orders");
        state.open_table_tab("shop", "customers");
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(state.active_tab.as_deref(), Some("table_shop_customers"));

        state.open_table_tab("shop", "orders");
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(state.active_tab.as_deref(), Some("table_shop_orders"));
        assert_eq!(state.active_tab().unwrap().title, "orders");
    }

    #[test]
    fn query_tabs_open_select_and_close_to_previous_tab() {
        let mut state = workspace();
        state.open_table_tab("shop", "orders");
        state.open_query_tab();
        let query_tab = state.active_tab().unwrap().id.clone();
        assert_eq!(state.tabs.len(), 2);

        state.open_table_tab("shop", "customers");
        state.select_tab(&query_tab);
        assert_eq!(state.active_tab.as_deref(), Some(query_tab.as_str()));

        state.close_tab(&query_tab);
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(
            state.active_tab.as_deref(),
            Some("table_shop_orders"),
            "closing the active tab falls back to the previous tab"
        );

        state.close_tab("table_shop_orders");
        state.close_tab("table_shop_customers");
        assert!(state.tabs.is_empty());
        assert_eq!(state.active_tab, None);
    }

    #[test]
    fn closing_active_first_tab_selects_next_and_search_toggle_resets() {
        let mut state = workspace();
        state.open_table_tab("shop", "orders");
        state.open_table_tab("shop", "customers");
        state.open_query_tab();
        state.select_tab("table_shop_orders");
        state.select_tab("table_shop_orders");
        state.close_tab("table_shop_orders");
        assert_eq!(
            state.active_tab.as_deref(),
            Some("table_shop_customers"),
            "closing the first tab falls back to the new first tab"
        );

        state.schema.set_search("shop".to_string());
        assert!(state.schema.is_expanded("shop"));
        state.schema.toggle_database("shop");
        assert!(!state.schema.is_expanded("shop"));
        state.schema.set_search("shop".to_string());
        assert!(state.schema.is_expanded("shop"));
    }

    #[test]
    fn tab_request_ids_reject_stale_results() {
        let mut state = workspace();
        state.open_table_tab("shop", "orders");
        let tab = state.active_tab_mut().unwrap();
        let first = tab.invalidate_request();
        assert!(tab.accepts_request(first));
        let second = tab.invalidate_request();
        assert_ne!(first, second);
        assert!(!tab.accepts_request(first));
        assert!(tab.accepts_request(second));
        assert!(!tab.accepts_request(0));
    }

    #[test]
    fn ddl_dialog_validates_names_and_tracks_busy_state() {
        let mut state = workspace();
        assert!(
            !state.open_ddl_dialog(DdlDialogKind::CreateDatabase),
            "DDL requires a connected workspace"
        );
        let epoch = state.begin_connect();
        state.mark_connected("9.7.1".to_string());
        assert_eq!(state.connection_epoch, epoch);

        assert!(state.open_ddl_dialog(DdlDialogKind::CreateDatabase));
        assert!(!state.open_ddl_dialog(DdlDialogKind::CreateDatabase));
        assert!(state.submit_ddl().is_none());
        assert_eq!(
            state.ddl_dialog.as_ref().unwrap().error.as_deref(),
            Some("Enter a database name.")
        );

        assert!(state.update_ddl_name("  reports  ".into()));
        let plan = state.submit_ddl().unwrap();
        assert_eq!(
            plan.request,
            DdlRequest::CreateDatabase {
                name: "reports".into()
            }
        );
        assert!(state.ddl_busy());
        assert!(!state.close_ddl_dialog());
        assert!(state.submit_ddl().is_none());

        assert_eq!(
            state.apply_ddl_result(plan.request_id + 1, Ok(0)),
            DdlApply::Stale
        );
        assert!(state.ddl_busy());
        assert_eq!(
            state.apply_ddl_result(plan.request_id, Err("boom".into())),
            DdlApply::Failed
        );
        assert!(!state.ddl_busy());
        assert_eq!(
            state.ddl_dialog.as_ref().unwrap().error.as_deref(),
            Some("boom")
        );
        let plan = state.submit_ddl().unwrap();
        assert_eq!(
            state.apply_ddl_result(plan.request_id, Ok(0)),
            DdlApply::Succeeded(DdlSuccess {
                message: "Database 'reports' created.".into(),
                close_pool_database: None,
                reload_tables: false,
            })
        );
        assert!(state.ddl_dialog.is_none());
    }

    #[test]
    fn ddl_clone_rename_and_fk_options_are_passed_to_requests() {
        let mut state = workspace();
        state.begin_connect();
        state.mark_connected("9.7.1".to_string());
        let request = state.begin_schema_load();
        state.apply_schema_result(request, Ok(overview(&[("shop", &["orders", "customers"])])));

        assert!(state.open_ddl_dialog(DdlDialogKind::CloneTable {
            database: "shop".into(),
            table: "orders".into(),
        }));
        {
            let dialog = state.ddl_dialog.as_ref().unwrap();
            assert_eq!(dialog.name, "orders_copy");
            assert!(dialog.duplicate_data);
        }
        assert!(state.toggle_ddl_duplicate_data());
        assert!(state.update_ddl_name("orders".into()));
        assert!(
            state.submit_ddl().is_none(),
            "rename to same table rejected"
        );
        assert!(state.update_ddl_name("orders_2".into()));
        let plan = state.submit_ddl().unwrap();
        assert_eq!(
            plan.request,
            DdlRequest::CloneTable {
                database: "shop".into(),
                table: "orders".into(),
                new_name: "orders_2".into(),
                duplicate_data: false,
            }
        );
        state.apply_ddl_result(plan.request_id, Ok(0));

        assert!(state.open_ddl_dialog(DdlDialogKind::TruncateTable {
            database: "shop".into(),
            table: "orders".into(),
        }));
        assert!(state.toggle_ddl_disable_fk());
        let plan = state.submit_ddl().unwrap();
        assert_eq!(
            plan.request,
            DdlRequest::TruncateTable {
                database: "shop".into(),
                table: "orders".into(),
                disable_fk: true,
            }
        );
        assert_eq!(
            state.apply_ddl_result(plan.request_id, Ok(0)),
            DdlApply::Succeeded(DdlSuccess {
                message: "Table 'orders' truncated.".into(),
                close_pool_database: None,
                reload_tables: true,
            })
        );

        assert!(state.open_ddl_dialog(DdlDialogKind::DropTable {
            database: "shop".into(),
            table: "orders".into(),
        }));
        assert!(state.toggle_ddl_disable_fk());
        let plan = state.submit_ddl().unwrap();
        assert_eq!(
            plan.request,
            DdlRequest::DropTable {
                database: "shop".into(),
                table: "orders".into(),
                disable_fk: true,
            }
        );
        state.apply_ddl_result(plan.request_id, Ok(0));

        assert!(state.open_ddl_dialog(DdlDialogKind::RenameDatabase {
            old: "shop".into(),
            tables: vec!["orders".into(), "customers".into()],
        }));
        assert_eq!(state.ddl_dialog.as_ref().unwrap().name, "shop");
        assert!(state.submit_ddl().is_none(), "same name rejected");
        assert!(state.update_ddl_name("store".into()));
        let plan = state.submit_ddl().unwrap();
        assert_eq!(
            plan.request,
            DdlRequest::RenameDatabase {
                old: "shop".into(),
                new: "store".into(),
                tables: vec!["orders".into(), "customers".into()],
            }
        );
        let applied = state.apply_ddl_result(plan.request_id, Ok(0));
        assert_eq!(
            applied,
            DdlApply::Succeeded(DdlSuccess {
                message: "Database renamed from 'shop' to 'store'.".into(),
                close_pool_database: Some("shop".into()),
                reload_tables: false,
            })
        );
    }

    #[test]
    fn ddl_success_closes_affected_tabs_and_failure_keeps_dialog() {
        let mut state = workspace();
        state.begin_connect();
        state.mark_connected("9.7.1".to_string());
        state.open_table_tab("shop", "orders");
        state.open_table_tab("shop", "customers");
        state.open_table_tab("analytics", "events");
        state.open_query_tab();

        assert!(state.open_ddl_dialog(DdlDialogKind::DropTable {
            database: "shop".into(),
            table: "orders".into(),
        }));
        let plan = state.submit_ddl().unwrap();
        assert_eq!(plan.request.close_pool_database(), None);
        state.apply_ddl_result(plan.request_id, Ok(0));
        assert!(state.tabs.iter().all(|tab| tab.id != "table_shop_orders"));
        assert_eq!(state.tabs.len(), 3);

        assert!(state.open_ddl_dialog(DdlDialogKind::DropDatabase {
            database: "shop".into(),
        }));
        let plan = state.submit_ddl().unwrap();
        assert_eq!(
            plan.request.close_pool_database(),
            Some("shop"),
            "dropping a database closes its cached pool"
        );
        assert_eq!(
            state.apply_ddl_result(plan.request_id, Ok(0)),
            DdlApply::Succeeded(DdlSuccess {
                message: "Database 'shop' dropped.".into(),
                close_pool_database: Some("shop".into()),
                reload_tables: false,
            })
        );
        assert!(state.tabs.iter().all(|tab| tab.database() != "shop"));
        assert_eq!(state.tabs.len(), 2);
    }

    #[test]
    fn ddl_failure_and_connection_loss_recover_without_closing_tabs() {
        let mut state = workspace();
        state.begin_connect();
        state.mark_connected("9.7.1".to_string());
        state.open_table_tab("shop", "orders");
        assert!(state.open_ddl_dialog(DdlDialogKind::DropTable {
            database: "shop".into(),
            table: "orders".into(),
        }));
        let plan = state.submit_ddl().unwrap();
        assert_eq!(
            state.apply_ddl_result(plan.request_id, Err("fk constraint".into())),
            DdlApply::Failed
        );
        assert!(state.ddl_dialog.is_some());
        assert_eq!(state.tabs.len(), 1);
        assert_eq!(
            state.ddl_dialog.as_ref().unwrap().error.as_deref(),
            Some("fk constraint")
        );

        let plan = state.submit_ddl().unwrap();
        state.on_connection_lost();
        assert!(!state.ddl_busy());
        assert!(state.ddl_dialog.as_ref().unwrap().error.is_some());
        assert_eq!(
            state.apply_ddl_result(plan.request_id, Ok(0)),
            DdlApply::Stale
        );
        assert!(state.close_ddl_dialog());
    }

    #[test]
    fn sidebar_badge_and_targets_match_tab_kind() {
        let mut state = workspace();
        state.open_table_tab("shop", "orders");
        let table = state.active_tab().unwrap();
        assert_eq!(table.badge(), "TBL");
        assert_eq!(table.database(), "shop");
        assert_eq!(table.table_target(), Some(("shop", "orders")));

        state.open_query_tab();
        let query = state.active_tab().unwrap();
        assert_eq!(query.badge(), "SQL");
        assert_eq!(query.table_target(), None);
        assert_eq!(query.database(), "");
        assert!(query.query_state().is_some());
        assert!(query.table_state().is_none());
    }

    #[test]
    fn query_tabs_use_profile_database_and_history_is_capped_and_deduped() {
        let mut profile = profile();
        profile.database = Some("shop".into());
        let mut state = WorkspaceState::new(1, profile);
        state.open_query_tab();
        let tab = state.active_tab().unwrap();
        assert_eq!(tab.database(), "shop");
        assert_eq!(tab.query_state().unwrap().database, "shop");

        state.record_query_history("  SELECT 1  ".into());
        state.record_query_history("SELECT 2".into());
        state.record_query_history("SELECT 1".into());
        state.record_query_history("   ".into());
        assert_eq!(
            state.query_history,
            vec!["SELECT 1".to_string(), "SELECT 2".to_string()],
            "re-runs move to the front; blank SQL is skipped"
        );

        for index in 0..(MAX_QUERY_HISTORY + 5) {
            state.record_query_history(format!("SELECT {index}"));
        }
        assert_eq!(state.query_history.len(), MAX_QUERY_HISTORY);
        assert_eq!(
            state.query_history[0],
            format!("SELECT {}", MAX_QUERY_HISTORY + 4)
        );

        state.clear_query_history();
        assert!(state.query_history.is_empty());
    }

    #[test]
    fn query_tabs_carry_running_state_through_connection_loss_and_close() {
        let mut state = workspace();
        state.open_query_tab();
        let tab_id = state.active_tab().unwrap().id.clone();
        let plan = state
            .tabs
            .iter_mut()
            .find(|tab| tab.id == tab_id)
            .unwrap()
            .query
            .as_mut()
            .unwrap()
            .begin_run("SELECT SLEEP(30)".into())
            .unwrap();

        state.on_connection_lost();
        let query = state.active_tab().unwrap().query_state().unwrap();
        assert!(!query.running);
        assert!(query.error.is_some(), "running query fails on disconnect");

        let plan2 = state
            .tabs
            .iter_mut()
            .find(|tab| tab.id == tab_id)
            .unwrap()
            .query
            .as_mut()
            .unwrap()
            .begin_run("SELECT SLEEP(30)".into())
            .unwrap();
        state.close_tab(&tab_id);
        assert!(state.tabs.is_empty());
        assert_ne!(plan.request_id, plan2.request_id);
    }
}
