//! Query-editor tab state: SQL editor contents, run/cancel lifecycle, result
//! grid columns, and the async runner.
//!
//! Every run carries a request id (plus the workspace session/epoch guards in
//! `app.rs`) so late results after cancel, reconnect, or tab close are
//! dropped. Results are collected in full by `grid-core` — never a silent
//! LIMIT — matching the Flutter query editor.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use grid_core::{
    run_query_for_database_cancellable, ConnectionProfile, PoolManager, QueryResult, SecretStore,
};
use iced::widget::{scrollable, Id};
use iced_code_editor::{CodeEditor, Message as EditorMessage};
use tokio::sync::watch;

use crate::state::table::{CellPosition, MIN_COLUMN_WIDTH};
use crate::theme;

const GRID_MIN_COLUMN_WIDTH: f32 = 96.0;
const GRID_MAX_COLUMN_WIDTH: f32 = 280.0;

/// One read-only result column. Widths survive re-runs that return the same
/// column names, mirroring the table browser grid.
#[derive(Debug, Clone)]
pub struct ReadOnlyGridColumn {
    pub name: String,
    pub type_name: String,
    pub width: f32,
    pub resize_offset: Option<f32>,
    pub selected_cell: Option<CellPosition>,
}

impl ReadOnlyGridColumn {
    fn new(name: String, type_name: String, width: f32) -> Self {
        Self {
            name,
            type_name,
            width,
            resize_offset: None,
            selected_cell: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum QueryMessage {
    Run,
    Cancel,
    Editor(EditorMessage),
    SelectCell { row: usize, col: usize },
    CopyAll,
    CopySelection,
    ToggleHistory,
    LoadHistory(usize),
    ClearHistory,
    DismissError,
    Synced(scrollable::AbsoluteOffset),
    ResizeColumn(usize, f32),
    ResizeFinished,
}

#[derive(Debug, Clone, PartialEq)]
pub enum QueryApply {
    Stale,
    Failed,
    Succeeded {
        message: String,
        history_sql: Option<String>,
        refresh_schema: bool,
    },
}

/// A validated run handed to the async runner. The watch receiver lets the
/// tab cancel the in-flight collection without blocking the UI thread.
#[derive(Debug)]
pub struct QueryRunPlan {
    pub request_id: u64,
    pub database: String,
    pub sql: String,
    pub cancel_rx: watch::Receiver<bool>,
}

pub struct QueryTabState {
    pub database: String,
    pub editor: CodeEditor,
    pub editor_focused: bool,
    pub running: bool,
    pub error: Option<String>,
    pub status_message: Option<String>,
    pub result: Option<QueryResult>,
    pub request_id: u64,
    pub selected_cell: Option<CellPosition>,
    pub columns: Vec<ReadOnlyGridColumn>,
    pub header_id: Id,
    pub body_id: Id,
    pub resizing: Option<(usize, f32)>,
    pub show_history: bool,
    cancel: Option<watch::Sender<bool>>,
    pending_sql: String,
}

impl fmt::Debug for QueryTabState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("QueryTabState")
            .field("database", &self.database)
            .field("editor_focused", &self.editor_focused)
            .field("running", &self.running)
            .field("error", &self.error)
            .field("status_message", &self.status_message)
            .field("result", &self.result)
            .field("request_id", &self.request_id)
            .field("selected_cell", &self.selected_cell)
            .field("columns", &self.columns)
            .field("show_history", &self.show_history)
            .field("cancelling", &self.cancel.is_some())
            .field("pending_sql", &self.pending_sql)
            .finish_non_exhaustive()
    }
}

fn next_id(value: &mut u64) -> u64 {
    *value = value.wrapping_add(1);
    if *value == 0 {
        *value = 1;
    }
    *value
}

/// Human-readable elapsed time for status lines: sub-second values in
/// milliseconds, longer runs in seconds.
pub fn format_elapsed(elapsed: Duration) -> String {
    let millis = elapsed.as_secs_f64() * 1000.0;
    if elapsed >= Duration::from_secs(1) {
        format!("{:.2} s", elapsed.as_secs_f64())
    } else if millis >= 1.0 {
        format!("{millis:.1} ms")
    } else {
        format!("{millis:.2} ms")
    }
}

fn plural(count: usize) -> &'static str {
    if count == 1 {
        ""
    } else {
        "s"
    }
}

fn result_status(result: &QueryResult) -> String {
    let elapsed = format_elapsed(result.elapsed);
    if result.columns.is_empty() {
        format!(
            "Query OK · {} row{} affected · {elapsed}",
            result.affected_rows,
            plural(result.affected_rows as usize)
        )
    } else {
        format!(
            "{} row{} returned · {elapsed}",
            result.rows.len(),
            plural(result.rows.len())
        )
    }
}

/// First SQL keyword after leading whitespace and comments, uppercased.
/// Used only to decide whether a successful run should refresh the schema
/// sidebar; execution itself never depends on this heuristic.
fn first_keyword(sql: &str) -> String {
    let mut rest = sql.trim_start();
    loop {
        if let Some(after) = rest.strip_prefix('#') {
            rest = after
                .split_once('\n')
                .map_or("", |(_, tail)| tail)
                .trim_start();
        } else if let Some(after) = rest.strip_prefix("--") {
            // MySQL only treats `--` as a comment when followed by whitespace
            // or end of input; otherwise it is two minus operators.
            if after.is_empty() || after.starts_with(|c: char| c.is_whitespace()) {
                rest = after
                    .split_once('\n')
                    .map_or("", |(_, tail)| tail)
                    .trim_start();
            } else {
                break;
            }
        } else if let Some(after) = rest.strip_prefix("/*!") {
            // Conditional comments execute their contents in MySQL; skip the
            // optional version digits (`/*!50000 CREATE ... */`).
            rest = after
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .trim_start();
        } else if let Some(after) = rest.strip_prefix("/*") {
            rest = after
                .split_once("*/")
                .map_or("", |(_, tail)| tail)
                .trim_start();
        } else {
            break;
        }
    }

    rest.chars()
        .take_while(|c| c.is_ascii_alphabetic() || *c == '_')
        .collect::<String>()
        .to_ascii_uppercase()
}

/// True when a successful statement can change the schema tree (databases or
/// tables), so the sidebar should reload after the run.
pub fn is_schema_changing_sql(sql: &str) -> bool {
    matches!(
        first_keyword(sql).as_str(),
        "CREATE" | "DROP" | "ALTER" | "TRUNCATE" | "RENAME"
    )
}

impl QueryTabState {
    pub fn new(database: impl Into<String>) -> Self {
        let mut editor = CodeEditor::new("", "sql");
        editor.set_theme(theme::editor_style(&theme::muji()));
        editor.set_font(theme::MONO);
        editor.set_font_size(13.0, true);
        editor.set_show_whitespace(false);
        editor.set_show_indent_guides(false);
        editor.set_show_color_previews(false);
        editor.set_sticky_scroll_enabled(false);
        editor.set_minimap_enabled(false);
        editor.set_wrap_enabled(false);
        editor.request_focus();
        // Fresh query tabs accept typing immediately, before any click in
        // the canvas (outside clicks later release this via CanvasFocusLost).
        let _ = editor.update(&EditorMessage::CanvasFocusGained);

        Self {
            database: database.into(),
            editor,
            editor_focused: true,
            running: false,
            error: None,
            status_message: None,
            result: None,
            request_id: 0,
            selected_cell: None,
            columns: Vec::new(),
            header_id: Id::unique(),
            body_id: Id::unique(),
            resizing: None,
            show_history: false,
            cancel: None,
            pending_sql: String::new(),
        }
    }

    /// Start a run of `sql` (trimmed). Returns `None` while another run is in
    /// flight or the text is empty. The previous result stays visible under
    /// the running indicator; a later error is shown as a panel above it.
    pub fn begin_run(&mut self, sql: String) -> Option<QueryRunPlan> {
        if self.running {
            return None;
        }
        let sql = sql.trim().to_string();
        if sql.is_empty() {
            return None;
        }
        let request_id = next_id(&mut self.request_id);
        let (sender, receiver) = watch::channel(false);
        self.cancel = Some(sender);
        self.running = true;
        self.error = None;
        self.status_message = None;
        self.pending_sql = sql.clone();
        Some(QueryRunPlan {
            request_id,
            database: self.database.clone(),
            sql,
            cancel_rx: receiver,
        })
    }

    fn signal_cancel(&self) {
        if let Some(sender) = &self.cancel {
            sender.send_replace(true);
        }
    }

    /// Cancel the in-flight run: signal the runner, invalidate its request
    /// id so the late result is dropped, and return to idle immediately.
    pub fn cancel_run(&mut self) -> bool {
        if !self.running {
            return false;
        }
        self.signal_cancel();
        next_id(&mut self.request_id);
        self.running = false;
        self.cancel = None;
        self.pending_sql.clear();
        self.status_message = Some("Query cancelled.".to_string());
        true
    }

    pub fn apply_result(
        &mut self,
        request_id: u64,
        result: Result<QueryResult, String>,
    ) -> QueryApply {
        if request_id == 0 || self.request_id != request_id {
            return QueryApply::Stale;
        }
        self.running = false;
        self.cancel = None;
        let pending_sql = std::mem::take(&mut self.pending_sql);
        match result {
            Ok(result) => {
                let message = result_status(&result);
                self.error = None;
                self.status_message = Some(message.clone());
                self.result = Some(result);
                self.selected_cell = None;
                self.ensure_columns();
                self.sync_columns();
                QueryApply::Succeeded {
                    message,
                    history_sql: (!pending_sql.is_empty()).then_some(pending_sql.clone()),
                    refresh_schema: is_schema_changing_sql(&pending_sql),
                }
            }
            Err(error) => {
                self.error = Some(error);
                self.status_message = None;
                QueryApply::Failed
            }
        }
    }

    pub fn dismiss_error(&mut self) -> bool {
        if self.error.is_none() {
            return false;
        }
        self.error = None;
        true
    }

    pub fn toggle_history(&mut self) {
        self.show_history = !self.show_history;
    }

    pub fn close_history(&mut self) {
        self.show_history = false;
    }

    pub fn dismiss_history(&mut self) -> bool {
        if !self.show_history {
            return false;
        }
        self.show_history = false;
        true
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
        self.selected_cell = Some(CellPosition { row, col });
        self.sync_columns();
        true
    }

    pub fn copy_all_payload(&self) -> Option<(String, String)> {
        let result = self.result.as_ref()?;
        if result.columns.is_empty() {
            return None;
        }
        let rows = result.rows.len();
        Some((
            result.to_tsv(),
            format!("Copied {rows} row{} as TSV.", plural(rows)),
        ))
    }

    pub fn copy_selection_payload(&self) -> Option<(String, String)> {
        let cell = self.selected_cell?;
        let value = self
            .result
            .as_ref()?
            .rows
            .get(cell.row)?
            .get(cell.col)?
            .display();
        Some((value, "Copied cell value.".to_string()))
    }

    pub fn copy_shortcut_payload(&self) -> Option<(String, String)> {
        self.copy_selection_payload()
            .or_else(|| self.copy_all_payload())
    }

    pub fn resize_column(&mut self, column: usize, delta: f32) {
        if column >= self.columns.len() {
            return;
        }
        self.resizing = Some((column, delta));
        if let Some(grid_column) = self.columns.get_mut(column) {
            grid_column.resize_offset = Some(delta);
        }
    }

    pub fn finish_resize(&mut self) {
        if let Some((index, delta)) = self.resizing.take() {
            if let Some(column) = self.columns.get_mut(index) {
                column.width = (column.width + delta).max(MIN_COLUMN_WIDTH);
                column.resize_offset = None;
            }
        }
    }

    /// Mark any in-flight run stale and surface a reconnect hint. Keeps the
    /// last loaded result visible behind the offline state when possible.
    pub fn on_connection_lost(&mut self) {
        self.signal_cancel();
        let was_running = self.running;
        next_id(&mut self.request_id);
        self.running = false;
        self.cancel = None;
        self.pending_sql.clear();
        if was_running {
            self.error = Some(
                "Connection lost while running the query. Reconnect to try again.".to_string(),
            );
            self.status_message = None;
        }
    }

    fn ensure_columns(&mut self) {
        let Some(result) = self.result.as_ref() else {
            self.columns.clear();
            return;
        };
        let same_columns = self.columns.len() == result.columns.len()
            && self
                .columns
                .iter()
                .zip(result.columns.iter())
                .all(|(existing, next)| existing.name == next.name);

        if same_columns {
            return;
        }

        let sample_count = result.rows.len().min(30);
        let mut columns = Vec::with_capacity(result.columns.len());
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
            columns.push(ReadOnlyGridColumn::new(
                meta.name.clone(),
                meta.type_name.clone(),
                width,
            ));
        }
        self.columns = columns;
    }

    fn sync_columns(&mut self) {
        for column in &mut self.columns {
            column.selected_cell = self.selected_cell;
        }
    }
}

// ---------------------------------------------------------------------------
// Async runner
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

/// Run one query-editor plan, reading any saved password off the UI thread
/// only when the required pool is not cached yet. Cancellation is checked
/// inside `grid-core` while rows stream in.
pub async fn run_query_text(
    pool: Arc<PoolManager>,
    secrets: Arc<dyn SecretStore>,
    profile: ConnectionProfile,
    plan: QueryRunPlan,
) -> Result<QueryResult, String> {
    let QueryRunPlan {
        database,
        sql,
        mut cancel_rx,
        ..
    } = plan;
    let database = (!database.is_empty()).then_some(database.as_str());
    let password = if pool.cached_pool(&profile, database).await.is_some() {
        None
    } else {
        read_secret(secrets, profile.id.clone()).await?
    };
    if *cancel_rx.borrow() {
        return Err("query cancelled".to_string());
    }
    run_query_for_database_cancellable(
        &pool,
        &profile,
        password.as_deref(),
        database,
        &sql,
        &mut cancel_rx,
    )
    .await
    .map_err(|error| error.to_string())
}

/// Apply an editor message and track canvas focus so workspace shortcuts can
/// stay out of the way while the user is typing SQL. Returns the editor's
/// follow-up task (blink ticks, pastes, ...).
pub fn update_editor(
    tab: &mut QueryTabState,
    message: &EditorMessage,
) -> iced::Task<EditorMessage> {
    match message {
        EditorMessage::CanvasFocusGained | EditorMessage::MouseClick(_) => {
            tab.editor_focused = true;
        }
        EditorMessage::CanvasFocusLost => {
            tab.editor_focused = false;
        }
        _ => {}
    }
    tab.editor.update(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use grid_core::{CellValue, ColumnMeta, QueryResult};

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
                vec![CellValue::Int(2), CellValue::Null],
            ],
            affected_rows: 0,
            elapsed: Duration::from_millis(12),
        }
    }

    fn loaded() -> QueryTabState {
        let mut state = QueryTabState::new("shop");
        let plan = state
            .begin_run("SELECT id, name FROM orders".into())
            .unwrap();
        assert!(matches!(
            state.apply_result(plan.request_id, Ok(result())),
            QueryApply::Succeeded { .. }
        ));
        state
    }

    #[test]
    fn run_lifecycle_guards_empty_and_double_runs() {
        let mut state = QueryTabState::new("");
        assert!(state.begin_run("  \n ".into()).is_none());
        assert!(!state.running);

        let plan = state.begin_run("  SELECT 1;  ".into()).unwrap();
        assert_eq!(plan.sql, "SELECT 1;");
        assert_eq!(plan.database, "");
        assert!(state.running);
        assert!(
            state.begin_run("SELECT 2".into()).is_none(),
            "already running"
        );

        assert_eq!(
            state.apply_result(plan.request_id + 9, Ok(result())),
            QueryApply::Stale
        );
        assert!(state.running, "stale result leaves the run untouched");
        assert_eq!(state.apply_result(0, Ok(result())), QueryApply::Stale);

        let applied = state.apply_result(plan.request_id, Ok(result()));
        assert_eq!(
            applied,
            QueryApply::Succeeded {
                message: "2 rows returned · 12.0 ms".into(),
                history_sql: Some("SELECT 1;".into()),
                refresh_schema: false,
            }
        );
        assert!(!state.running);
        assert_eq!(state.result.as_ref().unwrap().rows.len(), 2);
        assert_eq!(state.columns.len(), 2);
    }

    #[test]
    fn ddl_style_results_report_affected_rows_and_refresh_schema() {
        let mut state = QueryTabState::new("shop");
        let plan = state
            .begin_run("UPDATE orders SET name = 'x'".into())
            .unwrap();
        let dml = QueryResult {
            affected_rows: 1,
            elapsed: Duration::from_millis(3),
            ..QueryResult::default()
        };
        assert_eq!(
            state.apply_result(plan.request_id, Ok(dml)),
            QueryApply::Succeeded {
                message: "Query OK · 1 row affected · 3.0 ms".into(),
                history_sql: Some("UPDATE orders SET name = 'x'".into()),
                refresh_schema: false,
            }
        );

        let plan = state.begin_run("CREATE TABLE t (id INT)".into()).unwrap();
        assert_eq!(
            state.apply_result(plan.request_id, Ok(QueryResult::default())),
            QueryApply::Succeeded {
                message: "Query OK · 0 rows affected · 0.00 ms".into(),
                history_sql: Some("CREATE TABLE t (id INT)".into()),
                refresh_schema: true,
            }
        );
    }

    #[test]
    fn errors_keep_previous_result_and_cancel_drops_late_results() {
        let mut state = loaded();
        let plan = state.begin_run("SELECT * FROM missing".into()).unwrap();
        assert_eq!(
            state.apply_result(
                plan.request_id,
                Err("database error: Error 1146: Table 'shop.missing' doesn't exist".into())
            ),
            QueryApply::Failed
        );
        assert!(!state.running);
        assert_eq!(
            state.error.as_deref(),
            Some("database error: Error 1146: Table 'shop.missing' doesn't exist")
        );
        assert_eq!(
            state.result.as_ref().unwrap().rows.len(),
            2,
            "previous result survives a failed run"
        );
        assert!(state.dismiss_error());
        assert!(state.error.is_none());
        assert!(!state.dismiss_error());

        let plan = state.begin_run("SELECT SLEEP(30)".into()).unwrap();
        assert!(state.cancel_run());
        assert!(!state.running);
        assert_eq!(state.status_message.as_deref(), Some("Query cancelled."));
        assert!(!state.cancel_run(), "idle cancel is a no-op");
        assert_eq!(
            state.apply_result(plan.request_id, Ok(result())),
            QueryApply::Stale,
            "late result after cancel is dropped"
        );
        assert!(state.begin_run("SELECT 1".into()).is_some());
    }

    #[test]
    fn connection_loss_fails_running_query_and_keeps_idle_result() {
        let mut state = loaded();
        state.on_connection_lost();
        assert!(state.error.is_none(), "idle loss keeps the loaded result");
        assert!(state.result.is_some());

        let plan = state.begin_run("SELECT SLEEP(30)".into()).unwrap();
        state.on_connection_lost();
        assert!(!state.running);
        assert!(state.error.is_some());
        assert_eq!(
            state.apply_result(plan.request_id, Ok(result())),
            QueryApply::Stale
        );
    }

    #[test]
    fn copy_payloads_and_selection_bounds() {
        let mut state = loaded();
        assert_eq!(
            state.copy_all_payload().unwrap().0,
            "id\tname\n1\tAki\n2\tNULL"
        );
        assert!(state.copy_selection_payload().is_none());
        assert!(state.select_cell(1, 1));
        assert_eq!(
            state.columns[1].selected_cell,
            Some(CellPosition { row: 1, col: 1 })
        );
        assert_eq!(state.copy_selection_payload().unwrap().0, "NULL");
        assert_eq!(state.copy_shortcut_payload().unwrap().0, "NULL");
        assert!(!state.select_cell(9, 0));
        assert!(!state.select_cell(0, 9));
    }

    #[test]
    fn column_widths_survive_rerun_and_resize_commits_on_release() {
        let mut state = loaded();
        let base = state.columns[1].width;
        state.resize_column(1, 30.0);
        assert_eq!(state.columns[1].width, base, "no commit per move");
        assert_eq!(state.columns[1].resize_offset, Some(30.0));
        state.finish_resize();
        assert_eq!(state.columns[1].width, base + 30.0);

        let plan = state
            .begin_run("SELECT id, name FROM orders".into())
            .unwrap();
        state.apply_result(plan.request_id, Ok(result()));
        assert_eq!(
            state.columns[1].width,
            base + 30.0,
            "same columns keep resized widths"
        );

        let mut changed = result();
        changed.columns.push(ColumnMeta {
            name: "extra".into(),
            type_name: "TEXT".into(),
        });
        let plan = state.begin_run("SELECT id, name, extra".into()).unwrap();
        state.apply_result(plan.request_id, Ok(changed));
        assert_eq!(state.columns.len(), 3);
        assert_eq!(state.columns[2].name, "extra");
    }

    #[test]
    fn editor_content_drives_runs_and_focus_tracking() {
        let mut state = QueryTabState::new("shop");
        assert!(state.editor_focused, "new query tabs start focused");
        assert!(state.editor.is_focused());
        let _ = update_editor(&mut state, &EditorMessage::CanvasFocusLost);
        assert!(!state.editor_focused);
        let _ = update_editor(&mut state, &EditorMessage::CanvasFocusGained);
        assert!(state.editor_focused);

        let _ = update_editor(
            &mut state,
            &EditorMessage::Paste("SELECT id FROM orders;\n".into()),
        );
        let plan = state.begin_run(state.editor.content()).unwrap();
        assert_eq!(plan.sql, "SELECT id FROM orders;");
    }

    #[test]
    fn elapsed_formatting_and_schema_change_detection() {
        assert_eq!(format_elapsed(Duration::ZERO), "0.00 ms");
        assert_eq!(format_elapsed(Duration::from_micros(400)), "0.40 ms");
        assert_eq!(format_elapsed(Duration::from_millis(12)), "12.0 ms");
        assert_eq!(format_elapsed(Duration::from_millis(999)), "999.0 ms");
        assert_eq!(format_elapsed(Duration::from_millis(1500)), "1.50 s");

        assert!(is_schema_changing_sql("CREATE TABLE t (id INT)"));
        assert!(is_schema_changing_sql("  drop table t;"));
        assert!(is_schema_changing_sql(
            "-- comment\nALTER TABLE t ADD c INT"
        ));
        assert!(is_schema_changing_sql("/* lead */ TRUNCATE TABLE t"));
        assert!(is_schema_changing_sql("# note\nRENAME TABLE a TO b"));
        assert!(is_schema_changing_sql(
            "/*!50000 CREATE TABLE t (id INT) */"
        ));
        assert!(!is_schema_changing_sql("SELECT * FROM t"));
        assert!(!is_schema_changing_sql("INSERT INTO t VALUES (1)"));
        assert!(!is_schema_changing_sql(""));
        assert!(!is_schema_changing_sql("--2 + 2"));
    }

    #[test]
    fn history_panel_toggles_and_debug_skips_editor() {
        let mut state = loaded();
        assert!(!state.dismiss_history());
        state.toggle_history();
        assert!(state.show_history);
        assert!(state.dismiss_history());
        assert!(!state.show_history);
        let rendered = format!("{state:?}");
        assert!(rendered.contains("QueryTabState"));
        assert!(rendered.contains("shop"));
    }
}
