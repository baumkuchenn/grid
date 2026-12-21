use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use grid_core::{
    default_legacy_path, ConnectionProfile, KeyringStore, LegacyImportReport, PoolManager,
    ProfileStore, SchemaOverview, SecretStore,
};
use iced::widget::{container, operation, row, stack, text, Space};
use iced::{event, keyboard, time, Alignment, Element, Fill, Subscription, Task, Theme};

use crate::state::connections::{
    self, ConnectionForm, ConnectionTest, ConnectionsModal, ConnectionsState, FormField,
    InitialLoad,
};
use crate::state::workspace::{self, WorkspaceState, WorkspaceStatus};
use crate::theme;
use crate::ui;

/// Recorded at the very start of `main` for cold-start measurements.
pub static PROCESS_START: OnceLock<Instant> = OnceLock::new();
static FIRST_VIEW_LOGGED: AtomicBool = AtomicBool::new(false);
static FIRST_REDRAW_SEEN: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Connections,
    Workspace,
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
    ToggleSidebar,
    FocusSchemaSearch,
    RefreshWorkspace,

    // Toast / keyboard
    DismissToast(u64),
    Escape,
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
    first_frame_ms: Option<f64>,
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
            first_frame_ms: None,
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
        let mut subscriptions = vec![event::listen_raw(app_event)];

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

    /// Invalidate any in-flight form test (form closed, replaced, or edited).
    fn invalidate_form_test(&mut self) -> u64 {
        self.form_test_seq = self.form_test_seq.wrapping_add(1);
        self.form_test_seq
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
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
                Task::none()
            }
            Message::ClearSearch => {
                self.connections.search.clear();
                Task::none()
            }
            Message::AddConnection => {
                if self.connections.form.is_some() {
                    return Task::none();
                }
                self.invalidate_form_test();
                self.connections.form = Some(ConnectionForm::new());
                operation::focus::<Message>(ui::connections::FORM_NAME_ID)
            }
            Message::EditConnection(profile_id) => {
                let Some(profile) = self.connections.profile(&profile_id).cloned() else {
                    return self.show_toast(false, "That connection no longer exists.");
                };
                self.invalidate_form_test();
                self.connections.form = Some(ConnectionForm::edit(&profile));
                operation::focus::<Message>(ui::connections::FORM_NAME_ID)
            }
            Message::DeleteRequested(profile_id) => {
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
                        self.start_schema_load()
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
                workspace.health.checking = false;
                workspace.health.alive = alive;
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
                Task::none()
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
                Task::none()
            }
            Message::CloseTab(tab_id) => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.close_tab(&tab_id);
                }
                Task::none()
            }
            Message::ToggleSidebar => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.toggle_sidebar();
                }
                Task::none()
            }
            Message::FocusSchemaSearch => {
                let Some(workspace) = self.workspace.as_mut() else {
                    return Task::none();
                };
                if !workspace.sidebar_visible {
                    workspace.sidebar_visible = true;
                    // Focus after the newly shown input is laid out.
                    return Task::done(Message::FocusSchemaSearch);
                }
                operation::focus::<Message>(ui::workspace::SCHEMA_SEARCH_ID)
            }
            Message::RefreshWorkspace => {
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
                    1 => self.start_schema_load(),
                    2 => self.start_workspace_connect(),
                    _ => Task::none(),
                }
            }

            Message::DismissToast(id) => {
                if self.toast.as_ref().is_some_and(|toast| toast.id == id) {
                    self.toast = None;
                }
                Task::none()
            }
            Message::Escape => {
                if self.connections.form.is_some() {
                    return self.update(Message::FormBack);
                }
                if self.connections.modal.is_some() {
                    return self.update(Message::ModalDismiss);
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
            Screen::Connections => ui::connections::view(&self.connections),
            Screen::Workspace => match &self.workspace {
                Some(workspace) => ui::workspace::view(workspace),
                None => container(Space::new().width(Fill).height(Fill))
                    .style(theme::app_background)
                    .into(),
            },
        };

        match &self.toast {
            Some(toast) => stack![base, toast_overlay(toast)]
                .width(Fill)
                .height(Fill)
                .into(),
            None => base,
        }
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
    _window: iced::window::Id,
) -> Option<Message> {
    match event {
        event::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            if matches!(
                key.as_ref(),
                keyboard::Key::Named(keyboard::key::Named::Escape)
            ) {
                return Some(Message::Escape);
            }
            if status == event::Status::Ignored {
                shortcut_message(&key, modifiers)
            } else {
                None
            }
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
        if character.eq_ignore_ascii_case("f") {
            return Some(Message::FocusSchemaSearch);
        }
        if character.eq_ignore_ascii_case("b") {
            return Some(Message::ToggleSidebar);
        }
        if character.eq_ignore_ascii_case("r") {
            return Some(Message::RefreshWorkspace);
        }
    }

    None
}
