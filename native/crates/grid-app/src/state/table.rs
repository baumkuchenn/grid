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
    build_filtered_select_sql, build_sql_export_file_name, delete_rows_for_database,
    describe_table_for_database, insert_row_for_database, is_active_table_filter, is_editable_type,
    parse_edit_value, run_table_page_for_database, show_indexes_for_database,
    update_cell_for_database, CellUpdate, CellValue, ConnectionProfile, EditValue, FilterOperator,
    PageRequest, PoolManager, QueryResult, SecretStore, SortSpec, TableFilter, TablePage,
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
    pub editing: Option<InlineEditSnapshot>,
}

/// Snapshot of the active inline editor exposed to grid cells.
#[derive(Debug, Clone)]
pub struct InlineEditSnapshot {
    pub row: usize,
    pub col: usize,
    pub input: String,
    pub saving: bool,
    pub set_null: bool,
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

#[derive(Debug, Clone)]
pub struct AddRowField {
    pub column: String,
    pub type_name: String,
    pub value: String,
}

#[derive(Debug)]
pub struct AddRowState {
    pub fields: Vec<AddRowField>,
    pub saving: bool,
    pub error: Option<String>,
    pub request_id: u64,
}

#[derive(Debug)]
pub struct DeleteConfirmState {
    pub row_indices: Vec<usize>,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<CellValue>>,
    pub saving: bool,
    pub error: Option<String>,
    pub request_id: u64,
}

impl DeleteConfirmState {
    pub fn count(&self) -> usize {
        self.row_indices.len()
    }
}

#[derive(Debug)]
pub struct InlineEditState {
    pub row: usize,
    pub col: usize,
    pub column: String,
    pub type_name: String,
    pub original: CellValue,
    pub input: String,
    pub set_null: bool,
    pub saving: bool,
    pub error: Option<String>,
    pub request_id: u64,
    pending_update: Option<CellUpdate>,
    next_edit: Option<(usize, usize)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutationKind {
    Insert,
    Update,
    Delete,
}

/// Payload for the table-row mutations run off the UI thread.
#[derive(Debug, Clone)]
pub enum MutationPayload {
    Insert {
        database: String,
        table: String,
        values: Vec<(String, String)>,
    },
    Update(CellUpdate),
    Delete {
        database: String,
        table: String,
        columns: Vec<String>,
        rows: Vec<Vec<CellValue>>,
    },
}

impl MutationPayload {
    pub fn database(&self) -> &str {
        match self {
            MutationPayload::Insert { database, .. } | MutationPayload::Delete { database, .. } => {
                database
            }
            MutationPayload::Update(update) => &update.database,
        }
    }
}

#[derive(Debug)]
pub struct MutationPlan {
    pub request_id: u64,
    pub kind: MutationKind,
    pub payload: MutationPayload,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MutationApply {
    Stale,
    Failed,
    Succeeded { message: String, refetch: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellClick {
    Ignored,
    Selected,
    EditStarted,
}

#[derive(Debug)]
pub enum InlineEditCommit {
    Ignored,
    Closed,
    Invalid,
    Started(MutationPlan),
}

pub fn inline_edit_input_id(row: usize, col: usize) -> Id {
    Id::from(format!("table-inline-edit-{row}-{col}"))
}

pub fn add_row_field_id(index: usize) -> Id {
    Id::from(format!("table-add-row-field-{index}"))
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
    pub add_row: Option<AddRowState>,
    pub delete_confirm: Option<DeleteConfirmState>,
    pub inline_edit: Option<InlineEditState>,
    pending_tab_edit: Option<(usize, usize)>,
    inspector_seq: u64,
    export_seq: u64,
    mutation_seq: u64,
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
    OpenAddRow,
    AddRowFieldChanged {
        index: usize,
        value: String,
    },
    AddRowSubmit,
    CloseAddRow,
    OpenDeleteConfirm,
    DeleteConfirm,
    CloseDeleteConfirm,
    InlineEditInput(String),
    InlineEditToggleNull,
    InlineEditSubmit,
    CancelInlineEdit,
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
            add_row: None,
            delete_confirm: None,
            inline_edit: None,
            pending_tab_edit: None,
            inspector_seq: 0,
            export_seq: 0,
            mutation_seq: 0,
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
        if self.inline_edit.as_ref().is_some_and(|edit| !edit.saving) {
            self.inline_edit = None;
        }
        next_id(&mut self.mutation_seq);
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
                if let Some((row, col)) = self.pending_tab_edit.take() {
                    let exists = self
                        .result
                        .as_ref()
                        .and_then(|result| result.rows.get(row))
                        .and_then(|cells| cells.get(col))
                        .is_some();
                    if exists && !self.start_inline_edit(row, col) {
                        self.select_cell(row, col);
                    }
                }
            }
            Err(error) => {
                self.pending_tab_edit = None;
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
        if self.add_row.is_some() || self.delete_confirm.is_some() {
            return 0;
        }
        self.inline_edit = None;
        next_id(&mut self.mutation_seq);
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
        if !self.has_active_filters() || self.add_row.is_some() || self.delete_confirm.is_some() {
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
        if self.add_row.as_ref().is_some_and(|state| state.saving)
            || self
                .delete_confirm
                .as_ref()
                .is_some_and(|state| state.saving)
            || self.inline_edit.as_ref().is_some_and(|state| state.saving)
        {
            return false;
        }
        if self.inspector.is_some() {
            self.close_inspector();
            return true;
        }
        if self.export.is_some() {
            return self.close_export();
        }
        if self.add_row.is_some() {
            return self.close_add_row();
        }
        if self.delete_confirm.is_some() {
            return self.close_delete_confirm();
        }
        if self.inline_edit.is_some() {
            return self.cancel_inline_edit();
        }
        false
    }

    pub fn has_modal(&self) -> bool {
        self.inspector.is_some()
            || self.export.is_some()
            || self.add_row.is_some()
            || self.delete_confirm.is_some()
    }

    pub fn has_any_overlay(&self) -> bool {
        self.has_modal() || self.inline_edit.is_some()
    }

    pub fn mutation_busy(&self) -> bool {
        self.add_row.as_ref().is_some_and(|state| state.saving)
            || self
                .delete_confirm
                .as_ref()
                .is_some_and(|state| state.saving)
            || self.inline_edit.as_ref().is_some_and(|state| state.saving)
    }

    pub fn can_add_row(&self) -> bool {
        self.result
            .as_ref()
            .is_some_and(|result| !result.columns.is_empty())
            && !self.loading
            && !self.mutation_busy()
            && self.inspector.is_none()
            && self.export.is_none()
            && self.add_row.is_none()
            && self.delete_confirm.is_none()
    }

    pub fn can_delete_selected(&self) -> bool {
        !self.selected_rows.is_empty()
            && self.result.is_some()
            && !self.loading
            && !self.mutation_busy()
            && self.inspector.is_none()
            && self.export.is_none()
            && self.add_row.is_none()
            && self.delete_confirm.is_none()
    }

    pub fn can_edit_selected(&self) -> bool {
        let Some(cell) = self.selected_cell else {
            return false;
        };
        let Some(result) = self.result.as_ref() else {
            return false;
        };
        result
            .columns
            .get(cell.col)
            .is_some_and(|column| is_editable_type(&column.type_name))
            && result.rows.get(cell.row).is_some()
            && !self.loading
            && !self.mutation_busy()
            && !self.has_modal()
    }

    pub fn can_copy_shortcut(&self) -> bool {
        !self.has_any_overlay()
    }

    // -- Row mutations ------------------------------------------------------

    pub fn open_add_row(&mut self) -> bool {
        if !self.can_add_row() {
            return false;
        }
        let Some(result) = self.result.as_ref() else {
            return false;
        };
        let fields = result
            .columns
            .iter()
            .map(|column| AddRowField {
                column: column.name.clone(),
                type_name: column.type_name.clone(),
                value: String::new(),
            })
            .collect();
        next_id(&mut self.mutation_seq);
        self.inline_edit = None;
        self.add_row = Some(AddRowState {
            fields,
            saving: false,
            error: None,
            request_id: 0,
        });
        true
    }

    pub fn close_add_row(&mut self) -> bool {
        if self.add_row.as_ref().is_none_or(|state| state.saving) {
            return false;
        }
        self.add_row = None;
        next_id(&mut self.mutation_seq);
        true
    }

    pub fn update_add_row_field(&mut self, index: usize, value: String) -> bool {
        let Some(state) = self.add_row.as_mut() else {
            return false;
        };
        if state.saving {
            return false;
        }
        let Some(field) = state.fields.get_mut(index) else {
            return false;
        };
        field.value = value;
        true
    }

    pub fn submit_add_row(&mut self) -> Option<MutationPlan> {
        let state = self.add_row.as_mut()?;
        if state.saving || state.fields.is_empty() {
            return None;
        }
        let request_id = next_id(&mut self.mutation_seq);
        state.saving = true;
        state.error = None;
        state.request_id = request_id;
        let values = state
            .fields
            .iter()
            .map(|field| (field.column.clone(), field.value.clone()))
            .collect();
        Some(MutationPlan {
            request_id,
            kind: MutationKind::Insert,
            payload: MutationPayload::Insert {
                database: self.database.clone(),
                table: self.table.clone(),
                values,
            },
        })
    }

    pub fn open_delete_confirm(&mut self) -> bool {
        if !self.can_delete_selected() {
            return false;
        }
        let Some(result) = self.result.as_ref() else {
            return false;
        };
        let mut row_indices: Vec<usize> = self
            .selected_rows
            .iter()
            .copied()
            .filter(|row| *row < result.rows.len())
            .collect();
        row_indices.sort_unstable();
        if row_indices.is_empty() {
            return false;
        }
        let columns: Vec<String> = result
            .columns
            .iter()
            .map(|column| column.name.clone())
            .collect();
        let rows = row_indices
            .iter()
            .map(|row| result.rows[*row].clone())
            .collect();
        next_id(&mut self.mutation_seq);
        self.inline_edit = None;
        self.delete_confirm = Some(DeleteConfirmState {
            row_indices,
            columns,
            rows,
            saving: false,
            error: None,
            request_id: 0,
        });
        true
    }

    pub fn close_delete_confirm(&mut self) -> bool {
        if self
            .delete_confirm
            .as_ref()
            .is_none_or(|state| state.saving)
        {
            return false;
        }
        self.delete_confirm = None;
        next_id(&mut self.mutation_seq);
        true
    }

    pub fn submit_delete(&mut self) -> Option<MutationPlan> {
        let state = self.delete_confirm.as_mut()?;
        if state.saving || state.rows.is_empty() {
            return None;
        }
        let request_id = next_id(&mut self.mutation_seq);
        state.saving = true;
        state.error = None;
        state.request_id = request_id;
        Some(MutationPlan {
            request_id,
            kind: MutationKind::Delete,
            payload: MutationPayload::Delete {
                database: self.database.clone(),
                table: self.table.clone(),
                columns: state.columns.clone(),
                rows: state.rows.clone(),
            },
        })
    }

    fn start_inline_edit(&mut self, row: usize, col: usize) -> bool {
        if self.mutation_busy() || self.has_modal() || self.loading {
            return false;
        }
        let Some(result) = self.result.as_ref() else {
            return false;
        };
        let Some(column) = result.columns.get(col) else {
            return false;
        };
        let Some(original) = result.rows.get(row).and_then(|cells| cells.get(col)) else {
            return false;
        };
        if !is_editable_type(&column.type_name) {
            return false;
        }
        let input = if original.is_null() || matches!(original, CellValue::Bytes(_)) {
            String::new()
        } else {
            original.display()
        };
        let state = InlineEditState {
            row,
            col,
            column: column.name.clone(),
            type_name: column.type_name.clone(),
            original: original.clone(),
            input,
            set_null: original.is_null(),
            saving: false,
            error: None,
            request_id: 0,
            pending_update: None,
            next_edit: None,
        };
        next_id(&mut self.mutation_seq);
        self.selected_rows.clear();
        self.selected_cell = Some(CellPosition { row, col });
        self.inline_edit = Some(state);
        self.sync_columns();
        true
    }

    /// Clicking a cell selects it; clicking the already-selected editable cell
    /// opens the inline editor (mirrors the Flutter click-to-edit behavior).
    pub fn select_or_edit_cell(&mut self, row: usize, col: usize) -> CellClick {
        if self.mutation_busy() {
            return CellClick::Ignored;
        }
        if let Some(edit) = self.inline_edit.as_ref() {
            if edit.row == row && edit.col == col {
                return CellClick::Ignored;
            }
            self.inline_edit = None;
        }
        if self.selected_cell == Some(CellPosition { row, col })
            && self.can_edit_selected()
            && self.start_inline_edit(row, col)
        {
            return CellClick::EditStarted;
        }
        if self.select_cell(row, col) {
            CellClick::Selected
        } else {
            CellClick::Ignored
        }
    }

    pub fn edit_selected_cell(&mut self) -> bool {
        let Some(cell) = self.selected_cell else {
            return false;
        };
        if self.inline_edit.is_some() {
            return false;
        }
        self.start_inline_edit(cell.row, cell.col)
    }

    pub fn update_inline_edit_input(&mut self, value: String) -> bool {
        let Some(edit) = self.inline_edit.as_mut() else {
            return false;
        };
        if edit.saving {
            return false;
        }
        edit.input = value;
        edit.set_null = false;
        edit.error = None;
        self.sync_columns();
        true
    }

    pub fn toggle_inline_edit_null(&mut self) -> bool {
        let Some(edit) = self.inline_edit.as_mut() else {
            return false;
        };
        if edit.saving {
            return false;
        }
        edit.set_null = !edit.set_null;
        edit.error = None;
        self.sync_columns();
        true
    }

    pub fn cancel_inline_edit(&mut self) -> bool {
        if self.inline_edit.as_ref().is_none_or(|edit| edit.saving) {
            return false;
        }
        self.inline_edit = None;
        next_id(&mut self.mutation_seq);
        self.sync_columns();
        true
    }

    pub fn submit_inline_edit(&mut self) -> InlineEditCommit {
        self.begin_inline_commit(None)
    }

    /// Tab / Shift+Tab inside the inline editor: commit the current value and
    /// move editing to the next (or previous) editable cell, wrapping around
    /// the loaded page. After a real update the move happens once the refresh
    /// lands so the new page shape is respected.
    pub fn tab_inline_edit(&mut self, backwards: bool) -> InlineEditCommit {
        let Some(edit) = self.inline_edit.as_ref() else {
            return InlineEditCommit::Ignored;
        };
        if edit.saving {
            return InlineEditCommit::Ignored;
        }
        let next = self.next_editable_cell(edit.row, edit.col, backwards);
        self.begin_inline_commit(next)
    }

    fn next_editable_cell(
        &self,
        row: usize,
        col: usize,
        backwards: bool,
    ) -> Option<(usize, usize)> {
        let result = self.result.as_ref()?;
        let rows = result.rows.len();
        let cols = result.columns.len();
        if rows == 0 || cols == 0 || row >= rows || col >= cols {
            return None;
        }
        let total = rows * cols;
        let start = row * cols + col;
        for step in 1..total {
            let index = if backwards {
                (start + total - step) % total
            } else {
                (start + step) % total
            };
            let r = index / cols;
            let c = index % cols;
            if result
                .columns
                .get(c)
                .is_some_and(|column| is_editable_type(&column.type_name))
                && result.rows.get(r).and_then(|cells| cells.get(c)).is_some()
            {
                return Some((r, c));
            }
        }
        None
    }

    fn begin_inline_commit(&mut self, next: Option<(usize, usize)>) -> InlineEditCommit {
        if self.inline_edit.as_ref().is_none_or(|edit| edit.saving) {
            return InlineEditCommit::Ignored;
        }
        let Some(result) = self.result.as_ref() else {
            return InlineEditCommit::Ignored;
        };
        let columns: Vec<String> = result
            .columns
            .iter()
            .map(|column| column.name.clone())
            .collect();

        let Some(edit) = self.inline_edit.as_ref() else {
            return InlineEditCommit::Ignored;
        };
        let parsed = if edit.set_null {
            Ok(EditValue::Null)
        } else {
            parse_edit_value(&edit.type_name, &edit.input)
        };
        let new_value = match parsed {
            Ok(value) => value,
            Err(error) => {
                if let Some(edit) = self.inline_edit.as_mut() {
                    edit.error = Some(error);
                    edit.next_edit = None;
                }
                return InlineEditCommit::Invalid;
            }
        };
        if new_value.to_cell_value() == edit.original {
            self.inline_edit = None;
            if let Some((row, col)) = next {
                if !self.start_inline_edit(row, col) {
                    self.select_cell(row, col);
                }
            } else {
                self.sync_columns();
            }
            return InlineEditCommit::Closed;
        }
        let Some(original_row) = result.rows.get(edit.row).cloned() else {
            return InlineEditCommit::Invalid;
        };
        if columns.len() != original_row.len() {
            if let Some(edit) = self.inline_edit.as_mut() {
                edit.error = Some("Row shape changed; refresh and try again.".to_string());
                edit.next_edit = None;
            }
            return InlineEditCommit::Invalid;
        }
        let update = CellUpdate {
            database: self.database.clone(),
            table: self.table.clone(),
            column: edit.column.clone(),
            new_value,
            columns,
            original_row,
        };
        let request_id = next_id(&mut self.mutation_seq);
        if let Some(edit) = self.inline_edit.as_mut() {
            edit.saving = true;
            edit.error = None;
            edit.request_id = request_id;
            edit.pending_update = Some(update.clone());
            edit.next_edit = next;
        }
        self.sync_columns();
        InlineEditCommit::Started(MutationPlan {
            request_id,
            kind: MutationKind::Update,
            payload: MutationPayload::Update(update),
        })
    }

    pub fn apply_mutation_result(
        &mut self,
        request_id: u64,
        kind: MutationKind,
        result: Result<u64, String>,
    ) -> MutationApply {
        match kind {
            MutationKind::Insert => self.apply_add_row_result(request_id, result),
            MutationKind::Update => self.apply_inline_edit_result(request_id, result),
            MutationKind::Delete => self.apply_delete_result(request_id, result),
        }
    }

    fn apply_add_row_result(
        &mut self,
        request_id: u64,
        result: Result<u64, String>,
    ) -> MutationApply {
        let Some(state) = self.add_row.as_mut() else {
            return MutationApply::Stale;
        };
        if request_id == 0 || state.request_id != request_id {
            return MutationApply::Stale;
        }
        match result {
            Ok(_) => {
                self.add_row = None;
                self.sync_columns();
                MutationApply::Succeeded {
                    message: "Inserted row.".to_string(),
                    refetch: true,
                }
            }
            Err(error) => {
                state.saving = false;
                state.error = Some(error);
                MutationApply::Failed
            }
        }
    }

    fn apply_delete_result(
        &mut self,
        request_id: u64,
        result: Result<u64, String>,
    ) -> MutationApply {
        let Some(state) = self.delete_confirm.as_mut() else {
            return MutationApply::Stale;
        };
        if request_id == 0 || state.request_id != request_id {
            return MutationApply::Stale;
        }
        match result {
            Ok(affected) => {
                self.delete_confirm = None;
                self.selected_rows.clear();
                self.selected_cell = None;
                self.sync_columns();
                let message = if affected == 0 {
                    "No rows deleted; the page will refresh.".to_string()
                } else {
                    format!(
                        "Deleted {affected} row{}.",
                        if affected == 1 { "" } else { "s" }
                    )
                };
                MutationApply::Succeeded {
                    message,
                    refetch: true,
                }
            }
            Err(error) => {
                state.saving = false;
                state.error = Some(error);
                MutationApply::Failed
            }
        }
    }

    fn apply_inline_edit_result(
        &mut self,
        request_id: u64,
        result: Result<u64, String>,
    ) -> MutationApply {
        let Some(edit) = self.inline_edit.as_mut() else {
            return MutationApply::Stale;
        };
        if request_id == 0 || edit.request_id != request_id {
            return MutationApply::Stale;
        }
        match result {
            Ok(_) => {
                let commit = edit.pending_update.clone();
                let next = edit.next_edit;
                let (row, col) = (edit.row, edit.col);
                self.inline_edit = None;
                self.pending_tab_edit = next;
                if let (Some(update), Some(result)) = (commit, self.result.as_mut()) {
                    if let Some(cell) = result
                        .rows
                        .get_mut(row)
                        .and_then(|cells| cells.get_mut(col))
                    {
                        *cell = update.new_value.to_cell_value();
                    }
                }
                self.sync_columns();
                MutationApply::Succeeded {
                    message: "Updated 1 cell.".to_string(),
                    refetch: true,
                }
            }
            Err(error) => {
                edit.saving = false;
                edit.error = Some(error);
                MutationApply::Failed
            }
        }
    }

    fn fail_pending_mutations_on_connection_loss(&mut self) {
        let mut touched = false;
        if let Some(state) = self.add_row.as_mut() {
            if state.saving {
                state.saving = false;
                state.request_id = 0;
                state.error = Some(
                    "Connection lost while inserting the row. Reconnect and try again.".to_string(),
                );
                touched = true;
            }
        }
        if let Some(state) = self.delete_confirm.as_mut() {
            if state.saving {
                state.saving = false;
                state.request_id = 0;
                state.error = Some(
                    "Connection lost while deleting rows. Reconnect and try again.".to_string(),
                );
                touched = true;
            }
        }
        if let Some(edit) = self.inline_edit.as_mut() {
            if edit.saving {
                edit.saving = false;
                edit.request_id = 0;
                edit.error = Some(
                    "Connection lost while updating the cell. Reconnect and try again.".to_string(),
                );
                touched = true;
            }
        }
        if touched {
            self.sync_columns();
        }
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
        self.pending_tab_edit = None;
        next_id(&mut self.request_id);
        next_id(&mut self.debounce_seq);
        self.loading = false;
        self.loading_count = false;
        if was_loading {
            self.error = Some(
                "Connection lost while loading this page. Reconnect to try again.".to_string(),
            );
        }
        self.fail_pending_mutations_on_connection_loss();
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
        let editing = self.inline_edit.as_ref().map(|edit| InlineEditSnapshot {
            row: edit.row,
            col: edit.col,
            input: if edit.set_null {
                String::new()
            } else {
                edit.input.clone()
            },
            saving: edit.saving,
            set_null: edit.set_null,
        });
        let snapshot = Arc::new(SelectionSnapshot {
            all_selected: row_count > 0 && rows.iter().all(|selected| *selected),
            some_selected: rows.iter().any(|selected| *selected),
            rows,
            cell: self.selected_cell,
            editing,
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

pub async fn run_mutation(
    pool: Arc<PoolManager>,
    secrets: Arc<dyn SecretStore>,
    profile: ConnectionProfile,
    payload: MutationPayload,
) -> Result<u64, String> {
    let database = payload.database().to_string();
    let password = database_password(&pool, secrets, &profile, &database).await?;
    let result = match &payload {
        MutationPayload::Insert {
            database,
            table,
            values,
        } => {
            insert_row_for_database(
                &pool,
                &profile,
                password.as_deref(),
                database,
                table,
                values,
            )
            .await
        }
        MutationPayload::Update(update) => {
            update_cell_for_database(&pool, &profile, password.as_deref(), update).await
        }
        MutationPayload::Delete {
            database,
            table,
            columns,
            rows,
        } => {
            delete_rows_for_database(
                &pool,
                &profile,
                password.as_deref(),
                database,
                table,
                columns,
                rows,
            )
            .await
        }
    };
    result.map_err(|error| error.to_string())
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

    fn select_and_edit_for_test(state: &mut TableTabState, row: usize, col: usize) -> bool {
        state.select_cell(row, col);
        state.edit_selected_cell()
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
    fn add_row_dialog_omits_empty_fields_via_builder_and_guards_stale_results() {
        let mut state = loaded();
        assert!(state.open_add_row());
        assert!(!state.open_add_row());
        assert!(!state.can_add_row());
        let fields = &state.add_row.as_ref().unwrap().fields;
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0].column, "id");
        assert_eq!(fields[1].type_name, "VARCHAR");

        assert!(state.update_add_row_field(1, "O'Hara".into()));
        assert!(!state.update_add_row_field(9, "ignored".into()));
        let plan = state.submit_add_row().unwrap();
        assert_eq!(plan.kind, MutationKind::Insert);
        match &plan.payload {
            MutationPayload::Insert {
                database,
                table,
                values,
            } => {
                assert_eq!(database, "shop");
                assert_eq!(table, "orders");
                assert_eq!(
                    values,
                    &vec![
                        ("id".to_string(), String::new()),
                        ("name".to_string(), "O'Hara".to_string())
                    ]
                );
            }
            _ => panic!("expected insert payload"),
        }
        assert!(
            state.submit_add_row().is_none(),
            "saving blocks double submit"
        );
        assert!(!state.dismiss_modal(), "Esc blocked while saving");

        assert_eq!(
            state.apply_mutation_result(plan.request_id + 100, MutationKind::Insert, Ok(1)),
            MutationApply::Stale
        );
        assert!(state.add_row.is_some());

        assert_eq!(
            state.apply_mutation_result(
                plan.request_id,
                MutationKind::Insert,
                Err("dup key".into())
            ),
            MutationApply::Failed
        );
        assert!(!state.add_row.as_ref().unwrap().saving);
        assert_eq!(
            state.add_row.as_ref().unwrap().error.as_deref(),
            Some("dup key")
        );
        assert!(
            state.update_add_row_field(0, "1".into()),
            "editable after failure"
        );

        let plan = state.submit_add_row().unwrap();
        assert_eq!(
            state.apply_mutation_result(plan.request_id, MutationKind::Insert, Ok(1)),
            MutationApply::Succeeded {
                message: "Inserted row.".to_string(),
                refetch: true
            }
        );
        assert!(state.add_row.is_none());
        assert!(state.can_add_row());
    }

    #[test]
    fn delete_confirm_snapshots_selected_rows_and_clears_selection_on_success() {
        let mut state = loaded();
        assert!(!state.open_delete_confirm());
        assert!(state.toggle_row(0));
        assert!(state.toggle_row(2));
        assert!(state.open_delete_confirm());
        let confirm = state.delete_confirm.as_ref().unwrap();
        assert_eq!(confirm.count(), 2);
        assert_eq!(confirm.row_indices, vec![0, 2]);
        assert_eq!(confirm.columns, vec!["id", "name"]);
        assert_eq!(confirm.rows[1], vec![CellValue::Int(3), CellValue::Null]);

        let plan = state.submit_delete().unwrap();
        assert_eq!(plan.kind, MutationKind::Delete);
        match &plan.payload {
            MutationPayload::Delete {
                database,
                table,
                columns,
                rows,
            } => {
                assert_eq!(database, "shop");
                assert_eq!(table, "orders");
                assert_eq!(columns, &vec!["id".to_string(), "name".to_string()]);
                assert_eq!(rows.len(), 2);
            }
            _ => panic!("expected delete payload"),
        }
        assert!(state.submit_delete().is_none());
        assert!(!state.close_delete_confirm());
        assert!(!state.dismiss_modal());

        assert_eq!(
            state.apply_mutation_result(plan.request_id, MutationKind::Delete, Err("fk".into())),
            MutationApply::Failed
        );
        assert!(!state.delete_confirm.as_ref().unwrap().saving);
        assert_eq!(
            state.delete_confirm.as_ref().unwrap().error.as_deref(),
            Some("fk")
        );
        assert_eq!(state.selected_rows.len(), 2);

        let plan = state.submit_delete().unwrap();
        assert_eq!(
            state.apply_mutation_result(plan.request_id, MutationKind::Delete, Ok(2)),
            MutationApply::Succeeded {
                message: "Deleted 2 rows.".to_string(),
                refetch: true
            }
        );
        assert!(state.delete_confirm.is_none());
        assert!(state.selected_rows.is_empty());
        assert!(state.selected_cell.is_none());
    }

    #[test]
    fn inline_edit_validates_type_and_updates_full_original_row() {
        let mut state = loaded();
        assert!(state.select_or_edit_cell(0, 1) == CellClick::Selected);
        assert!(state.select_or_edit_cell(0, 1) == CellClick::EditStarted);
        assert!(state.inline_edit.is_some());
        assert!(state.columns[2].selection.editing.is_some());
        assert_eq!(state.inline_edit.as_ref().unwrap().input, "Aki");

        // Unchanged value closes the editor without issuing a mutation.
        assert!(matches!(
            state.submit_inline_edit(),
            InlineEditCommit::Closed
        ));
        assert!(state.inline_edit.is_none());

        // Numeric column rejects non-integer input and stays open.
        assert!(state.select_cell(0, 0));
        assert!(state.edit_selected_cell());
        assert!(state.update_inline_edit_input("abc".into()));
        assert!(matches!(
            state.submit_inline_edit(),
            InlineEditCommit::Invalid
        ));
        assert_eq!(
            state.inline_edit.as_ref().unwrap().error.as_deref(),
            Some("Invalid integer for INT: abc")
        );

        // Valid edit builds an update matched on the original full row.
        assert!(state.update_inline_edit_input("42".into()));
        let plan = match state.submit_inline_edit() {
            InlineEditCommit::Started(plan) => plan,
            other => panic!("expected started, got {other:?}"),
        };
        assert_eq!(plan.kind, MutationKind::Update);
        match &plan.payload {
            MutationPayload::Update(update) => {
                assert_eq!(update.database, "shop");
                assert_eq!(update.table, "orders");
                assert_eq!(update.column, "id");
                assert_eq!(update.new_value, EditValue::Int(42));
                assert_eq!(update.columns, vec!["id".to_string(), "name".to_string()]);
                assert_eq!(
                    update.original_row,
                    vec![CellValue::Int(1), CellValue::Text("Aki".into())]
                );
            }
            _ => panic!("expected update payload"),
        }
        assert!(!state.dismiss_modal(), "Esc blocked while saving");

        assert_eq!(
            state.apply_mutation_result(plan.request_id, MutationKind::Update, Ok(1)),
            MutationApply::Succeeded {
                message: "Updated 1 cell.".to_string(),
                refetch: true
            }
        );
        assert!(state.inline_edit.is_none());
        assert_eq!(
            state.result.as_ref().unwrap().rows[0][0],
            CellValue::Int(42),
            "successful edit is applied locally before refetch"
        );
    }

    #[test]
    fn inline_edit_null_toggle_failure_and_connection_loss_keep_state() {
        let mut state = loaded();
        // Editing a NULL cell starts with SET NULL active and empty input.
        assert!(state.select_cell(2, 1));
        assert!(state.edit_selected_cell());
        assert!(state.inline_edit.as_ref().unwrap().set_null);
        assert!(state.inline_edit.as_ref().unwrap().input.is_empty());
        assert!(state.toggle_inline_edit_null());
        assert!(!state.inline_edit.as_ref().unwrap().set_null);
        assert!(state.update_inline_edit_input("Budi".into()));

        let plan = match state.submit_inline_edit() {
            InlineEditCommit::Started(plan) => plan,
            other => panic!("expected started, got {other:?}"),
        };
        assert_eq!(
            state.apply_mutation_result(
                plan.request_id,
                MutationKind::Update,
                Err("denied".into())
            ),
            MutationApply::Failed
        );
        assert!(!state.inline_edit.as_ref().unwrap().saving);
        assert_eq!(
            state.inline_edit.as_ref().unwrap().error.as_deref(),
            Some("denied")
        );

        let plan = match state.submit_inline_edit() {
            InlineEditCommit::Started(plan) => plan,
            other => panic!("expected started, got {other:?}"),
        };
        state.on_connection_lost();
        assert!(!state.inline_edit.as_ref().unwrap().saving);
        assert!(state.inline_edit.as_ref().unwrap().error.is_some());
        assert_eq!(
            state.apply_mutation_result(plan.request_id, MutationKind::Update, Ok(1)),
            MutationApply::Stale,
            "late result after reconnect invalidation is ignored"
        );
        assert!(state.cancel_inline_edit());
        assert!(state.inline_edit.is_none());
    }

    #[test]
    fn inline_edit_rejects_blob_cells_and_escape_dismisses_in_order() {
        let mut state = loaded();
        let mut result = result();
        result.columns.push(ColumnMeta {
            name: "payload".into(),
            type_name: "BLOB".into(),
        });
        for row in &mut result.rows {
            row.push(CellValue::Bytes(vec![1, 2]));
        }
        let request = state.begin_page_load();
        state.apply_page_result(
            request,
            Ok(TablePage {
                result,
                total_rows: 3,
            }),
        );
        assert!(state.select_cell(0, 2));
        assert!(!state.edit_selected_cell());

        assert!(state.open_add_row());
        assert!(state.dismiss_modal());
        assert!(state.add_row.is_none());

        assert!(state.toggle_row(0));
        assert!(state.open_delete_confirm());
        assert!(state.dismiss_modal());
        assert!(state.delete_confirm.is_none());

        assert!(state.select_cell(0, 1));
        assert!(state.edit_selected_cell());
        assert!(state.dismiss_modal());
        assert!(state.inline_edit.is_none());
    }

    #[test]
    fn connection_loss_marks_inflight_row_mutations_failed() {
        let mut state = loaded();
        assert!(state.open_add_row());
        let plan = state.submit_add_row().unwrap();
        state.on_connection_lost();
        assert!(!state.add_row.as_ref().unwrap().saving);
        assert!(state.add_row.as_ref().unwrap().error.is_some());
        assert_eq!(
            state.apply_mutation_result(plan.request_id, MutationKind::Insert, Ok(1)),
            MutationApply::Stale
        );

        state.close_add_row();
        assert!(state.toggle_row(0));
        assert!(state.open_delete_confirm());
        let plan = state.submit_delete().unwrap();
        state.on_connection_lost();
        assert!(!state.delete_confirm.as_ref().unwrap().saving);
        assert!(state.delete_confirm.as_ref().unwrap().error.is_some());
        assert_eq!(
            state.apply_mutation_result(plan.request_id, MutationKind::Delete, Ok(1)),
            MutationApply::Stale
        );
    }

    #[test]
    fn tab_moves_inline_edit_to_next_and_previous_editable_cell() {
        let mut state = loaded();
        state.select_or_edit_cell(0, 0);
        assert!(matches!(
            state.select_or_edit_cell(0, 0),
            CellClick::EditStarted
        ));
        // Unchanged value: Tab closes the editor and starts the next cell.
        assert!(matches!(
            state.tab_inline_edit(false),
            InlineEditCommit::Closed
        ));
        let edit = state.inline_edit.as_ref().unwrap();
        assert_eq!((edit.row, edit.col), (0, 1));
        assert_eq!(edit.column, "name");
        assert_eq!(edit.input, "Aki");

        // Invalid input blocks Tab and keeps the editor where it is.
        assert!(state.update_inline_edit_input("O'Hara".into()));
        // Changed value: Tab commits and queues the next cell after refresh.
        let plan = match state.tab_inline_edit(false) {
            InlineEditCommit::Started(plan) => plan,
            other => panic!("expected started, got {other:?}"),
        };
        assert_eq!(
            state.apply_mutation_result(plan.request_id, MutationKind::Update, Ok(1)),
            MutationApply::Succeeded {
                message: "Updated 1 cell.".to_string(),
                refetch: true
            }
        );
        assert!(state.inline_edit.is_none());
        let request = state.begin_page_load();
        let mut refreshed = result();
        refreshed.rows[0][1] = CellValue::Text("O'Hara".into());
        assert!(state.apply_page_result(
            request,
            Ok(TablePage {
                result: refreshed,
                total_rows: 3,
            })
        ));
        let edit = state
            .inline_edit
            .as_ref()
            .expect("next cell opens after refresh");
        assert_eq!((edit.row, edit.col), (1, 0));
        assert_eq!(edit.column, "id");

        // Shift+Tab wraps backwards and skips read-only BLOB columns.
        let mut with_blob = result();
        with_blob.columns.push(ColumnMeta {
            name: "payload".into(),
            type_name: "BLOB".into(),
        });
        for row in &mut with_blob.rows {
            row.push(CellValue::Bytes(vec![1, 2]));
        }
        let request = state.begin_page_load();
        assert!(state.apply_page_result(
            request,
            Ok(TablePage {
                result: with_blob,
                total_rows: 3,
            })
        ));
        assert!(select_and_edit_for_test(&mut state, 0, 1));
        assert!(matches!(
            state.tab_inline_edit(true),
            InlineEditCommit::Closed
        ));
        let edit = state.inline_edit.as_ref().unwrap();
        assert_eq!((edit.row, edit.col), (0, 0));
        assert!(matches!(
            state.tab_inline_edit(true),
            InlineEditCommit::Closed
        ));
        let edit = state.inline_edit.as_ref().unwrap();
        assert_eq!((edit.row, edit.col), (2, 1), "wraps past BLOB column");

        // No next cell (single editable cell): Tab commits normally.
        let mut single = result();
        single.columns.truncate(1);
        single.rows.truncate(1);
        for row in &mut single.rows {
            row.truncate(1);
        }
        let request = state.begin_page_load();
        assert!(state.apply_page_result(
            request,
            Ok(TablePage {
                result: single,
                total_rows: 1,
            })
        ));
        assert!(select_and_edit_for_test(&mut state, 0, 0));
        assert!(matches!(
            state.tab_inline_edit(false),
            InlineEditCommit::Closed
        ));
        assert!(state.inline_edit.is_none());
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
