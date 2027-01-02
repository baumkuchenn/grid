use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use grid_core::{
    default_legacy_path, ConnectionProfile, KeyringStore, LegacyImportReport, PoolManager,
    ProfileStore, QueryResult, SchemaOverview, SecretStore, TablePage,
};
use iced::widget::operation::AbsoluteOffset;
use iced::widget::{container, operation, row, stack, text, Space};
use iced::{
    event, keyboard, time, window, Alignment, Element, Fill, Size, Subscription, Task, Theme,
};

use crate::state::connections::{
    self, ConnectionForm, ConnectionTest, ConnectionsModal, ConnectionsState, FormField,
    InitialLoad,
};
use crate::state::query::{self as query_state, QueryApply, QueryMessage};
use crate::state::settings::AppSettings;
use crate::state::table::{
    self as table_state, InlineEditCommit, InspectorQueryKind, MutationApply, MutationKind,
    TableMessage, FILTER_DEBOUNCE,
};
use crate::state::workspace::{self, DdlApply, DdlDialogKind, WorkspaceState, WorkspaceStatus};
use crate::theme;
use crate::ui;
use iced_code_editor::Message as EditorMessage;

/// Recorded at the very start of `main` for cold-start measurements.
pub static PROCESS_START: OnceLock<Instant> = OnceLock::new();
static FIRST_VIEW_LOGGED: AtomicBool = AtomicBool::new(false);
static FIRST_REDRAW_SEEN: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Connections,
    Workspace,
}

/// Top-level in-window menus (D9: no native menu bar in v1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    File,
    Edit,
    View,
    Help,
}

impl MenuKind {
    pub const ALL: [MenuKind; 4] = [
        MenuKind::File,
        MenuKind::Edit,
        MenuKind::View,
        MenuKind::Help,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MenuKind::File => "FILE",
            MenuKind::Edit => "EDIT",
            MenuKind::View => "VIEW",
            MenuKind::Help => "HELP",
        }
    }

    pub fn index(self) -> usize {
        match self {
            MenuKind::File => 0,
            MenuKind::Edit => 1,
            MenuKind::View => 2,
            MenuKind::Help => 3,
        }
    }
}

/// Actions selectable from the in-window menu dropdowns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    NewQuery,
    CloseTab,
    Refresh,
    BackToConnections,
    Quit,
    Copy,
    FocusSchemaSearch,
    ToggleSidebar,
    ToggleMaximize,
    About,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub id: u64,
    pub success: bool,
    pub message: String,
}

#[derive(Debug, Clone)]
pub enum Message {
    FirstFrame(Instant),
    Noop,
    AppLoaded(InitialLoad),

    // Connections list
    SearchChanged(String),
    ClearSearch,
    ConnectionCardHovered(String),
    ConnectionCardUnhovered(String),
    ConnectionMenuToggled(String),
    ConnectionsScrolled(f32),
    AddConnection,
    EditConnection(String),
    DeleteRequested(String),
    DeleteConfirmed,
    ProfileDeleted(Result<Vec<ConnectionProfile>, String>),
    ModalDismiss,
    TestSavedProfile(String),
    SavedTestFinished {
        profile_id: String,
        result: Result<String, String>,
    },

    // Connection form
    FormField(FormField, String),
    FormToggleShowPassword,
    FormToggleClearPassword,
    FormTest,
    FormTestFinished {
        seq: u64,
        result: Result<String, String>,
    },
    FormSubmit,
    ProfileSaved(Result<Vec<ConnectionProfile>, String>),
    FormBack,

    // Legacy import
    ImportConfirm,
    ImportFinished(Result<(Vec<ConnectionProfile>, LegacyImportReport), String>),

    // Workspace connection / heartbeat
    OpenConnection(String),
    BackToConnections,
    WorkspaceConnected {
        session_id: u64,
        profile_id: String,
        epoch: u64,
        result: Result<String, String>,
    },
    WorkspaceRetry,
    WorkspaceHeartbeat,
    WorkspaceHeartbeatFinished {
        session_id: u64,
        epoch: u64,
        seq: u64,
        alive: bool,
    },

    // Workspace schema / sidebar
    WorkspaceSchemaLoaded {
        session_id: u64,
        request_id: u64,
        result: Result<SchemaOverview, String>,
    },
    SchemaRefresh,
    SchemaSearchChanged(String),
    SchemaSearchClear,
    SchemaToggleDatabase(String),

    // Workspace tabs / shortcuts
    OpenTableTab {
        database: String,
        table: String,
    },
    OpenQueryTab,
    SelectTab(String),
    CloseTab(String),
    CloseActiveTab,
    ToggleSidebar,
    ToggleSidebarShortcut,
    FocusSchemaSearch,
    FocusSchemaSearchNow,
    RefreshWorkspace,

    // Workspace table browser
    Table(TableMessage),
    TablePageLoaded {
        session_id: u64,
        epoch: u64,
        tab_id: String,
        request_id: u64,
        result: Result<TablePage, String>,
    },
    TableFilterDebounce {
        session_id: u64,
        epoch: u64,
        tab_id: String,
        seq: u64,
    },
    TableInspectorLoaded {
        session_id: u64,
        epoch: u64,
        tab_id: String,
        request_id: u64,
        kind: InspectorQueryKind,
        result: Result<QueryResult, String>,
    },
    TableExportFinished {
        session_id: u64,
        tab_id: String,
        request_id: u64,
        result: Result<Option<String>, String>,
    },
    TableCopyShortcut,
    TableEditShortcut,
    TableTabShortcut {
        backwards: bool,
    },
    TableMutationFinished {
        session_id: u64,
        epoch: u64,
        tab_id: String,
        request_id: u64,
        kind: MutationKind,
        result: Result<u64, String>,
    },

    // Workspace query editor
    Query(QueryMessage),
    QueryRunFinished {
        session_id: u64,
        epoch: u64,
        tab_id: String,
        request_id: u64,
        result: Result<QueryResult, String>,
    },
    RunQueryShortcut,

    // Workspace DDL dialogs
    OpenDdlDialog(DdlDialogKind),
    DdlNameChanged(String),
    DdlToggleDuplicateData,
    DdlToggleDisableFk,
    DdlSubmit,
    DdlClose,
    DdlFinished {
        session_id: u64,
        epoch: u64,
        request_id: u64,
        result: Result<u64, String>,
    },

    // Toast / keyboard
    DismissToast(u64),
    Escape,

    // Window state / in-window menu / about (Phase 7)
    WindowOpened(window::Id),
    WindowResized(Size),
    WindowSaveDebounced(u64),
    MenuPressed(MenuKind),
    MenuItem(MenuItem),
    AboutDismiss,
    Quit,
}

pub struct GridApp {
    theme: Theme,

    pool: Arc<PoolManager>,
    store: Arc<ProfileStore>,
    secrets: Arc<dyn SecretStore>,

    screen: Screen,
    connections: ConnectionsState,
    workspace: Option<WorkspaceState>,

    toast: Option<Toast>,
    toast_seq: u64,
    /// Guards `FormTestFinished` against a closed/replaced form.
    form_test_seq: u64,
    /// Monotonic workspace session id used to drop stale async results.
    workspace_session_seq: u64,
    /// Set when the active query editor reports `Enter`; the matching
    /// Cmd/Ctrl+Enter shortcut uses it to undo the inserted newline.
    query_enter_pending: bool,
    first_frame_ms: Option<f64>,

    /// Persisted window settings (Phase 7); saved debounced on resize.
    settings: AppSettings,
    settings_seq: u64,
    window_id: Option<window::Id>,
    menu_open: Option<MenuKind>,
    show_about: bool,
}

impl GridApp {
    pub fn new() -> (Self, Task<Message>) {
        let store = Arc::new(ProfileStore::new().unwrap_or_else(|_| ProfileStore::unavailable()));
        let legacy_path = default_legacy_path();
        let pool = Arc::new(PoolManager::new());
        let secrets: Arc<dyn SecretStore> = Arc::new(KeyringStore::new());

        let app = Self {
            theme: theme::muji(),
            pool: pool.clone(),
            store: store.clone(),
            secrets,

            screen: Screen::Connections,
            connections: ConnectionsState::default(),
            workspace: None,

            toast: None,
            toast_seq: 0,
            form_test_seq: 0,
            workspace_session_seq: 0,
            query_enter_pending: false,
            first_frame_ms: None,

            settings: AppSettings::load_default(),
            settings_seq: 0,
            window_id: None,
            menu_open: None,
            show_about: false,
        };

        let task = Task::perform(
            connections::load_initial(store, legacy_path),
            Message::AppLoaded,
        );
        (app, task)
    }

    pub fn theme(&self) -> Theme {
        self.theme.clone()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions = vec![
            event::listen_raw(app_event),
            ui::native_menu::subscription(),
        ];

        // The 15s heartbeat only exists while a connected workspace is open;
        // dropping the workspace (or switching status) removes the timer.
        if self
            .workspace
            .as_ref()
            .is_some_and(|workspace| matches!(workspace.status, WorkspaceStatus::Connected(_)))
        {
            subscriptions
                .push(time::every(Duration::from_secs(15)).map(|_| Message::WorkspaceHeartbeat));
        }

        Subscription::batch(subscriptions)
    }

    fn show_toast(&mut self, success: bool, message: impl Into<String>) -> Task<Message> {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let id = self.toast_seq;
        self.toast = Some(Toast {
            id,
            success,
            message: message.into(),
        });
        let delay = if success { 5 } else { 8 };
        Task::perform(
            async move {
                tokio::time::sleep(Duration::from_secs(delay)).await;
            },
            move |_| Message::DismissToast(id),
        )
    }

    /// Persist settings off the UI thread (best-effort; failures only log).
    fn save_settings_task(&self) -> Task<Message> {
        let settings = self.settings.clone();
        Task::perform(
            async move {
                let _ = tokio::task::spawn_blocking(move || settings.save_default()).await;
            },
            |_| Message::Noop,
        )
    }

    fn start_workspace_connect(&mut self) -> Task<Message> {
        let Some(workspace) = self.workspace.as_mut() else {
            return Task::none();
        };
        // `WorkspaceState::new` starts at epoch 0 with `Connecting`; any later
        // Connecting state means a connect task is already in flight.
        if matches!(workspace.status, WorkspaceStatus::Connecting) && workspace.connection_epoch > 0
        {
            return Task::none();
        }
        let epoch = workspace.begin_connect();
        let session_id = workspace.session_id;
        let profile = workspace.profile.clone();
        let profile_id = profile.id.clone();
        Task::perform(
            connections::connect_profile(self.pool.clone(), self.secrets.clone(), profile),
            move |result| Message::WorkspaceConnected {
                session_id,
                profile_id: profile_id.clone(),
                epoch,
                result,
            },
        )
    }

    fn start_schema_load(&mut self) -> Task<Message> {
        let Some(workspace) = self.workspace.as_mut() else {
            return Task::none();
        };
        if !matches!(workspace.status, WorkspaceStatus::Connected(_)) {
            return Task::none();
        }
        let request_id = workspace.begin_schema_load();
        let session_id = workspace.session_id;
        let profile = workspace.profile.clone();
        Task::perform(
            workspace::load_schema(self.pool.clone(), profile),
            move |result| Message::WorkspaceSchemaLoaded {
                session_id,
                request_id,
                result,
            },
        )
    }

    fn close_profile_pools(&self, profile_id: String) -> Task<Message> {
        // Detach synchronously so reopening the same profile cannot race a
        // still-running close task for the previous session.
        let pools = self.pool.take_profile(&profile_id);
        if pools.is_empty() {
            return Task::none();
        }
        Task::perform(
            async move {
                for pool in pools {
                    pool.close().await;
                }
            },
            |_| Message::Noop,
        )
    }

    fn active_table_tab_id(&self) -> Option<String> {
        let workspace = self.workspace.as_ref()?;
        let tab = workspace.active_tab()?;
        tab.table.as_ref()?;
        Some(tab.id.clone())
    }

    fn with_table<R>(
        &mut self,
        tab_id: &str,
        action: impl FnOnce(&mut table_state::TableTabState) -> R,
    ) -> Option<R> {
        let workspace = self.workspace.as_mut()?;
        let tab = workspace.tabs.iter_mut().find(|tab| tab.id == tab_id)?;
        let table = tab.table.as_mut()?;
        Some(action(table))
    }

    fn active_query_tab_id(&self) -> Option<String> {
        let workspace = self.workspace.as_ref()?;
        let tab = workspace.active_tab()?;
        tab.query.as_ref()?;
        Some(tab.id.clone())
    }

    fn with_query<R>(
        &mut self,
        tab_id: &str,
        action: impl FnOnce(&mut query_state::QueryTabState) -> R,
    ) -> Option<R> {
        let workspace = self.workspace.as_mut()?;
        let tab = workspace.tabs.iter_mut().find(|tab| tab.id == tab_id)?;
        let query = tab.query.as_mut()?;
        Some(action(query))
    }

    /// True while the active query tab's editor has canvas focus. Workspace
    /// shortcuts must not fire while the user is typing SQL.
    fn active_query_editor_focused(&self) -> bool {
        let Some(workspace) = self.workspace.as_ref() else {
            return false;
        };
        workspace
            .active_tab()
            .and_then(|tab| tab.query.as_ref())
            .is_some_and(|query| query.editor_focused)
    }

    fn start_query_run(&mut self, tab_id: &str) -> Task<Message> {
        let plan = self
            .with_query(tab_id, |query| {
                let sql = query.editor.content();
                query.begin_run(sql)
            })
            .flatten();
        let Some(plan) = plan else {
            return Task::none();
        };
        let Some(workspace) = self.workspace.as_ref() else {
            return Task::none();
        };
        let session_id = workspace.session_id;
        let epoch = workspace.connection_epoch;
        let profile = workspace.profile.clone();
        let connected = matches!(workspace.status, WorkspaceStatus::Connected(_));
        if !connected {
            self.with_query(tab_id, |query| {
                query.apply_result(
                    plan.request_id,
                    Err("Connection lost. Reconnect before running queries.".to_string()),
                );
            });
            return Task::none();
        }
        let result_tab_id = tab_id.to_string();
        let request_id = plan.request_id;
        Task::perform(
            query_state::run_query_text(self.pool.clone(), self.secrets.clone(), profile, plan),
            move |result| Message::QueryRunFinished {
                session_id,
                epoch,
                tab_id: result_tab_id.clone(),
                request_id,
                result,
            },
        )
    }

    fn handle_query_message(&mut self, tab_id: &str, message: QueryMessage) -> Task<Message> {
        match message {
            QueryMessage::Editor(editor_message) => {
                let task = self.with_query(tab_id, |query| {
                    query_state::update_editor(query, &editor_message)
                });
                match task {
                    Some(task) => task.map(|next| Message::Query(QueryMessage::Editor(next))),
                    None => Task::none(),
                }
            }
            QueryMessage::Run => self.start_query_run(tab_id),
            QueryMessage::Cancel => {
                self.with_query(tab_id, |query| {
                    query.cancel_run();
                });
                Task::none()
            }
            QueryMessage::SelectCell { row, col } => {
                self.with_query(tab_id, |query| {
                    query.select_cell(row, col);
                });
                Task::none()
            }
            QueryMessage::CopyAll => {
                let payload = self
                    .with_query(tab_id, |query| query.copy_all_payload())
                    .flatten();
                self.copy_payload(payload)
            }
            QueryMessage::CopySelection => {
                let payload = self
                    .with_query(tab_id, |query| query.copy_selection_payload())
                    .flatten();
                self.copy_payload(payload)
            }
            QueryMessage::ToggleHistory => {
                self.with_query(tab_id, |query| query.toggle_history());
                Task::none()
            }
            QueryMessage::LoadHistory(index) => {
                let Some(sql) = self
                    .workspace
                    .as_ref()
                    .and_then(|workspace| workspace.query_history.get(index).cloned())
                else {
                    return Task::none();
                };
                let task = self.with_query(tab_id, |query| {
                    query.close_history();
                    query.editor.reset(&sql)
                });
                match task {
                    Some(task) => task.map(|next| Message::Query(QueryMessage::Editor(next))),
                    None => Task::none(),
                }
            }
            QueryMessage::ClearHistory => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.clear_query_history();
                }
                Task::none()
            }
            QueryMessage::DismissError => {
                self.with_query(tab_id, |query| {
                    query.dismiss_error();
                });
                Task::none()
            }
            QueryMessage::Synced(offset) => {
                let Some(header_id) = self.with_query(tab_id, |query| query.header_id.clone())
                else {
                    return Task::none();
                };
                operation::scroll_to(
                    header_id,
                    AbsoluteOffset {
                        x: offset.x,
                        y: 0.0,
                    },
                )
            }
            QueryMessage::ResizeColumn(column, delta) => {
                self.with_query(tab_id, |query| query.resize_column(column, delta));
                Task::none()
            }
            QueryMessage::ResizeFinished => {
                self.with_query(tab_id, |query| query.finish_resize());
                Task::none()
            }
        }
    }

    fn ensure_active_table_loaded(&mut self) -> Task<Message> {
        let Some(tab_id) = self.active_table_tab_id() else {
            return Task::none();
        };
        let should_load = self
            .with_table(&tab_id, |table| {
                table.result.is_none() && !table.loading && table.error.is_none()
            })
            .unwrap_or(false);
        if should_load {
            self.start_table_page_load(&tab_id)
        } else {
            Task::none()
        }
    }

    fn start_table_page_load(&mut self, tab_id: &str) -> Task<Message> {
        let pool = self.pool.clone();
        let secrets = self.secrets.clone();
        let Some(workspace) = self.workspace.as_ref() else {
            return Task::none();
        };
        let session_id = workspace.session_id;
        let epoch = workspace.connection_epoch;
        let profile = workspace.profile.clone();
        let connected = matches!(workspace.status, WorkspaceStatus::Connected(_));
        let Some(workspace) = self.workspace.as_mut() else {
            return Task::none();
        };
        let Some(tab) = workspace.tabs.iter_mut().find(|tab| tab.id == tab_id) else {
            return Task::none();
        };
        let Some(table) = tab.table.as_mut() else {
            return Task::none();
        };
        if !connected {
            table.loading = false;
            table.loading_count = false;
            if table.error.is_none() {
                table.error = Some("Connection lost. Reconnect to load table data.".to_string());
            }
            return Task::none();
        }
        let request_id = table.begin_page_load();
        let request = table.page_request();
        let result_tab_id = tab_id.to_string();
        Task::perform(
            table_state::load_table_page(pool, secrets, profile, request),
            move |result| Message::TablePageLoaded {
                session_id,
                epoch,
                tab_id: result_tab_id.clone(),
                request_id,
                result,
            },
        )
    }

    fn start_inspector_loads(&mut self, tab_id: &str) -> Task<Message> {
        let pool = self.pool.clone();
        let secrets = self.secrets.clone();
        let Some(workspace) = self.workspace.as_ref() else {
            return Task::none();
        };
        let session_id = workspace.session_id;
        let epoch = workspace.connection_epoch;
        let connected = matches!(workspace.status, WorkspaceStatus::Connected(_));
        let profile = workspace.profile.clone();
        if !connected {
            self.with_table(tab_id, |table| {
                if let Some(inspector) = table.inspector.as_mut() {
                    for query in [&mut inspector.columns, &mut inspector.indexes] {
                        if query.loading {
                            query.loading = false;
                            query.error = Some(
                                "Connection lost. Reconnect to open the inspector.".to_string(),
                            );
                        }
                    }
                }
            });
            return Task::none();
        }
        let Some(tab) = workspace.tabs.iter().find(|tab| tab.id == tab_id) else {
            return Task::none();
        };
        let Some(table) = tab.table.as_ref() else {
            return Task::none();
        };
        let Some(inspector) = table.inspector.as_ref() else {
            return Task::none();
        };
        let request_id = inspector.request_id;
        let database = table.database.clone();
        let table_name = table.table.clone();

        let mut tasks = Vec::new();
        for kind in [InspectorQueryKind::Columns, InspectorQueryKind::Indexes] {
            let pool = pool.clone();
            let secrets = secrets.clone();
            let profile = profile.clone();
            let database = database.clone();
            let table_name = table_name.clone();
            let result_tab_id = tab_id.to_string();
            tasks.push(Task::perform(
                table_state::load_inspector_query(
                    pool, secrets, profile, database, table_name, kind,
                ),
                move |result| Message::TableInspectorLoaded {
                    session_id,
                    epoch,
                    tab_id: result_tab_id.clone(),
                    request_id,
                    kind,
                    result,
                },
            ));
        }
        Task::batch(tasks)
    }

    fn start_export_save(
        &mut self,
        tab_id: &str,
        request_id: u64,
        default_file_name: String,
        sql: String,
    ) -> Task<Message> {
        let Some(workspace) = self.workspace.as_ref() else {
            return Task::none();
        };
        let session_id = workspace.session_id;
        let result_tab_id = tab_id.to_string();
        Task::perform(
            table_state::save_export_sql(default_file_name, sql),
            move |result| Message::TableExportFinished {
                session_id,
                tab_id: result_tab_id.clone(),
                request_id,
                result,
            },
        )
    }

    fn start_table_mutation(
        &mut self,
        tab_id: &str,
        plan: table_state::MutationPlan,
    ) -> Task<Message> {
        let Some(workspace) = self.workspace.as_ref() else {
            return Task::none();
        };
        let session_id = workspace.session_id;
        let epoch = workspace.connection_epoch;
        let profile = workspace.profile.clone();
        let connected = matches!(workspace.status, WorkspaceStatus::Connected(_));
        if !connected {
            self.with_table(tab_id, |table| {
                table.apply_mutation_result(
                    plan.request_id,
                    plan.kind,
                    Err("Connection lost. Reconnect before editing data.".to_string()),
                );
            });
            return Task::none();
        }
        let pool = self.pool.clone();
        let secrets = self.secrets.clone();
        let result_tab_id = tab_id.to_string();
        let kind = plan.kind;
        let request_id = plan.request_id;
        Task::perform(
            table_state::run_mutation(pool, secrets, profile, plan.payload),
            move |result| Message::TableMutationFinished {
                session_id,
                epoch,
                tab_id: result_tab_id.clone(),
                request_id,
                kind,
                result,
            },
        )
    }

    fn start_ddl_task(&mut self, request_id: u64, request: workspace::DdlRequest) -> Task<Message> {
        let Some(workspace) = self.workspace.as_ref() else {
            return Task::none();
        };
        let session_id = workspace.session_id;
        let epoch = workspace.connection_epoch;
        let profile = workspace.profile.clone();
        Task::perform(
            workspace::run_ddl(self.pool.clone(), self.secrets.clone(), profile, request),
            move |result| Message::DdlFinished {
                session_id,
                epoch,
                request_id,
                result,
            },
        )
    }

    fn close_database_pool(&self, database: String) -> Task<Message> {
        let Some(profile) = self
            .workspace
            .as_ref()
            .map(|workspace| workspace.profile.clone())
        else {
            return Task::none();
        };
        let pool = self.pool.clone();
        Task::perform(
            async move {
                pool.close(&profile, Some(&database)).await;
            },
            |_| Message::Noop,
        )
    }

    fn focus_inline_edit(&self, tab_id: &str) -> Task<Message> {
        let Some(workspace) = self.workspace.as_ref() else {
            return Task::none();
        };
        let target = workspace
            .tabs
            .iter()
            .find(|tab| tab.id == tab_id)
            .and_then(|tab| tab.table.as_ref())
            .and_then(|table| table.inline_edit.as_ref())
            .map(|edit| (edit.row, edit.col));
        match target {
            Some((row, col)) => {
                operation::focus::<Message>(table_state::inline_edit_input_id(row, col))
            }
            None => Task::none(),
        }
    }

    fn copy_payload(&mut self, payload: Option<(String, String)>) -> Task<Message> {
        let Some((text, message)) = payload else {
            return Task::none();
        };
        let toast = self.show_toast(true, message);
        Task::batch(vec![toast, iced::clipboard::write::<Message>(text)])
    }

    fn start_open_table_loads(&mut self) -> Task<Message> {
        let ids: Vec<String> = self
            .workspace
            .as_ref()
            .map(|workspace| {
                workspace
                    .tabs
                    .iter()
                    .filter(|tab| tab.table.is_some())
                    .map(|tab| tab.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        Task::batch(
            ids.iter()
                .map(|tab_id| self.start_table_page_load(tab_id))
                .collect::<Vec<_>>(),
        )
    }

    fn handle_table_message(&mut self, tab_id: &str, message: TableMessage) -> Task<Message> {
        match message {
            TableMessage::Synced(offset) => {
                let Some(header_id) = self.with_table(tab_id, |table| table.header_id.clone())
                else {
                    return Task::none();
                };
                operation::scroll_to(
                    header_id,
                    AbsoluteOffset {
                        x: offset.x,
                        y: 0.0,
                    },
                )
            }
            TableMessage::ResizeColumn(column, delta) => {
                self.with_table(tab_id, |table| table.resize_column(column, delta));
                Task::none()
            }
            TableMessage::ResizeFinished => {
                self.with_table(tab_id, |table| table.finish_resize());
                Task::none()
            }
            TableMessage::ToggleFilterBar => {
                self.with_table(tab_id, |table| table.toggle_filter_bar());
                Task::none()
            }
            TableMessage::FilterAdd => {
                self.with_table(tab_id, |table| table.add_filter());
                Task::none()
            }
            TableMessage::FilterClear => {
                let changed = self
                    .with_table(tab_id, |table| table.clear_filters())
                    .unwrap_or(false);
                if changed {
                    self.start_table_page_load(tab_id)
                } else {
                    Task::none()
                }
            }
            TableMessage::FilterRemove(index) => {
                let changed = self
                    .with_table(tab_id, |table| table.remove_filter(index))
                    .unwrap_or(false);
                if changed {
                    self.start_table_page_load(tab_id)
                } else {
                    Task::none()
                }
            }
            TableMessage::FilterColumnChanged { index, column } => {
                let changed = self
                    .with_table(tab_id, |table| table.update_filter_column(index, column))
                    .unwrap_or(false);
                if changed {
                    self.start_table_page_load(tab_id)
                } else {
                    Task::none()
                }
            }
            TableMessage::FilterOperatorChanged { index, operator } => {
                let changed = self
                    .with_table(tab_id, |table| {
                        table.update_filter_operator(index, operator)
                    })
                    .unwrap_or(false);
                if changed {
                    self.start_table_page_load(tab_id)
                } else {
                    Task::none()
                }
            }
            TableMessage::FilterValueChanged { index, value } => {
                let Some(seq) = self
                    .with_table(tab_id, |table| table.update_filter_value(index, value))
                    .flatten()
                else {
                    return Task::none();
                };
                let Some(workspace) = self.workspace.as_ref() else {
                    return Task::none();
                };
                let session_id = workspace.session_id;
                let epoch = workspace.connection_epoch;
                let result_tab_id = tab_id.to_string();
                Task::perform(
                    async move {
                        tokio::time::sleep(FILTER_DEBOUNCE).await;
                    },
                    move |_| Message::TableFilterDebounce {
                        session_id,
                        epoch,
                        tab_id: result_tab_id.clone(),
                        seq,
                    },
                )
            }
            TableMessage::SortColumn(column) => {
                let changed = self
                    .with_table(tab_id, |table| table.cycle_sort(column))
                    .unwrap_or(false);
                if changed {
                    self.start_table_page_load(tab_id)
                } else {
                    Task::none()
                }
            }
            TableMessage::PreviousPage => {
                let changed = self
                    .with_table(tab_id, |table| table.previous_page())
                    .unwrap_or(false);
                if changed {
                    self.start_table_page_load(tab_id)
                } else {
                    Task::none()
                }
            }
            TableMessage::NextPage => {
                let changed = self
                    .with_table(tab_id, |table| table.next_page())
                    .unwrap_or(false);
                if changed {
                    self.start_table_page_load(tab_id)
                } else {
                    Task::none()
                }
            }
            TableMessage::Refresh => self.start_table_page_load(tab_id),
            TableMessage::ToggleRow(row) => {
                self.with_table(tab_id, |table| table.toggle_row(row));
                Task::none()
            }
            TableMessage::ToggleAllRows => {
                self.with_table(tab_id, |table| table.toggle_all_rows());
                Task::none()
            }
            TableMessage::SelectCell { row, col } => {
                let click = self
                    .with_table(tab_id, |table| table.select_or_edit_cell(row, col))
                    .unwrap_or(table_state::CellClick::Ignored);
                if click == table_state::CellClick::EditStarted {
                    self.focus_inline_edit(tab_id)
                } else {
                    Task::none()
                }
            }
            TableMessage::CopyAll => {
                let payload = self
                    .with_table(tab_id, |table| table.copy_all_payload())
                    .flatten();
                self.copy_payload(payload)
            }
            TableMessage::CopySelection => {
                let payload = self
                    .with_table(tab_id, |table| table.copy_selection_payload())
                    .flatten();
                self.copy_payload(payload)
            }
            TableMessage::OpenInspector => {
                let request_id = self.with_table(tab_id, |table| table.open_inspector());
                if request_id.is_some_and(|id| id != 0) {
                    self.start_inspector_loads(tab_id)
                } else {
                    Task::none()
                }
            }
            TableMessage::CloseInspector => {
                self.with_table(tab_id, |table| table.close_inspector());
                Task::none()
            }
            TableMessage::InspectorTab(tab) => {
                self.with_table(tab_id, |table| table.set_inspector_tab(tab));
                Task::none()
            }
            TableMessage::OpenExport => {
                self.with_table(tab_id, |table| table.open_export_preview());
                Task::none()
            }
            TableMessage::ExportRequest => {
                let export = self
                    .with_table(tab_id, |table| {
                        let file_name = table.export_file_name();
                        table
                            .begin_export()
                            .map(|(request_id, sql)| (request_id, file_name, sql))
                    })
                    .flatten();
                match export {
                    Some((request_id, file_name, sql)) => {
                        self.start_export_save(tab_id, request_id, file_name, sql)
                    }
                    None => Task::none(),
                }
            }
            TableMessage::CloseExport => {
                self.with_table(tab_id, |table| table.close_export());
                Task::none()
            }
            TableMessage::OpenAddRow => {
                let opened = self
                    .with_table(tab_id, |table| table.open_add_row())
                    .unwrap_or(false);
                if opened {
                    operation::focus::<Message>(table_state::add_row_field_id(0))
                } else {
                    Task::none()
                }
            }
            TableMessage::AddRowFieldChanged { index, value } => {
                self.with_table(tab_id, |table| {
                    table.update_add_row_field(index, value);
                });
                Task::none()
            }
            TableMessage::AddRowSubmit => {
                let plan = self
                    .with_table(tab_id, |table| table.submit_add_row())
                    .flatten();
                match plan {
                    Some(plan) => self.start_table_mutation(tab_id, plan),
                    None => Task::none(),
                }
            }
            TableMessage::CloseAddRow => {
                self.with_table(tab_id, |table| table.close_add_row());
                Task::none()
            }
            TableMessage::OpenDeleteConfirm => {
                self.with_table(tab_id, |table| table.open_delete_confirm());
                Task::none()
            }
            TableMessage::DeleteConfirm => {
                let plan = self
                    .with_table(tab_id, |table| table.submit_delete())
                    .flatten();
                match plan {
                    Some(plan) => self.start_table_mutation(tab_id, plan),
                    None => Task::none(),
                }
            }
            TableMessage::CloseDeleteConfirm => {
                self.with_table(tab_id, |table| table.close_delete_confirm());
                Task::none()
            }
            TableMessage::InlineEditInput(value) => {
                self.with_table(tab_id, |table| table.update_inline_edit_input(value));
                Task::none()
            }
            TableMessage::InlineEditToggleNull => {
                self.with_table(tab_id, |table| table.toggle_inline_edit_null());
                Task::none()
            }
            TableMessage::InlineEditSubmit => {
                let commit = self
                    .with_table(tab_id, |table| table.submit_inline_edit())
                    .unwrap_or(InlineEditCommit::Ignored);
                match commit {
                    InlineEditCommit::Started(plan) => self.start_table_mutation(tab_id, plan),
                    InlineEditCommit::Closed => Task::none(),
                    InlineEditCommit::Invalid | InlineEditCommit::Ignored => Task::none(),
                }
            }
            TableMessage::CancelInlineEdit => {
                self.with_table(tab_id, |table| table.cancel_inline_edit());
                Task::none()
            }
        }
    }

    /// Invalidate any in-flight form test (form closed, replaced, or edited).
    fn invalidate_form_test(&mut self) -> u64 {
        self.form_test_seq = self.form_test_seq.wrapping_add(1);
        self.form_test_seq
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        // The code editor translates Cmd/Ctrl+Enter into a plain Enter and
        // inserts a newline; remember the Enter so the matching
        // RunQueryShortcut can undo it before running (Phase 0 spike
        // pattern). Any other message clears the flag.
        match &message {
            Message::Query(QueryMessage::Editor(EditorMessage::Enter)) => {
                self.query_enter_pending = true;
            }
            Message::RunQueryShortcut => {}
            _ => self.query_enter_pending = false,
        }

        match message {
            Message::FirstFrame(instant) => {
                if let Some(start) = PROCESS_START.get() {
                    let ms = instant.saturating_duration_since(*start).as_secs_f64() * 1000.0;
                    self.first_frame_ms = Some(ms);
                    tracing::info!("first frame presented at {ms:.1} ms");
                }
                Task::none()
            }
            Message::Noop => Task::none(),

            Message::WindowOpened(id) => {
                self.window_id = Some(id);
                // Install the native menu only after winit created the
                // window/app (installing earlier gets overwritten).
                ui::native_menu::install();
                Task::none()
            }
            Message::WindowResized(size) => {
                self.settings.window.width = size.width;
                self.settings.window.height = size.height;
                self.settings_seq = self.settings_seq.wrapping_add(1);
                let seq = self.settings_seq;
                Task::perform(
                    async move {
                        tokio::time::sleep(Duration::from_millis(600)).await;
                        seq
                    },
                    Message::WindowSaveDebounced,
                )
            }
            Message::WindowSaveDebounced(seq) => {
                if seq == self.settings_seq {
                    self.save_settings_task()
                } else {
                    Task::none()
                }
            }
            Message::MenuPressed(kind) => {
                self.menu_open = if self.menu_open == Some(kind) {
                    None
                } else {
                    Some(kind)
                };
                Task::none()
            }
            Message::MenuItem(item) => {
                self.menu_open = None;
                match item {
                    MenuItem::NewQuery => self.update(Message::OpenQueryTab),
                    MenuItem::CloseTab => self.update(Message::CloseActiveTab),
                    MenuItem::Refresh => self.update(Message::RefreshWorkspace),
                    MenuItem::BackToConnections => self.update(Message::BackToConnections),
                    MenuItem::Quit => self.update(Message::Quit),
                    MenuItem::Copy => self.update(Message::TableCopyShortcut),
                    MenuItem::FocusSchemaSearch => self.update(Message::FocusSchemaSearch),
                    MenuItem::ToggleSidebar => self.update(Message::ToggleSidebar),
                    MenuItem::ToggleMaximize => {
                        self.settings.window.maximized = !self.settings.window.maximized;
                        self.settings_seq = self.settings_seq.wrapping_add(1);
                        let save = self.save_settings_task();
                        let toggle = self
                            .window_id
                            .map(window::toggle_maximize)
                            .unwrap_or_else(Task::none);
                        Task::batch(vec![save, toggle])
                    }
                    MenuItem::About => {
                        self.show_about = true;
                        Task::none()
                    }
                }
            }
            Message::AboutDismiss => {
                self.show_about = false;
                Task::none()
            }
            Message::Quit => {
                let save = self.save_settings_task();
                let close = self.window_id.map(window::close).unwrap_or_else(Task::none);
                Task::batch(vec![save, close])
            }

            Message::AppLoaded(load) => {
                self.connections.loaded = true;
                self.connections.load_error = load.error;
                self.connections.profiles = load.profiles;
                if let Some(summary) = load.legacy_prompt {
                    self.connections.modal = Some(ConnectionsModal::LegacyImport { summary });
                }
                if let Some(warning) = load.warning {
                    self.show_toast(false, warning)
                } else {
                    Task::none()
                }
            }

            Message::SearchChanged(value) => {
                self.connections.search = value;
                self.connections.open_menu_profile = None;
                Task::none()
            }
            Message::ClearSearch => {
                self.connections.search.clear();
                self.connections.open_menu_profile = None;
                Task::none()
            }
            Message::ConnectionCardHovered(profile_id) => {
                self.connections.hovered_profile = Some(profile_id);
                Task::none()
            }
            Message::ConnectionCardUnhovered(profile_id) => {
                if self.connections.hovered_profile.as_deref() == Some(profile_id.as_str()) {
                    self.connections.hovered_profile = None;
                }
                Task::none()
            }
            Message::ConnectionMenuToggled(profile_id) => {
                if self.connections.open_menu_profile.as_deref() == Some(profile_id.as_str()) {
                    self.connections.open_menu_profile = None;
                } else {
                    self.connections.open_menu_profile = Some(profile_id);
                }
                Task::none()
            }
            Message::ConnectionsScrolled(offset_y) => {
                self.connections.scroll_offset_y = offset_y.max(0.0);
                Task::none()
            }
            Message::AddConnection => {
                self.connections.open_menu_profile = None;
                if self.connections.form.is_some() {
                    return Task::none();
                }
                self.invalidate_form_test();
                self.connections.form = Some(ConnectionForm::new());
                operation::focus::<Message>(ui::connections::FORM_NAME_ID)
            }
            Message::EditConnection(profile_id) => {
                self.connections.open_menu_profile = None;
                let Some(profile) = self.connections.profile(&profile_id).cloned() else {
                    return self.show_toast(false, "That connection no longer exists.");
                };
                self.invalidate_form_test();
                self.connections.form = Some(ConnectionForm::edit(&profile));
                operation::focus::<Message>(ui::connections::FORM_NAME_ID)
            }
            Message::DeleteRequested(profile_id) => {
                self.connections.open_menu_profile = None;
                let Some(profile) = self.connections.profile(&profile_id).cloned() else {
                    return self.show_toast(false, "That connection no longer exists.");
                };
                self.connections.modal = Some(ConnectionsModal::ConfirmDelete {
                    profile_id,
                    name: profile.name,
                });
                Task::none()
            }
            Message::DeleteConfirmed => {
                if self.connections.deleting_profile.is_some() {
                    return Task::none();
                }
                let Some(ConnectionsModal::ConfirmDelete { profile_id, .. }) =
                    self.connections.modal.clone()
                else {
                    return Task::none();
                };
                self.connections.deleting_profile = Some(profile_id.clone());
                Task::perform(
                    connections::delete_profile(
                        self.store.clone(),
                        self.secrets.clone(),
                        self.pool.clone(),
                        profile_id,
                    ),
                    Message::ProfileDeleted,
                )
            }
            Message::ProfileDeleted(result) => {
                self.connections.deleting_profile = None;
                match result {
                    Ok(profiles) => {
                        self.connections.profiles = profiles;
                        self.connections.modal = None;
                        self.show_toast(true, "Connection deleted.")
                    }
                    Err(error) => {
                        self.show_toast(false, format!("Could not delete connection: {error}"))
                    }
                }
            }
            Message::ModalDismiss => {
                if self.connections.importing || self.connections.deleting_profile.is_some() {
                    return Task::none();
                }
                self.connections.modal = None;
                self.connections.import_error = None;
                Task::none()
            }
            Message::TestSavedProfile(profile_id) => {
                self.connections.open_menu_profile = None;
                if self.connections.testing_saved.is_some() {
                    return Task::none();
                }
                let Some(profile) = self.connections.profile(&profile_id).cloned() else {
                    return self.show_toast(false, "That connection no longer exists.");
                };
                self.connections.testing_saved = Some(profile_id.clone());
                Task::perform(
                    connections::test_saved_profile(
                        self.pool.clone(),
                        self.secrets.clone(),
                        profile,
                    ),
                    move |result| Message::SavedTestFinished {
                        profile_id: profile_id.clone(),
                        result,
                    },
                )
            }
            Message::SavedTestFinished { profile_id, result } => {
                if self.connections.testing_saved.as_deref() == Some(profile_id.as_str()) {
                    self.connections.testing_saved = None;
                }
                let name = self
                    .connections
                    .profile(&profile_id)
                    .map(|profile| profile.name.clone())
                    .unwrap_or_else(|| "Connection".to_string());
                match result {
                    Ok(version) => {
                        self.show_toast(true, format!("{name}: connected · MySQL {version}"))
                    }
                    Err(error) => self.show_toast(false, format!("{name}: {error}")),
                }
            }

            Message::FormField(field, value) => {
                let Some(form) = self.connections.form.as_ref() else {
                    return Task::none();
                };
                if form.saving {
                    return Task::none();
                }
                self.invalidate_form_test();
                if let Some(form) = self.connections.form.as_mut() {
                    form.apply_field(field, value);
                }
                Task::none()
            }
            Message::FormToggleShowPassword => {
                if let Some(form) = self.connections.form.as_mut() {
                    if !form.saving {
                        form.toggle_show_password();
                    }
                }
                Task::none()
            }
            Message::FormToggleClearPassword => {
                let Some(form) = self.connections.form.as_ref() else {
                    return Task::none();
                };
                if form.saving {
                    return Task::none();
                }
                self.invalidate_form_test();
                if let Some(form) = self.connections.form.as_mut() {
                    form.toggle_clear_saved_password();
                }
                Task::none()
            }
            Message::FormBack => {
                if self
                    .connections
                    .form
                    .as_ref()
                    .is_none_or(|form| !form.saving)
                {
                    self.invalidate_form_test();
                    self.connections.form = None;
                }
                Task::none()
            }
            Message::FormSubmit => {
                let Some(form) = self.connections.form.as_mut() else {
                    return Task::none();
                };
                if form.busy() {
                    return Task::none();
                }
                let Some(draft) = form.validate() else {
                    return Task::none();
                };
                form.saving = true;
                form.save_error = None;
                form.test = ConnectionTest::Idle;
                self.invalidate_form_test();
                Task::perform(
                    connections::save_profile(
                        self.store.clone(),
                        self.secrets.clone(),
                        self.pool.clone(),
                        draft,
                    ),
                    Message::ProfileSaved,
                )
            }
            Message::ProfileSaved(result) => {
                let was_edit = self
                    .connections
                    .form
                    .as_ref()
                    .is_some_and(ConnectionForm::is_edit);
                match result {
                    Ok(profiles) => {
                        self.connections.profiles = profiles;
                        self.connections.form = None;
                        self.invalidate_form_test();
                        let message = if was_edit {
                            "Connection updated."
                        } else {
                            "Connection created."
                        };
                        self.show_toast(true, message)
                    }
                    Err(error) => {
                        if let Some(form) = self.connections.form.as_mut() {
                            form.saving = false;
                            form.save_error = Some(error);
                        }
                        Task::none()
                    }
                }
            }
            Message::FormTest => {
                let Some(form) = self.connections.form.as_mut() else {
                    return Task::none();
                };
                if form.busy() {
                    return Task::none();
                }
                let Some(draft) = form.validate_for_test() else {
                    return Task::none();
                };
                form.test = ConnectionTest::Testing;
                form.save_error = None;
                let seq = self.invalidate_form_test();
                Task::perform(
                    connections::test_form(self.pool.clone(), self.secrets.clone(), draft),
                    move |result| Message::FormTestFinished { seq, result },
                )
            }
            Message::FormTestFinished { seq, result } => {
                if seq != self.form_test_seq {
                    return Task::none();
                }
                if let Some(form) = self.connections.form.as_mut() {
                    form.test = match result {
                        Ok(version) => ConnectionTest::Success(version),
                        Err(error) => ConnectionTest::Error(error),
                    };
                }
                Task::none()
            }

            Message::ImportConfirm => {
                if self.connections.importing {
                    return Task::none();
                }
                let Some(ConnectionsModal::LegacyImport { summary }) =
                    self.connections.modal.clone()
                else {
                    return Task::none();
                };
                self.connections.importing = true;
                self.connections.import_error = None;
                Task::perform(
                    connections::import_legacy_async(
                        self.store.clone(),
                        self.secrets.clone(),
                        summary,
                    ),
                    Message::ImportFinished,
                )
            }
            Message::ImportFinished(result) => {
                self.connections.importing = false;
                match result {
                    Ok((profiles, report)) => {
                        self.connections.profiles = profiles;
                        self.connections.modal = None;
                        self.connections.import_error = None;
                        let skipped = if report.skipped > 0 {
                            format!(" ({}) skipped", report.skipped)
                        } else {
                            String::new()
                        };
                        self.show_toast(
                            true,
                            format!(
                                "Imported {}{skipped} legacy connections. Backup: {}",
                                report.imported,
                                report.backup_path.display()
                            ),
                        )
                    }
                    Err(error) => {
                        self.connections.import_error = Some(error);
                        Task::none()
                    }
                }
            }

            Message::OpenConnection(profile_id) => {
                self.connections.open_menu_profile = None;
                let Some(profile) = self.connections.profile(&profile_id).cloned() else {
                    return self.show_toast(false, "That connection no longer exists.");
                };
                self.workspace_session_seq = self.workspace_session_seq.wrapping_add(1);
                let session_id = self.workspace_session_seq;
                self.screen = Screen::Workspace;
                self.workspace = Some(WorkspaceState::new(session_id, profile));
                self.start_workspace_connect()
            }
            Message::BackToConnections => {
                self.connections.open_menu_profile = None;
                let profile_id = self.workspace.take().map(|workspace| workspace.profile.id);
                self.screen = Screen::Connections;
                match profile_id {
                    Some(profile_id) => self.close_profile_pools(profile_id),
                    None => Task::none(),
                }
            }
            Message::WorkspaceConnected {
                session_id,
                profile_id,
                epoch,
                result,
            } => {
                let matches = self.workspace.as_ref().is_some_and(|workspace| {
                    workspace.session_id == session_id
                        && workspace.connection_epoch == epoch
                        && workspace.profile.id == profile_id
                });
                if !matches {
                    // A connect attempt finished after the workspace was
                    // closed/replaced: drop any pool it created unless the
                    // same profile is currently open again.
                    let profile_in_use = self
                        .workspace
                        .as_ref()
                        .is_some_and(|workspace| workspace.profile.id == profile_id);
                    if !profile_in_use && result.is_ok() {
                        return self.close_profile_pools(profile_id);
                    }
                    return Task::none();
                }

                match result {
                    Ok(server_version) => {
                        if let Some(workspace) = self.workspace.as_mut() {
                            workspace.mark_connected(server_version);
                        }
                        let schema = self.start_schema_load();
                        let tables = self.start_open_table_loads();
                        Task::batch(vec![schema, tables])
                    }
                    Err(error) => {
                        if let Some(workspace) = self.workspace.as_mut() {
                            workspace.mark_connect_error(error);
                        }
                        self.close_profile_pools(profile_id)
                    }
                }
            }
            Message::WorkspaceRetry => self.start_workspace_connect(),
            Message::WorkspaceHeartbeat => {
                let Some(workspace) = self.workspace.as_mut() else {
                    return Task::none();
                };
                if !matches!(workspace.status, WorkspaceStatus::Connected(_))
                    || workspace.health.checking
                {
                    return Task::none();
                }
                workspace.health.checking = true;
                workspace.heartbeat_seq = workspace.heartbeat_seq.wrapping_add(1);
                let session_id = workspace.session_id;
                let epoch = workspace.connection_epoch;
                let seq = workspace.heartbeat_seq;
                let profile = workspace.profile.clone();
                Task::perform(
                    workspace::heartbeat(self.pool.clone(), profile),
                    move |alive| Message::WorkspaceHeartbeatFinished {
                        session_id,
                        epoch,
                        seq,
                        alive,
                    },
                )
            }
            Message::WorkspaceHeartbeatFinished {
                session_id,
                epoch,
                seq,
                alive,
            } => {
                let Some(workspace) = self.workspace.as_mut() else {
                    return Task::none();
                };
                if workspace.session_id != session_id
                    || workspace.connection_epoch != epoch
                    || workspace.heartbeat_seq != seq
                {
                    return Task::none();
                }
                let was_alive = workspace.health.alive;
                workspace.health.checking = false;
                workspace.health.alive = alive;
                if !alive && was_alive {
                    workspace.on_connection_lost();
                }
                Task::none()
            }
            Message::WorkspaceSchemaLoaded {
                session_id,
                request_id,
                result,
            } => {
                let Some(workspace) = self.workspace.as_mut() else {
                    return Task::none();
                };
                if workspace.session_id != session_id {
                    return Task::none();
                }
                workspace.apply_schema_result(request_id, result);
                Task::none()
            }
            Message::SchemaRefresh => {
                let can_refresh = self.workspace.as_ref().is_some_and(|workspace| {
                    matches!(workspace.status, WorkspaceStatus::Connected(_))
                });
                if can_refresh {
                    self.start_schema_load()
                } else {
                    Task::none()
                }
            }
            Message::SchemaSearchChanged(value) => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.schema.set_search(value);
                }
                Task::none()
            }
            Message::SchemaSearchClear => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.schema.clear_search();
                }
                Task::none()
            }
            Message::SchemaToggleDatabase(database) => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.schema.toggle_database(&database);
                }
                Task::none()
            }
            Message::OpenTableTab { database, table } => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.open_table_tab(&database, &table);
                }
                self.ensure_active_table_loaded()
            }
            Message::OpenQueryTab => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.open_query_tab();
                }
                Task::none()
            }
            Message::SelectTab(tab_id) => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.select_tab(&tab_id);
                }
                self.ensure_active_table_loaded()
            }
            Message::CloseTab(tab_id) => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.close_tab(&tab_id);
                }
                self.ensure_active_table_loaded()
            }
            Message::CloseActiveTab => {
                let active_id = self
                    .workspace
                    .as_ref()
                    .and_then(|workspace| workspace.active_tab.clone());
                match active_id {
                    Some(tab_id) => {
                        if let Some(workspace) = self.workspace.as_mut() {
                            workspace.close_tab(&tab_id);
                        }
                        self.ensure_active_table_loaded()
                    }
                    None => Task::none(),
                }
            }
            Message::ToggleSidebar => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.toggle_sidebar();
                }
                Task::none()
            }
            Message::ToggleSidebarShortcut => {
                if self.active_query_editor_focused() {
                    Task::none()
                } else {
                    self.update(Message::ToggleSidebar)
                }
            }
            Message::FocusSchemaSearch => {
                if self.active_query_editor_focused() {
                    return Task::none();
                }
                let Some(workspace) = self.workspace.as_mut() else {
                    return Task::none();
                };
                if !workspace.sidebar_visible {
                    workspace.sidebar_visible = true;
                    // Focus after the newly shown input is laid out.
                    return Task::done(Message::FocusSchemaSearchNow);
                }
                operation::focus::<Message>(ui::workspace::SCHEMA_SEARCH_ID)
            }
            Message::FocusSchemaSearchNow => {
                operation::focus::<Message>(ui::workspace::SCHEMA_SEARCH_ID)
            }
            Message::RefreshWorkspace => {
                // Shortcuts stay out of the way while typing SQL; on a query
                // tab with the editor unfocused, refresh re-runs the query.
                if self.active_query_editor_focused() {
                    return Task::none();
                }
                if let Some(tab_id) = self.active_query_tab_id() {
                    let connected = self.workspace.as_ref().is_some_and(|workspace| {
                        matches!(workspace.status, WorkspaceStatus::Connected(_))
                    });
                    let has_sql = self
                        .with_query(&tab_id, |query| !query.editor.content().trim().is_empty())
                        .unwrap_or(false);
                    if connected && has_sql {
                        return self.start_query_run(&tab_id);
                    }
                }
                let action = {
                    let Some(workspace) = self.workspace.as_mut() else {
                        return Task::none();
                    };
                    if let Some(tab) = workspace.active_tab_mut() {
                        tab.invalidate_request();
                    }
                    match workspace.status {
                        WorkspaceStatus::Connected(_) => 1,
                        WorkspaceStatus::Error(_) => 2,
                        WorkspaceStatus::Connecting => 0,
                    }
                };
                match action {
                    1 => {
                        let schema = self.start_schema_load();
                        let table = self.start_open_table_loads();
                        Task::batch(vec![schema, table])
                    }
                    2 => self.start_workspace_connect(),
                    _ => Task::none(),
                }
            }

            Message::Table(table_message) => {
                let Some(tab_id) = self.active_table_tab_id() else {
                    return Task::none();
                };
                self.handle_table_message(&tab_id, table_message)
            }
            Message::TableCopyShortcut => {
                if let Some(tab_id) = self.active_table_tab_id() {
                    let payload = self
                        .with_table(&tab_id, |table| {
                            if !table.can_copy_shortcut() {
                                None
                            } else {
                                table.copy_shortcut_payload()
                            }
                        })
                        .flatten();
                    return self.copy_payload(payload);
                }
                // Query result grid: copy the selected cell (or all rows)
                // only while the SQL editor itself is not focused — while
                // typing, Cmd/Ctrl+C belongs to the editor's own selection.
                if self.active_query_editor_focused() {
                    return Task::none();
                }
                let Some(tab_id) = self.active_query_tab_id() else {
                    return Task::none();
                };
                let payload = self
                    .with_query(&tab_id, |query| query.copy_shortcut_payload())
                    .flatten();
                self.copy_payload(payload)
            }
            Message::TablePageLoaded {
                session_id,
                epoch,
                tab_id,
                request_id,
                result,
            } => {
                let Some(workspace) = self.workspace.as_mut() else {
                    return Task::none();
                };
                if workspace.session_id != session_id
                    || workspace.connection_epoch != epoch
                    || !matches!(workspace.status, WorkspaceStatus::Connected(_))
                {
                    return Task::none();
                }
                let Some(tab) = workspace.tabs.iter_mut().find(|tab| tab.id == tab_id) else {
                    return Task::none();
                };
                let mut focus_edit = false;
                if let Some(table) = tab.table.as_mut() {
                    if table.apply_page_result(request_id, result) {
                        focus_edit = table.inline_edit.is_some();
                    }
                }
                if focus_edit {
                    self.focus_inline_edit(&tab_id)
                } else {
                    Task::none()
                }
            }
            Message::TableFilterDebounce {
                session_id,
                epoch,
                tab_id,
                seq,
            } => {
                let valid = self.workspace.as_ref().is_some_and(|workspace| {
                    workspace.session_id == session_id
                        && workspace.connection_epoch == epoch
                        && workspace
                            .tabs
                            .iter()
                            .find(|tab| tab.id == tab_id)
                            .and_then(|tab| tab.table.as_ref())
                            .is_some_and(|table| table.accepts_debounce(seq))
                });
                if valid {
                    self.start_table_page_load(&tab_id)
                } else {
                    Task::none()
                }
            }
            Message::TableInspectorLoaded {
                session_id,
                epoch,
                tab_id,
                request_id,
                kind,
                result,
            } => {
                let Some(workspace) = self.workspace.as_mut() else {
                    return Task::none();
                };
                if workspace.session_id != session_id || workspace.connection_epoch != epoch {
                    return Task::none();
                }
                let Some(tab) = workspace.tabs.iter_mut().find(|tab| tab.id == tab_id) else {
                    return Task::none();
                };
                if let Some(table) = tab.table.as_mut() {
                    table.apply_inspector_result(request_id, kind, result);
                }
                Task::none()
            }
            Message::TableExportFinished {
                session_id,
                tab_id,
                request_id,
                result,
            } => {
                let Some(workspace) = self.workspace.as_mut() else {
                    return Task::none();
                };
                if workspace.session_id != session_id {
                    return Task::none();
                }
                let Some(tab) = workspace.tabs.iter_mut().find(|tab| tab.id == tab_id) else {
                    return Task::none();
                };
                if let Some(table) = tab.table.as_mut() {
                    table.apply_export_result(request_id, result);
                }
                Task::none()
            }

            Message::TableEditShortcut => {
                if self.screen != Screen::Workspace
                    || self
                        .workspace
                        .as_ref()
                        .is_none_or(|workspace| workspace.ddl_dialog.is_some())
                {
                    return Task::none();
                }
                let Some(tab_id) = self.active_table_tab_id() else {
                    return Task::none();
                };
                let started = self
                    .with_table(&tab_id, |table| {
                        if table.has_any_overlay() || table.loading {
                            false
                        } else {
                            table.edit_selected_cell()
                        }
                    })
                    .unwrap_or(false);
                if started {
                    self.focus_inline_edit(&tab_id)
                } else {
                    Task::none()
                }
            }
            Message::TableTabShortcut { backwards } => {
                if self.screen != Screen::Workspace
                    || self
                        .workspace
                        .as_ref()
                        .is_none_or(|workspace| workspace.ddl_dialog.is_some())
                {
                    return Task::none();
                }
                let Some(tab_id) = self.active_table_tab_id() else {
                    return Task::none();
                };
                let commit = self
                    .with_table(&tab_id, |table| {
                        if table.has_modal() || table.loading {
                            InlineEditCommit::Ignored
                        } else {
                            table.tab_inline_edit(backwards)
                        }
                    })
                    .unwrap_or(InlineEditCommit::Ignored);
                match commit {
                    InlineEditCommit::Started(plan) => self.start_table_mutation(&tab_id, plan),
                    InlineEditCommit::Closed => self.focus_inline_edit(&tab_id),
                    InlineEditCommit::Invalid | InlineEditCommit::Ignored => Task::none(),
                }
            }
            Message::TableMutationFinished {
                session_id,
                epoch,
                tab_id,
                request_id,
                kind,
                result,
            } => {
                let apply = {
                    let Some(workspace) = self.workspace.as_mut() else {
                        return Task::none();
                    };
                    if workspace.session_id != session_id
                        || workspace.connection_epoch != epoch
                        || !matches!(workspace.status, WorkspaceStatus::Connected(_))
                    {
                        return Task::none();
                    }
                    let Some(tab) = workspace.tabs.iter_mut().find(|tab| tab.id == tab_id) else {
                        return Task::none();
                    };
                    tab.table
                        .as_mut()
                        .map(|table| table.apply_mutation_result(request_id, kind, result))
                };
                match apply {
                    Some(MutationApply::Succeeded { message, refetch }) => {
                        let toast = self.show_toast(true, message);
                        if refetch {
                            let reload = self.start_table_page_load(&tab_id);
                            Task::batch(vec![toast, reload])
                        } else {
                            toast
                        }
                    }
                    Some(MutationApply::Failed) | Some(MutationApply::Stale) | None => Task::none(),
                }
            }

            Message::Query(query_message) => {
                let Some(tab_id) = self.active_query_tab_id() else {
                    return Task::none();
                };
                self.handle_query_message(&tab_id, query_message)
            }
            Message::RunQueryShortcut => {
                let Some(tab_id) = self.active_query_tab_id() else {
                    return Task::none();
                };
                let mut tasks = Vec::new();
                if self.query_enter_pending {
                    self.query_enter_pending = false;
                    // The editor inserted a newline for Cmd/Ctrl+Enter; undo
                    // it (backspace at the cursor) before running so the
                    // shortcut leaves the SQL text untouched.
                    if let Some(task) = self.with_query(&tab_id, |query| {
                        query.editor.update(&EditorMessage::Backspace)
                    }) {
                        tasks.push(task.map(|next| Message::Query(QueryMessage::Editor(next))));
                    }
                }
                tasks.push(self.start_query_run(&tab_id));
                Task::batch(tasks)
            }
            Message::QueryRunFinished {
                session_id,
                epoch,
                tab_id,
                request_id,
                result,
            } => {
                let apply = {
                    let Some(workspace) = self.workspace.as_mut() else {
                        return Task::none();
                    };
                    if workspace.session_id != session_id
                        || workspace.connection_epoch != epoch
                        || !matches!(workspace.status, WorkspaceStatus::Connected(_))
                    {
                        return Task::none();
                    }
                    let Some(tab) = workspace.tabs.iter_mut().find(|tab| tab.id == tab_id) else {
                        return Task::none();
                    };
                    tab.query
                        .as_mut()
                        .map(|query| query.apply_result(request_id, result))
                };
                match apply {
                    Some(QueryApply::Succeeded {
                        history_sql,
                        refresh_schema,
                        ..
                    }) => {
                        if let Some(sql) = history_sql {
                            if let Some(workspace) = self.workspace.as_mut() {
                                workspace.record_query_history(sql);
                            }
                        }
                        if refresh_schema {
                            self.start_schema_load()
                        } else {
                            Task::none()
                        }
                    }
                    Some(QueryApply::Failed) | Some(QueryApply::Stale) | None => Task::none(),
                }
            }

            Message::OpenDdlDialog(kind) => {
                let opened = self
                    .workspace
                    .as_mut()
                    .is_some_and(|workspace| workspace.open_ddl_dialog(kind));
                if opened {
                    operation::focus::<Message>(ui::workspace::DDL_NAME_ID)
                } else {
                    Task::none()
                }
            }
            Message::DdlNameChanged(value) => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.update_ddl_name(value);
                }
                Task::none()
            }
            Message::DdlToggleDuplicateData => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.toggle_ddl_duplicate_data();
                }
                Task::none()
            }
            Message::DdlToggleDisableFk => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.toggle_ddl_disable_fk();
                }
                Task::none()
            }
            Message::DdlSubmit => {
                let plan = self
                    .workspace
                    .as_mut()
                    .and_then(|workspace| workspace.submit_ddl());
                match plan {
                    Some(plan) => self.start_ddl_task(plan.request_id, plan.request),
                    None => Task::none(),
                }
            }
            Message::DdlClose => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.close_ddl_dialog();
                }
                Task::none()
            }
            Message::DdlFinished {
                session_id,
                epoch,
                request_id,
                result,
            } => {
                let apply = {
                    let Some(workspace) = self.workspace.as_mut() else {
                        return Task::none();
                    };
                    if workspace.session_id != session_id
                        || workspace.connection_epoch != epoch
                        || !matches!(workspace.status, WorkspaceStatus::Connected(_))
                    {
                        return Task::none();
                    }
                    workspace.apply_ddl_result(request_id, result)
                };
                match apply {
                    DdlApply::Succeeded(success) => {
                        let toast = self.show_toast(true, success.message);
                        let schema = self.start_schema_load();
                        let mut tasks = vec![toast, schema];
                        if let Some(database) = success.close_pool_database {
                            tasks.push(self.close_database_pool(database));
                        }
                        if success.reload_tables {
                            tasks.push(self.start_open_table_loads());
                        } else {
                            let ensure = self.ensure_active_table_loaded();
                            tasks.push(ensure);
                        }
                        Task::batch(tasks)
                    }
                    DdlApply::Failed | DdlApply::Stale => Task::none(),
                }
            }

            Message::DismissToast(id) => {
                if self.toast.as_ref().is_some_and(|toast| toast.id == id) {
                    self.toast = None;
                }
                Task::none()
            }
            Message::Escape => {
                if self.show_about {
                    self.show_about = false;
                    return Task::none();
                }
                if self.menu_open.is_some() {
                    self.menu_open = None;
                    return Task::none();
                }
                if self.connections.form.is_some() {
                    return self.update(Message::FormBack);
                }
                if self.connections.modal.is_some() {
                    return self.update(Message::ModalDismiss);
                }
                if let Some(workspace) = self.workspace.as_mut() {
                    if workspace.ddl_dialog.is_some() && workspace.close_ddl_dialog() {
                        return Task::none();
                    }
                    if let Some(tab) = workspace.active_tab_mut() {
                        if let Some(table) = tab.table.as_mut() {
                            if table.dismiss_modal() {
                                return Task::none();
                            }
                        }
                        if let Some(query) = tab.query.as_mut() {
                            if query.dismiss_history() {
                                return Task::none();
                            }
                        }
                    }
                }
                Task::none()
            }
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        if !FIRST_VIEW_LOGGED.swap(true, AtomicOrdering::Relaxed) {
            if let Some(start) = PROCESS_START.get() {
                tracing::info!(
                    "first view constructed at {:.1} ms",
                    start.elapsed().as_secs_f64() * 1000.0
                );
            }
        }

        let base: Element<'_, Message> = match self.screen {
            Screen::Connections => ui::connections::view(&self.connections, &self.theme),
            Screen::Workspace => match &self.workspace {
                Some(workspace) => ui::workspace::view(workspace),
                None => container(Space::new().width(Fill).height(Fill))
                    .style(theme::app_background)
                    .into(),
            },
        };

        // In-window menu bar (Phase 7, D9) sits above every screen, except
        // where the native menu replaced it (macOS, Stage 2/D25).
        let with_bar: Element<'_, Message> = if ui::native_menu::ENABLED {
            base
        } else {
            iced::widget::column![ui::menu::menu_bar(self.menu_open), base,]
                .width(Fill)
                .height(Fill)
                .into()
        };

        let mut layers: Vec<Element<'_, Message>> = vec![with_bar];

        if let Some(kind) = self.menu_open {
            let dropdown = container(
                row![
                    Space::new().width(ui::menu::dropdown_offset(kind)),
                    ui::menu::menu_dropdown(kind),
                ]
                .align_y(Alignment::Start),
            )
            .width(Fill)
            .height(Fill)
            .align_y(Alignment::Start)
            .padding([ui::menu::BAR_HEIGHT + 2.0, 0.0]);
            layers.push(dropdown.into());
        }

        // Open connection-card menu (Stage 4): window-level overlay
        // anchored to its card, so opening it never resizes the card.
        if matches!(self.screen, Screen::Connections) {
            let top_inset = if ui::native_menu::ENABLED {
                0.0
            } else {
                ui::menu::BAR_HEIGHT
            };
            if let Some((x, y)) = ui::connections::card_menu_position(
                &self.connections,
                self.settings.window.width,
                self.settings.window.height,
                top_inset,
            ) {
                layers.push(
                    container(ui::connections::card_menu_panel(&self.connections))
                        .width(Fill)
                        .height(Fill)
                        .padding(iced::Padding::new(0.0).top(y).left(x))
                        .into(),
                );
            }
        }

        if self.show_about {
            layers.push(ui::menu::about_dialog());
        }

        if let Some(toast) = &self.toast {
            layers.push(toast_overlay(toast));
        }

        stack(layers).width(Fill).height(Fill).into()
    }
}

fn toast_overlay<'a>(toast: &'a Toast) -> Element<'a, Message> {
    let dot_color = if toast.success {
        theme::MOSS_GREEN
    } else {
        theme::TERRACOTTA
    };
    let card = container(
        row![
            text("●").size(8.0).color(dot_color),
            text(toast.message.as_str())
                .font(theme::SANS)
                .size(12.5)
                .color(theme::SUMI_INK),
            text("×")
                .font(theme::MONO_MEDIUM)
                .size(12.0)
                .color(theme::WOOD_ASH),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([10, 14])
    .max_width(560)
    .style(theme::toast_style(toast.success));

    let dismiss_id = toast.id;
    let interactive = iced::widget::mouse_area(card)
        .on_press(Message::DismissToast(dismiss_id))
        .interaction(iced::mouse::Interaction::Pointer);

    container(interactive)
        .width(Fill)
        .height(Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::End)
        .padding(16)
        .into()
}

fn app_event(
    event: event::Event,
    status: event::Status,
    window_id: iced::window::Id,
) -> Option<Message> {
    match event {
        event::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            if matches!(
                key.as_ref(),
                keyboard::Key::Named(keyboard::key::Named::Escape)
            ) {
                return Some(Message::Escape);
            }
            // Cmd/Ctrl+Enter runs the active query even though the focused
            // code editor also consumes the key as a plain Enter; the
            // RunQueryShortcut handler undoes the inserted newline.
            if matches!(
                key.as_ref(),
                keyboard::Key::Named(keyboard::key::Named::Enter)
            ) && (modifiers.command() || modifiers.control())
            {
                return Some(Message::RunQueryShortcut);
            }
            if status == event::Status::Ignored {
                if matches!(
                    key.as_ref(),
                    keyboard::Key::Named(keyboard::key::Named::Enter)
                ) {
                    return Some(Message::TableEditShortcut);
                }
                if matches!(
                    key.as_ref(),
                    keyboard::Key::Named(keyboard::key::Named::Tab)
                ) && !modifiers.command()
                    && !modifiers.control()
                    && !modifiers.logo()
                    && !modifiers.alt()
                {
                    return Some(Message::TableTabShortcut {
                        backwards: modifiers.shift(),
                    });
                }
                shortcut_message(&key, modifiers)
            } else {
                None
            }
        }
        event::Event::Window(iced::window::Event::Opened { .. }) => {
            Some(Message::WindowOpened(window_id))
        }
        event::Event::Window(iced::window::Event::Resized(size)) => {
            Some(Message::WindowResized(size))
        }
        event::Event::Window(iced::window::Event::RedrawRequested(instant)) => {
            if FIRST_REDRAW_SEEN.swap(true, AtomicOrdering::Relaxed) {
                None
            } else {
                Some(Message::FirstFrame(instant))
            }
        }
        _ => None,
    }
}

fn shortcut_message(key: &keyboard::Key, modifiers: keyboard::Modifiers) -> Option<Message> {
    let keyboard::Key::Character(character) = key.as_ref() else {
        return None;
    };

    if character == "/"
        && !modifiers.command()
        && !modifiers.control()
        && !modifiers.logo()
        && !modifiers.alt()
    {
        return Some(Message::FocusSchemaSearch);
    }

    let primary = modifiers.command() || modifiers.control() || modifiers.logo();
    if primary && !modifiers.alt() && !modifiers.shift() {
        // Where the native menu owns this letter (macOS, Stage 2), its
        // accelerator is handled by the menu system and never reaches us;
        // skip it here so there is exactly one binding. Copy ('c') is
        // deliberately not menu-owned and stays handled below.
        if ui::native_menu::ENABLED
            && character
                .chars()
                .next()
                .is_some_and(ui::native_menu::owns_primary_shortcut)
        {
            return None;
        }
        if character.eq_ignore_ascii_case("f") {
            return Some(Message::FocusSchemaSearch);
        }
        if character.eq_ignore_ascii_case("b") {
            return Some(Message::ToggleSidebarShortcut);
        }
        if character.eq_ignore_ascii_case("r") {
            return Some(Message::RefreshWorkspace);
        }
        if character.eq_ignore_ascii_case("c") {
            return Some(Message::TableCopyShortcut);
        }
        if character.eq_ignore_ascii_case("t") {
            return Some(Message::OpenQueryTab);
        }
        if character.eq_ignore_ascii_case("w") {
            return Some(Message::CloseActiveTab);
        }
        if character.eq_ignore_ascii_case("q") {
            return Some(Message::Quit);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::shortcut_message;
    use crate::app::Message;
    use iced::keyboard::{Key, Modifiers};

    fn primary(character: &'static str) -> Option<Message> {
        shortcut_message(&Key::Character(character.into()), Modifiers::COMMAND)
    }

    #[test]
    fn copy_shortcut_stays_with_iced_everywhere() {
        // Not owned by the native menu: focused text inputs/editor keep
        // their own Cmd/Ctrl+C, the rest falls through to table copy.
        assert!(matches!(primary("c"), Some(Message::TableCopyShortcut)));
    }

    #[test]
    fn plain_slash_focuses_schema_search() {
        assert!(matches!(
            shortcut_message(&Key::Character("/".into()), Modifiers::NONE),
            Some(Message::FocusSchemaSearch)
        ));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn native_menu_owns_global_shortcuts_on_macos() {
        for key in ["t", "w", "r", "f", "b", "q"] {
            assert!(primary(key).is_none(), "native menu owns Cmd+{key}");
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn iced_owns_global_shortcuts_without_native_menu() {
        assert!(matches!(primary("t"), Some(Message::OpenQueryTab)));
        assert!(matches!(primary("w"), Some(Message::CloseActiveTab)));
        assert!(matches!(primary("r"), Some(Message::RefreshWorkspace)));
        assert!(matches!(primary("f"), Some(Message::FocusSchemaSearch)));
        assert!(matches!(primary("b"), Some(Message::ToggleSidebarShortcut)));
        assert!(matches!(primary("q"), Some(Message::Quit)));
    }
}
