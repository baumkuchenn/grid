//! Table-browser state, page/filter/sort logic, modals, and async loaders.
//!
//! All page, inspector, and export work is driven by explicit request ids so
//! late results are dropped when filters, sort, page, modal, or connection
//! state changes. SQL building stays in `grid-core`.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use grid_core::{
    build_filtered_select_sql, build_sql_export_file_name, describe_table_for_database,
    is_active_table_filter, run_table_page_for_database, show_indexes_for_database, CellValue,
    ConnectionProfile, FilterOperator, PageRequest, PoolManager, QueryResult, SecretStore,
    SortSpec, TableFilter, TablePage,
};
use iced::widget::{scrollable, Id};

pub const PAGE_SIZE: i64 = 50;
pub const FILTER_DEBOUNCE: Duration = Duration::from_millis(350);

pub const SELECTION_COLUMN_WIDTH: f32 = 44.0;
pub const MIN_COLUMN_WIDTH: f32 = 48.0;
const GRID_MIN_COLUMN_WIDTH: f32 = 96.0;
const GRID_MAX_COLUMN_WIDTH: f32 = 280.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellPosition {
    pub row: usize,
    pub col: usize,
}

#[derive(Debug, Clone, Default)]
pub struct SelectionSnapshot {
    pub rows: Vec<bool>,
    pub cell: Option<CellPosition>,
    pub all_selected: bool,
    #[allow(dead_code)]
    pub some_selected: bool,
}

#[derive(Debug, Clone)]
pub enum GridColumnKind {
    Select,
    Data { name: String, type_name: String },
}

#[derive(Debug, Clone)]
pub struct GridColumn {
    pub kind: GridColumnKind,
    pub data_index: Option<usize>,
    pub width: f32,
    pub resize_offset: Option<f32>,
    /// `Some(ascending)` when this column is the active sort.
    pub sorted: Option<bool>,
    pub selection: Arc<SelectionSnapshot>,
}

impl GridColumn {
    fn selection(width: f32) -> Self {
        Self {
            kind: GridColumnKind::Select,
            data_index: None,
            width,
            resize_offset: None,
            sorted: None,
            selection: Arc::new(SelectionSnapshot::default()),
        }
    }

    fn data(index: usize, name: String, type_name: String, width: f32) -> Self {
        Self {
            kind: GridColumnKind::Data { name, type_name },
            data_index: Some(index),
            width,
            resize_offset: None,
            sorted: None,
            selection: Arc::new(SelectionSnapshot::default()),
        }
    }

    pub fn is_selection(&self) -> bool {
        matches!(self.kind, GridColumnKind::Select)
    }

    pub fn name(&self) -> Option<&str> {
        match &self.kind {
            GridColumnKind::Data { name, .. } => Some(name.as_str()),
            GridColumnKind::Select => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    Columns,
    Indexes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorQueryKind {
    Columns,
    Indexes,
}

#[derive(Debug, Clone, Default)]
pub struct InspectorQueryState {
    pub loading: bool,
    pub error: Option<String>,
    pub result: Option<QueryResult>,
}

#[derive(Debug)]
pub struct InspectorState {
    pub tab: InspectorTab,
    pub columns: InspectorQueryState,
    pub indexes: InspectorQueryState,
    pub request_id: u64,
}

impl InspectorState {
    fn loading(request_id: u64) -> Self {
        Self {
            tab: InspectorTab::Columns,
            columns: InspectorQueryState {
                loading: true,
                ..InspectorQueryState::default()
            },
            indexes: InspectorQueryState {
                loading: true,
                ..InspectorQueryState::default()
            },
            request_id,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportStatus {
    Idle,
    Exporting,
    Success,
    Error,
}

#[derive(Debug)]
pub struct ExportState {
    pub sql: String,
    pub status: ExportStatus,
    pub message: String,
    pub request_id: u64,
}

#[derive(Debug)]
pub struct TableTabState {
    pub database: String,
    pub table: String,
    pub page: usize,
    pub page_size: i64,
    pub sort: Option<SortSpec>,
    pub filters: Vec<TableFilter>,
    pub show_filter_bar: bool,
    pub result: Option<QueryResult>,
    pub total_rows: i64,
    pub loading: bool,
    pub loading_count: bool,
    pub error: Option<String>,
    pub request_id: u64,
    pub debounce_seq: u64,
    pub selected_rows: HashSet<usize>,
    pub selected_cell: Option<CellPosition>,
    pub columns: Vec<GridColumn>,
    pub header_id: Id,
    pub body_id: Id,
    pub resizing: Option<(usize, f32)>,
    pub inspector: Option<InspectorState>,
    pub export: Option<ExportState>,
    inspector_seq: u64,
    export_seq: u64,
}

#[derive(Debug, Clone)]
pub enum TableMessage {
    ToggleFilterBar,
    FilterAdd,
    FilterClear,
    FilterRemove(usize),
    FilterColumnChanged {
        index: usize,
        column: String,
    },
    FilterOperatorChanged {
        index: usize,
        operator: FilterOperator,
    },
    FilterValueChanged {
        index: usize,
        value: String,
    },
    SortColumn(usize),
    PreviousPage,
    NextPage,
    Refresh,
    ToggleRow(usize),
    ToggleAllRows,
    SelectCell {
        row: usize,
        col: usize,
    },
    CopyAll,
    CopySelection,
    OpenInspector,
    CloseInspector,
    InspectorTab(InspectorTab),
    OpenExport,
    ExportRequest,
    CloseExport,
    Synced(scrollable::AbsoluteOffset),
    ResizeColumn(usize, f32),
    ResizeFinished,
}

fn next_id(value: &mut u64) -> u64 {
    *value = value.wrapping_add(1);
    if *value == 0 {
        *value = 1;
    }
    *value
}

impl TableTabState {
    pub fn new(database: impl Into<String>, table: impl Into<String>) -> Self {
        Self {
            database: database.into(),
            table: table.into(),
            page: 0,
            page_size: PAGE_SIZE,
            sort: None,
            filters: Vec::new(),
            show_filter_bar: false,
            result: None,
            total_rows: 0,
            loading: false,
            loading_count: false,
            error: None,
            request_id: 0,
            debounce_seq: 0,
            selected_rows: HashSet::new(),
            selected_cell: None,
            columns: Vec::new(),
            header_id: Id::unique(),
            body_id: Id::unique(),
            resizing: None,
            inspector: None,
            export: None,
            inspector_seq: 0,
            export_seq: 0,
        }
    }

    pub fn offset(&self) -> i64 {
        self.page as i64 * self.page_size
    }

    pub fn page_request(&self) -> PageRequest {
        PageRequest {
            database: self.database.clone(),
            table: self.table.clone(),
            offset: self.offset(),
            limit: self.page_size,
            sort: self.sort.clone(),
            filters: self.filters.clone(),
        }
    }

    pub fn active_filter_count(&self) -> usize {
        self.filters
            .iter()
            .filter(|filter| is_active_table_filter(filter))
            .count()
    }

    pub fn has_active_filters(&self) -> bool {
        self.filters.iter().any(is_active_table_filter)
    }

    /// Starting a fetch invalidates earlier page results and pending filter
    /// debounce timers, clears the selection, and enters the loading state.
    pub fn begin_page_load(&mut self) -> u64 {
        let request_id = next_id(&mut self.request_id);
        next_id(&mut self.debounce_seq);
        self.loading = true;
        self.loading_count = true;
        self.error = None;
        self.selected_rows.clear();
        self.selected_cell = None;
        self.sync_columns();
        request_id
    }

    pub fn apply_page_result(
        &mut self,
        request_id: u64,
        result: Result<TablePage, String>,
    ) -> bool {
        if request_id == 0 || self.request_id != request_id {
            return false;
        }
        self.loading = false;
        self.loading_count = false;
        match result {
            Ok(page) => {
                self.error = None;
                self.result = Some(page.result);
                self.total_rows = page.total_rows.max(0);
                self.ensure_columns();
            }
            Err(error) => {
                self.error = Some(error);
            }
        }
        true
    }

    pub fn current_page_display(&self) -> usize {
        self.page + 1
    }

    pub fn total_pages(&self) -> usize {
        if self.total_rows <= 0 {
            return 1;
        }
        let page_size = self.page_size.max(1);
        ((self.total_rows + page_size - 1) / page_size) as usize
    }

    pub fn can_previous_page(&self) -> bool {
        self.page > 0 && !self.loading
    }

    pub fn can_next_page(&self) -> bool {
        !self.loading && ((self.page as i64 + 1) * self.page_size) < self.total_rows
    }

    pub fn previous_page(&mut self) -> bool {
        if !self.can_previous_page() {
            return false;
        }
        self.page -= 1;
        self.clear_selection();
        true
    }

    pub fn next_page(&mut self) -> bool {
        if !self.can_next_page() {
            return false;
        }
        self.page += 1;
        self.clear_selection();
        true
    }

    pub fn cycle_sort(&mut self, data_col_index: usize) -> bool {
        let Some(column) = self
            .result
            .as_ref()
            .and_then(|result| result.columns.get(data_col_index))
            .map(|column| column.name.clone())
        else {
            return false;
        };

        self.page = 0;
        self.clear_selection();
        self.sort = match &self.sort {
            Some(sort) if sort.column == column => {
                if sort.ascending {
                    Some(SortSpec::new(column, false))
                } else {
                    None
                }
            }
            _ => Some(SortSpec::new(column, true)),
        };
        self.sync_columns();
        true
    }

    pub fn toggle_filter_bar(&mut self) {
        self.show_filter_bar = !self.show_filter_bar;
    }

    pub fn add_filter(&mut self) -> bool {
        let Some(first_column) = self
            .result
            .as_ref()
            .and_then(|result| result.columns.first())
            .map(|column| column.name.clone())
        else {
            return false;
        };
        self.filters
            .push(TableFilter::new(first_column, FilterOperator::Contains, ""));
        true
    }

    fn reset_for_filter_change(&mut self) -> u64 {
        self.page = 0;
        next_id(&mut self.request_id);
        self.loading = false;
        self.loading_count = true;
        self.clear_selection();
        next_id(&mut self.debounce_seq)
    }

    pub fn clear_filters(&mut self) -> bool {
        if self.filters.is_empty() {
            return false;
        }
        self.filters.clear();
        self.reset_for_filter_change();
        true
    }

    pub fn remove_filter(&mut self, index: usize) -> bool {
        if index >= self.filters.len() {
            return false;
        }
        self.filters.remove(index);
        self.reset_for_filter_change();
        true
    }

    pub fn update_filter_column(&mut self, index: usize, column: String) -> bool {
        let Some(filter) = self.filters.get_mut(index) else {
            return false;
        };
        filter.column_name = column;
        self.reset_for_filter_change();
        true
    }

    pub fn update_filter_operator(&mut self, index: usize, operator: FilterOperator) -> bool {
        let Some(filter) = self.filters.get_mut(index) else {
            return false;
        };
        filter.operator = operator;
        self.reset_for_filter_change();
        true
    }

    pub fn update_filter_value(&mut self, index: usize, value: String) -> Option<u64> {
        let filter = self.filters.get_mut(index)?;
        filter.value = value;
        Some(self.reset_for_filter_change())
    }

    pub fn accepts_debounce(&self, seq: u64) -> bool {
        seq != 0 && self.debounce_seq == seq
    }

    pub fn select_cell(&mut self, row: usize, col: usize) -> bool {
        let valid = self
            .result
            .as_ref()
            .and_then(|result| result.rows.get(row))
            .is_some_and(|cells| col < cells.len());
        if !valid {
            return false;
        }
        self.selected_rows.clear();
        self.selected_cell = Some(CellPosition { row, col });
        self.sync_columns();
        true
    }

    pub fn toggle_row(&mut self, row: usize) -> bool {
        let valid = self
            .result
            .as_ref()
            .is_some_and(|result| row < result.rows.len());
        if !valid {
            return false;
        }
        self.selected_cell = None;
        if !self.selected_rows.remove(&row) {
            self.selected_rows.insert(row);
        }
        self.sync_columns();
        true
    }

    pub fn toggle_all_rows(&mut self) -> bool {
        let Some(row_count) = self.result.as_ref().map(|result| result.rows.len()) else {
            return false;
        };
        if row_count == 0 {
            return false;
        }
        self.selected_cell = None;
        let all_selected = (0..row_count).all(|row| self.selected_rows.contains(&row));
        if all_selected {
            self.selected_rows.clear();
        } else {
            self.selected_rows = (0..row_count).collect();
        }
        self.sync_columns();
        true
    }

    pub fn clear_selection(&mut self) {
        self.selected_rows.clear();
        self.selected_cell = None;
        self.sync_columns();
    }

    pub fn has_selection(&self) -> bool {
        self.selected_cell.is_some() || !self.selected_rows.is_empty()
    }

    pub fn selection_count(&self) -> usize {
        if self.selected_cell.is_some() {
            1
        } else {
            self.selected_rows.len()
        }
    }

    pub fn copy_all_payload(&self) -> Option<(String, String)> {
        let result = self.result.as_ref()?;
        let rows = result.rows.len();
        let message = format!(
            "Copied {rows} row{} as TSV.",
            if rows == 1 { "" } else { "s" }
        );
        Some((result.to_tsv(), message))
    }

    pub fn copy_selection_payload(&self) -> Option<(String, String)> {
        if let Some(cell) = self.selected_cell {
            let value = self
                .result
                .as_ref()?
                .rows
                .get(cell.row)?
                .get(cell.col)?
                .display();
            return Some((value, "Copied cell value.".to_string()));
        }
        if self.selected_rows.is_empty() {
            return None;
        }
        let result = self.result.as_ref()?;
        let mut rows: Vec<usize> = self
            .selected_rows
            .iter()
            .copied()
            .filter(|row| *row < result.rows.len())
            .collect();
        rows.sort_unstable();
        if rows.is_empty() {
            return None;
        }
        let text = rows
            .iter()
            .map(|row| {
                result.rows[*row]
                    .iter()
                    .map(CellValue::display)
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\n");
        let count = rows.len();
        Some((
            text,
            format!(
                "Copied {count} row{} as TSV.",
                if count == 1 { "" } else { "s" }
            ),
        ))
    }

    pub fn copy_shortcut_payload(&self) -> Option<(String, String)> {
        self.copy_selection_payload()
            .or_else(|| self.copy_all_payload())
    }

    pub fn export_file_name(&self) -> String {
        build_sql_export_file_name(&self.database, &self.table)
    }

    pub fn open_inspector(&mut self) -> u64 {
        let request_id = next_id(&mut self.inspector_seq);
        self.inspector = Some(InspectorState::loading(request_id));
        request_id
    }

    pub fn close_inspector(&mut self) {
        self.inspector = None;
        next_id(&mut self.inspector_seq);
    }

    pub fn set_inspector_tab(&mut self, tab: InspectorTab) {
        if let Some(inspector) = self.inspector.as_mut() {
            inspector.tab = tab;
        }
    }

    pub fn apply_inspector_result(
        &mut self,
        request_id: u64,
        kind: InspectorQueryKind,
        result: Result<QueryResult, String>,
    ) -> bool {
        let Some(inspector) = self.inspector.as_mut() else {
            return false;
        };
        if request_id == 0 || inspector.request_id != request_id {
            return false;
        }
        let state = match kind {
            InspectorQueryKind::Columns => &mut inspector.columns,
            InspectorQueryKind::Indexes => &mut inspector.indexes,
        };
        state.loading = false;
        match result {
            Ok(result) => {
                state.result = Some(result);
                state.error = None;
            }
            Err(error) => {
                state.error = Some(error);
            }
        }
        true
    }

    pub fn open_export_preview(&mut self) -> bool {
        if !self.has_active_filters() {
            return false;
        }
        let sql = build_filtered_select_sql(
            &self.database,
            &self.table,
            &self.filters,
            self.sort.as_ref().map(|sort| sort.column.as_str()),
            self.sort.as_ref().is_none_or(|sort| sort.ascending),
        );
        self.export = Some(ExportState {
            sql,
            status: ExportStatus::Idle,
            message: String::new(),
            request_id: 0,
        });
        true
    }

    pub fn begin_export(&mut self) -> Option<(u64, String)> {
        let export = self.export.as_mut()?;
        if export.status == ExportStatus::Exporting {
            return None;
        }
        let request_id = next_id(&mut self.export_seq);
        let sql = export.sql.clone();
        export.request_id = request_id;
        export.status = ExportStatus::Exporting;
        export.message = "Choosing destination...".to_string();
        Some((request_id, sql))
    }

    pub fn apply_export_result(
        &mut self,
        request_id: u64,
        result: Result<Option<String>, String>,
    ) -> bool {
        let Some(export) = self.export.as_mut() else {
            return false;
        };
        if request_id == 0 || export.request_id != request_id {
            return false;
        }
        match result {
            Ok(Some(path)) => {
                export.status = ExportStatus::Success;
                export.message = format!("Exported to {path}");
            }
            Ok(None) => {
                export.status = ExportStatus::Idle;
                export.message.clear();
            }
            Err(error) => {
                export.status = ExportStatus::Error;
                export.message = format!("Export failed: {error}");
            }
        }
        true
    }

    pub fn exporting(&self) -> bool {
        self.export
            .as_ref()
            .is_some_and(|export| export.status == ExportStatus::Exporting)
    }

    pub fn close_export(&mut self) -> bool {
        if self.exporting() {
            return false;
        }
        self.export = None;
        next_id(&mut self.export_seq);
        true
    }

    pub fn dismiss_modal(&mut self) -> bool {
        if self.exporting() {
            return false;
        }
        if self.inspector.is_some() {
            self.close_inspector();
            return true;
        }
        if self.export.is_some() {
            return self.close_export();
        }
        false
    }

    pub fn resize_column(&mut self, grid_column: usize, delta: f32) {
        let Some(column) = self.columns.get_mut(grid_column) else {
            return;
        };
        if column.is_selection() {
            return;
        }
        self.resizing = Some((grid_column, delta));
        if let Some(column) = self.columns.get_mut(grid_column) {
            column.resize_offset = Some(delta);
        }
    }

    pub fn finish_resize(&mut self) {
        self.commit_resize();
        self.resizing = None;
    }

    fn commit_resize(&mut self) {
        if let Some((index, delta)) = self.resizing.take() {
            if let Some(column) = self.columns.get_mut(index) {
                column.width = (column.width + delta).max(MIN_COLUMN_WIDTH);
                column.resize_offset = None;
            }
        }
    }

    /// Mark any in-flight work stale and surface a reconnect hint. Keeps the
    /// last loaded rows visible behind the offline state when possible.
    pub fn on_connection_lost(&mut self) {
        let was_loading = self.loading;
        next_id(&mut self.request_id);
        next_id(&mut self.debounce_seq);
        self.loading = false;
        self.loading_count = false;
        if was_loading {
            self.error = Some(
                "Connection lost while loading this page. Reconnect to try again.".to_string(),
            );
        }
        if self.inspector.is_some() {
            let inspector_request = next_id(&mut self.inspector_seq);
            if let Some(inspector) = self.inspector.as_mut() {
                inspector.request_id = inspector_request;
                for query in [&mut inspector.columns, &mut inspector.indexes] {
                    if query.loading {
                        query.loading = false;
                        query.error = Some(
                            "Connection lost. Reconnect and reopen the inspector.".to_string(),
                        );
                    }
                }
            }
        }
        self.sync_columns();
    }

    fn ensure_columns(&mut self) {
        let Some(result) = self.result.as_ref() else {
            self.columns.clear();
            return;
        };
        let same_columns = self.columns.len().saturating_sub(1) == result.columns.len()
            && self
                .columns
                .iter()
                .filter_map(GridColumn::name)
                .zip(result.columns.iter().map(|column| column.name.as_str()))
                .all(|(existing, next)| existing == next)
            && self
                .columns
                .iter()
                .filter(|column| !column.is_selection())
                .count()
                == result.columns.len();

        if same_columns {
            self.sync_columns();
            return;
        }

        let sample_count = result.rows.len().min(30);
        let mut columns = Vec::with_capacity(result.columns.len() + 1);
        columns.push(GridColumn::selection(SELECTION_COLUMN_WIDTH));
        for (index, meta) in result.columns.iter().enumerate() {
            let longest_cell = result
                .rows
                .iter()
                .take(sample_count)
                .filter_map(|row| row.get(index).map(|cell| cell.display().chars().count()));
            let longest = longest_cell
                .chain(std::iter::once(meta.name.chars().count()))
                .max()
                .unwrap_or(0);
            let width =
                (longest as f32 * 8.0 + 32.0).clamp(GRID_MIN_COLUMN_WIDTH, GRID_MAX_COLUMN_WIDTH);
            columns.push(GridColumn::data(
                index,
                meta.name.clone(),
                meta.type_name.clone(),
                width,
            ));
        }
        self.columns = columns;
        self.sync_columns();
    }

    fn sync_columns(&mut self) {
        let row_count = self.result.as_ref().map_or(0, |result| result.rows.len());
        let rows: Vec<bool> = (0..row_count)
            .map(|row| self.selected_rows.contains(&row))
            .collect();
        let snapshot = Arc::new(SelectionSnapshot {
            all_selected: row_count > 0 && rows.iter().all(|selected| *selected),
            some_selected: rows.iter().any(|selected| *selected),
            rows,
            cell: self.selected_cell,
        });
        let sort = self
            .sort
            .as_ref()
            .map(|sort| (sort.column.clone(), sort.ascending));
        for column in &mut self.columns {
            column.selection = Arc::clone(&snapshot);
            column.sorted = match (&column.kind, &sort) {
                (GridColumnKind::Data { name, .. }, Some((column_name, ascending))) => {
                    (name == column_name).then_some(*ascending)
                }
                _ => None,
            };
        }
    }
}

// ---------------------------------------------------------------------------
// Async loaders
// ---------------------------------------------------------------------------

async fn read_secret(
    secrets: Arc<dyn SecretStore>,
    profile_id: String,
) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || secrets.get_password(&profile_id))
        .await
        .map_err(|error| format!("Keyring task failed: {error}"))?
        .map_err(|error| format!("Could not read saved password: {error}"))
}

/// Table browsing uses a pool keyed by profile + table database. Workspace
/// connect creates the default pool; a table in another database lazily opens
/// its own pool (credentials are read off the UI thread and never logged).
async fn database_password(
    pool: &PoolManager,
    secrets: Arc<dyn SecretStore>,
    profile: &ConnectionProfile,
    database: &str,
) -> Result<Option<String>, String> {
    if pool.cached_pool(profile, Some(database)).await.is_some() {
        return Ok(None);
    }
    read_secret(secrets, profile.id.clone()).await
}

pub async fn load_table_page(
    pool: Arc<PoolManager>,
    secrets: Arc<dyn SecretStore>,
    profile: ConnectionProfile,
    request: PageRequest,
) -> Result<TablePage, String> {
    let database = request.database.clone();
    let password = database_password(&pool, secrets, &profile, &database).await?;
    run_table_page_for_database(&pool, &profile, password.as_deref(), &database, &request)
        .await
        .map_err(|error| format!("Could not load table {database}.{}: {error}", request.table))
}

pub async fn load_inspector_query(
    pool: Arc<PoolManager>,
    secrets: Arc<dyn SecretStore>,
    profile: ConnectionProfile,
    database: String,
    table: String,
    kind: InspectorQueryKind,
) -> Result<QueryResult, String> {
    let password = database_password(&pool, secrets, &profile, &database).await?;
    match kind {
        InspectorQueryKind::Columns => {
            describe_table_for_database(&pool, &profile, password.as_deref(), &database, &table)
                .await
        }
        InspectorQueryKind::Indexes => {
            show_indexes_for_database(&pool, &profile, password.as_deref(), &database, &table).await
        }
    }
    .map_err(|error| error.to_string())
}

pub(crate) fn ensure_sql_extension(path: PathBuf) -> PathBuf {
    if path
        .to_string_lossy()
        .to_ascii_lowercase()
        .ends_with(".sql")
    {
        path
    } else {
        let mut value = path.into_os_string();
        value.push(".sql");
        PathBuf::from(value)
    }
}

/// Show the native save dialog and write the exported SQL off the UI thread.
/// `Ok(None)` means the user cancelled the dialog.
pub async fn save_export_sql(
    default_file_name: String,
    sql: String,
) -> Result<Option<String>, String> {
    let Some(handle) = rfd::AsyncFileDialog::new()
        .set_title("Export filter SQL")
        .set_file_name(&default_file_name)
        .add_filter("SQL", &["sql"])
        .save_file()
        .await
    else {
        return Ok(None);
    };

    let path = ensure_sql_extension(handle.path().to_path_buf());
    let display = path.display().to_string();
    let write_path = path;
    tokio::task::spawn_blocking(move || std::fs::write(&write_path, sql.as_bytes()))
        .await
        .map_err(|error| format!("Save task failed: {error}"))?
        .map_err(|error| error.to_string())?;
    Ok(Some(display))
}

#[cfg(test)]
mod tests {
    use super::*;
    use grid_core::ColumnMeta;

    fn result() -> QueryResult {
        QueryResult {
            columns: vec![
                ColumnMeta {
                    name: "id".into(),
                    type_name: "INT".into(),
                },
                ColumnMeta {
                    name: "name".into(),
                    type_name: "VARCHAR".into(),
                },
            ],
            rows: vec![
                vec![CellValue::Int(1), CellValue::Text("Aki".into())],
                vec![CellValue::Int(2), CellValue::Text("Budi".into())],
                vec![CellValue::Int(3), CellValue::Null],
            ],
            affected_rows: 0,
            elapsed: Default::default(),
        }
    }

    fn loaded() -> TableTabState {
        let mut state = TableTabState::new("shop", "orders");
        let request = state.begin_page_load();
        assert!(state.apply_page_result(
            request,
            Ok(TablePage {
                result: result(),
                total_rows: 120,
            })
        ));
        state
    }

    #[test]
    fn page_request_uses_fifty_row_pages_and_state_filters() {
        let mut state = TableTabState::new("shop", "orders");
        state.page = 2;
        state.sort = Some(SortSpec::new("id", false));
        state.filters = vec![TableFilter::new("name", FilterOperator::Contains, "A")];
        let request = state.page_request();
        assert_eq!(request.database, "shop");
        assert_eq!(request.table, "orders");
        assert_eq!(request.offset, 100);
        assert_eq!(request.limit, 50);
        assert_eq!(request.sort, Some(SortSpec::new("id", false)));
        assert_eq!(request.filters.len(), 1);
    }

    #[test]
    fn sort_click_cycles_asc_desc_clear_and_resets_page_selection() {
        let mut state = loaded();
        state.total_rows = 200;
        state.page = 2;
        state.select_cell(0, 0);

        assert!(state.cycle_sort(1));
        assert_eq!(state.sort, Some(SortSpec::new("name", true)));
        assert_eq!(state.page, 0);
        assert!(!state.has_selection());
        assert_eq!(state.columns[2].sorted, Some(true));

        assert!(state.cycle_sort(1));
        assert_eq!(state.sort, Some(SortSpec::new("name", false)));
        assert_eq!(state.columns[2].sorted, Some(false));

        assert!(state.cycle_sort(1));
        assert_eq!(state.sort, None);
        assert_eq!(state.columns[2].sorted, None);
        assert!(!state.cycle_sort(9));
    }

    #[test]
    fn filter_updates_reset_page_count_flag_and_debounce_sequence() {
        let mut state = loaded();
        state.page = 2;
        assert!(state.add_filter());
        assert_eq!(state.filters.len(), 1);
        assert_eq!(state.filters[0].column_name, "id");
        assert_eq!(state.filters[0].operator, FilterOperator::Contains);

        let first = state.update_filter_value(0, "A".into()).unwrap();
        assert_eq!(state.page, 0);
        assert!(state.loading_count);
        assert_eq!(state.active_filter_count(), 1);

        let second = state.update_filter_value(0, "Ak".into()).unwrap();
        assert_ne!(first, second);
        assert!(!state.accepts_debounce(first));
        assert!(state.accepts_debounce(second));

        assert!(state.update_filter_operator(0, FilterOperator::IsNull));
        assert_eq!(
            state.active_filter_count(),
            1,
            "NULL filters are active without a value"
        );
        assert!(!state.accepts_debounce(second));

        assert!(state.remove_filter(0));
        assert!(!state.remove_filter(0));
        assert_eq!(state.active_filter_count(), 0);
    }

    #[test]
    fn null_filter_active_rule_and_clear_filters() {
        let mut state = loaded();
        state.add_filter();
        assert_eq!(state.active_filter_count(), 0);
        assert!(!state.has_active_filters());
        state.update_filter_operator(0, FilterOperator::IsNotNull);
        assert_eq!(state.active_filter_count(), 1);
        state.add_filter();
        state.update_filter_value(1, " ".into());
        assert_eq!(state.active_filter_count(), 2);
        assert!(state.clear_filters());
        assert!(state.filters.is_empty());
        assert!(!state.clear_filters());
    }

    #[test]
    fn pagination_boundaries_and_loading_disable() {
        let mut state = loaded();
        assert_eq!(state.total_pages(), 3);
        assert_eq!(state.current_page_display(), 1);
        assert!(!state.can_previous_page());
        assert!(state.can_next_page());
        assert!(state.next_page());
        assert_eq!(state.page, 1);
        assert!(state.previous_page());
        assert_eq!(state.page, 0);
        assert!(!state.previous_page());

        state.page = 2;
        assert!(!state.can_next_page(), "last partial page has no next");
        state.loading = true;
        assert!(!state.can_previous_page());
        assert!(!state.can_next_page());
        assert_eq!(TableTabState::new("a", "b").total_pages(), 1);
    }

    #[test]
    fn stale_page_results_and_errors_are_guarded() {
        let mut state = loaded();
        let old_rows = state.result.as_ref().unwrap().rows.clone();
        let first = state.begin_page_load();
        assert!(state.loading);
        let second = state.begin_page_load();
        assert!(!state.apply_page_result(
            first,
            Ok(TablePage {
                result: QueryResult::default(),
                total_rows: 0,
            })
        ));
        assert!(state.loading);

        assert!(state.apply_page_result(second, Err("boom".into())));
        assert!(!state.loading);
        assert_eq!(state.error.as_deref(), Some("boom"));
        assert_eq!(state.result.as_ref().unwrap().rows, old_rows);
        assert!(!state.apply_page_result(0, Err("ignored".into())));
    }

    #[test]
    fn cell_and_row_selection_copy_payloads() {
        let mut state = loaded();
        assert!(state.select_cell(1, 1));
        assert_eq!(
            state.copy_selection_payload(),
            Some(("Budi".to_string(), "Copied cell value.".to_string()))
        );

        assert!(state.toggle_row(0));
        assert!(state.toggle_row(2));
        assert_eq!(state.selected_cell, None);
        assert_eq!(state.selection_count(), 2);
        assert_eq!(
            state.copy_selection_payload(),
            Some((
                "1\tAki\n3\tNULL".to_string(),
                "Copied 2 rows as TSV.".to_string()
            ))
        );

        assert!(state.toggle_all_rows());
        assert_eq!(state.selected_rows.len(), 3);
        assert!(state.toggle_all_rows());
        assert!(state.selected_rows.is_empty());

        assert_eq!(
            state.copy_all_payload().unwrap().0,
            "id\tname\n1\tAki\n2\tBudi\n3\tNULL"
        );
        assert_eq!(
            state.copy_shortcut_payload().unwrap().0,
            "id\tname\n1\tAki\n2\tBudi\n3\tNULL"
        );
        assert!(!state.toggle_row(99));
    }

    #[test]
    fn column_widths_survive_reload_but_rebuild_for_new_columns() {
        let mut state = loaded();
        let base = state.columns[1].width;
        state.resize_column(1, 20.0);
        state.resize_column(1, 40.0);
        assert_eq!(
            state.columns[1].width, base,
            "drag offset is not committed per move"
        );
        assert_eq!(state.columns[1].resize_offset, Some(40.0));
        state.finish_resize();
        assert_eq!(state.columns[1].width, base + 40.0);
        assert_eq!(state.columns[1].resize_offset, None);
        let wide = state.columns[1].width;
        assert!(wide > 96.0);

        let request = state.begin_page_load();
        state.apply_page_result(
            request,
            Ok(TablePage {
                result: result(),
                total_rows: 3,
            }),
        );
        assert_eq!(
            state.columns[1].width, wide,
            "same columns keep resized width"
        );

        let mut changed = result();
        changed.columns.push(ColumnMeta {
            name: "extra".into(),
            type_name: "TEXT".into(),
        });
        let request = state.begin_page_load();
        state.apply_page_result(
            request,
            Ok(TablePage {
                result: changed,
                total_rows: 3,
            }),
        );
        assert_eq!(state.columns.len(), 4);
        assert_eq!(state.columns[3].name(), Some("extra"));
    }

    #[test]
    fn inspector_tracks_tabs_and_stale_results() {
        let mut state = loaded();
        let first = state.open_inspector();
        assert_eq!(state.inspector.as_ref().unwrap().tab, InspectorTab::Columns);
        assert!(state.inspector.as_ref().unwrap().columns.loading);
        state.set_inspector_tab(InspectorTab::Indexes);
        assert_eq!(state.inspector.as_ref().unwrap().tab, InspectorTab::Indexes);

        assert!(state.apply_inspector_result(first, InspectorQueryKind::Columns, Ok(result())));
        assert!(!state.inspector.as_ref().unwrap().columns.loading);
        assert!(state.inspector.as_ref().unwrap().indexes.loading);

        state.close_inspector();
        assert!(!state.apply_inspector_result(
            first,
            InspectorQueryKind::Indexes,
            Err("late".into())
        ));

        let second = state.open_inspector();
        assert!(state.apply_inspector_result(second, InspectorQueryKind::Indexes, Ok(result())));
        assert!(state.dismiss_modal());
        assert!(state.inspector.is_none());
    }

    #[test]
    fn export_preview_requires_active_filters_and_tracks_status() {
        let mut state = loaded();
        assert!(!state.open_export_preview());

        state.add_filter();
        assert!(
            !state.open_export_preview(),
            "empty contains filter is inactive"
        );
        state.update_filter_value(0, "Aki".into());
        assert!(state.open_export_preview());
        let sql = state.export.as_ref().unwrap().sql.clone();
        assert_eq!(
            sql,
            "SELECT * FROM `shop`.`orders` WHERE `id` LIKE '%Aki%';"
        );
        assert_eq!(state.export_file_name(), "shop_orders_filter.sql");

        let (req, exported_sql) = state.begin_export().unwrap();
        assert_eq!(exported_sql, sql);
        assert!(state.exporting());
        assert!(state.begin_export().is_none());
        assert!(!state.close_export());
        assert!(!state.dismiss_modal(), "Esc cannot close while exporting");

        assert!(!state.apply_export_result(req.saturating_sub(1), Ok(Some("ignored.sql".into()))));
        assert!(state.apply_export_result(req, Ok(Some("/tmp/shop_orders_filter.sql".into()))));
        assert_eq!(state.export.as_ref().unwrap().status, ExportStatus::Success);
        assert_eq!(
            state.export.as_ref().unwrap().message,
            "Exported to /tmp/shop_orders_filter.sql"
        );
        assert!(state.close_export());
        assert!(state.export.is_none());
    }

    #[test]
    fn filter_edit_invalidates_inflight_request_and_new_debounce_still_runs() {
        let mut state = loaded();
        state.add_filter();
        let old_request = state.begin_page_load();
        assert!(state.loading);

        let debounce = state.update_filter_value(0, "Ak".into()).unwrap();
        assert!(!state.loading);
        assert!(state.loading_count);
        assert!(state.accepts_debounce(debounce));
        assert!(!state.apply_page_result(
            old_request,
            Ok(TablePage {
                result: QueryResult::default(),
                total_rows: 999,
            })
        ));
        assert_eq!(state.total_rows, 120);

        let next_request = state.begin_page_load();
        assert!(!state.accepts_debounce(debounce));
        assert_eq!(next_request, old_request + 2);
    }

    #[test]
    fn page_changes_clear_selection_and_sorted_export_includes_order_by() {
        let mut state = loaded();
        state.total_rows = 120;
        state.next_page();
        assert_eq!(state.page, 1);
        state.select_cell(0, 0);
        assert!(state.has_selection());
        assert!(state.previous_page());
        assert!(!state.has_selection());

        state.cycle_sort(0);
        state.cycle_sort(0);
        state.add_filter();
        state.update_filter_value(0, "Aki".into());
        assert!(state.open_export_preview());
        assert_eq!(
            state.export.as_ref().unwrap().sql,
            "SELECT * FROM `shop`.`orders` WHERE `id` LIKE '%Aki%' ORDER BY `id` DESC;"
        );

        let (request, _) = state.begin_export().unwrap();
        assert!(state.apply_export_result(request, Ok(None)));
        assert_eq!(state.export.as_ref().unwrap().status, ExportStatus::Idle);
        assert!(state.export.as_ref().unwrap().message.is_empty());
    }

    #[test]
    fn connection_loss_when_idle_keeps_loaded_rows() {
        let mut state = loaded();
        state.on_connection_lost();
        assert!(!state.loading);
        assert!(state.result.is_some());
        assert!(state.error.is_none());
        assert!(state.begin_page_load() > 0);
    }

    #[test]
    fn connection_loss_invalidates_inflight_page_and_inspector() {
        let mut state = loaded();
        let page = state.begin_page_load();
        let inspector = state.open_inspector();
        state.on_connection_lost();
        assert!(!state.loading);
        assert!(state.error.is_some());
        assert!(!state.apply_page_result(
            page,
            Ok(TablePage {
                result: QueryResult::default(),
                total_rows: 0,
            })
        ));
        assert!(!state.apply_inspector_result(
            inspector,
            InspectorQueryKind::Columns,
            Ok(result())
        ));
        assert!(state.inspector.as_ref().unwrap().columns.error.is_some());
    }

    #[test]
    fn save_dialog_paths_always_end_with_sql() {
        assert_eq!(
            ensure_sql_extension(PathBuf::from("/tmp/export.sql")),
            PathBuf::from("/tmp/export.sql")
        );
        assert_eq!(
            ensure_sql_extension(PathBuf::from("/tmp/export.SQL")),
            PathBuf::from("/tmp/export.SQL")
        );
        assert_eq!(
            ensure_sql_extension(PathBuf::from("/tmp/export")),
            PathBuf::from("/tmp/export.sql")
        );
        assert_eq!(
            ensure_sql_extension(PathBuf::from("/tmp/export.txt")),
            PathBuf::from("/tmp/export.txt.sql")
        );
    }
}
