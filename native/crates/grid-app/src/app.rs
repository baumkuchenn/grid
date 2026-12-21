use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use grid_core::{CellValue, ColumnMeta, ConnectionProfile, PoolManager, QueryResult};
use iced::widget::scrollable::AbsoluteOffset;
use iced::widget::{button, column, container, row, text, Space};
use iced::{event, keyboard, Alignment, Element, Fill, Length, Padding, Subscription, Task, Theme};
use iced_code_editor::{CodeEditor, Message as EditorMessage};

use crate::theme;
use crate::ui::table::{self, TableMessage, TableState, TableTarget};

/// Recorded at the very start of `main` for cold-start measurements.
pub static PROCESS_START: OnceLock<Instant> = OnceLock::new();
static FIRST_VIEW_LOGGED: AtomicBool = AtomicBool::new(false);
static FIRST_REDRAW_SEEN: AtomicBool = AtomicBool::new(false);

const DEFAULT_SQL: &str = "-- Cmd/Ctrl+Enter to run the query\n\
SELECT\n\
    id,\n\
    order_no,\n\
    customer,\n\
    status,\n\
    items,\n\
    total,\n\
    created_at,\n\
    notes\n\
FROM orders\n\
WHERE total >= 100\n\
ORDER BY created_at DESC\n\
LIMIT 50;\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Table,
    Query,
}

#[derive(Debug, Clone)]
pub struct BootData {
    pub version: Option<String>,
    pub result: Result<QueryResult, String>,
}

#[derive(Clone)]
pub enum Message {
    BootLoaded(BootData),
    Editor(EditorMessage),
    FirstFrame(Instant),
    QueryFinished(Result<QueryResult, String>),
    Refresh,
    RunClicked,
    RunShortcut,
    SelectTab(Tab),
    TableQuery(TableMessage),
    TableSample(TableMessage),
}

impl std::fmt::Debug for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Message::BootLoaded(_) => f.write_str("BootLoaded"),
            Message::Editor(_) => f.write_str("Editor"),
            Message::FirstFrame(_) => f.write_str("FirstFrame"),
            Message::QueryFinished(_) => f.write_str("QueryFinished"),
            Message::Refresh => f.write_str("Refresh"),
            Message::RunClicked => f.write_str("RunClicked"),
            Message::RunShortcut => f.write_str("RunShortcut"),
            Message::SelectTab(tab) => write!(f, "SelectTab({tab:?})"),
            Message::TableQuery(_) => f.write_str("TableQuery"),
            Message::TableSample(_) => f.write_str("TableSample"),
        }
    }
}

pub struct GridApp {
    theme: Theme,
    active_tab: Tab,
    editor: CodeEditor,
    editor_enter_pending: bool,

    sample: QueryResult,
    sample_state: TableState,

    query_result: Option<QueryResult>,
    query_error: Option<String>,
    query_running: bool,
    query_state: Option<TableState>,

    pool: Arc<PoolManager>,
    profile: ConnectionProfile,
    password: Option<String>,
    database: String,
    server_version: Option<String>,

    first_frame_ms: Option<f64>,
}

impl GridApp {
    pub fn new() -> (Self, Task<Message>) {
        let (profile, database, password) = spike_config();
        let pool = Arc::new(PoolManager::new());

        let app_theme = theme::muji();
        let mut editor = CodeEditor::new(DEFAULT_SQL, "sql");
        editor.set_theme(theme::editor_style(&app_theme));
        editor.set_font(theme::MONO);
        editor.set_font_size(13.0, true);
        editor.set_show_whitespace(false);
        editor.set_show_indent_guides(false);
        editor.set_show_color_previews(false);
        editor.set_sticky_scroll_enabled(false);
        editor.set_minimap_enabled(false);
        editor.set_wrap_enabled(false);

        let sample = sample_result();
        let sample_state = TableState::new(TableTarget::Sample, &sample.columns);

        let active_tab = match std::env::var("GRID_SPIKE_TAB").as_deref() {
            Ok("query") => Tab::Query,
            _ => Tab::Table,
        };

        let app = Self {
            theme: app_theme,
            active_tab,
            editor,
            editor_enter_pending: false,

            sample,
            sample_state,

            query_result: None,
            query_error: None,
            query_running: true,
            query_state: None,

            pool: pool.clone(),
            profile: profile.clone(),
            password: password.clone(),
            database: database.clone(),
            server_version: None,
            first_frame_ms: None,
        };

        let task = Task::perform(
            boot_query(pool, profile, password, database, DEFAULT_SQL.to_string()),
            Message::BootLoaded,
        );

        (app, task)
    }

    pub fn theme(&self) -> Theme {
        self.theme.clone()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        event::listen_raw(|event, _status, _window| match event {
            event::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                if matches!(key, keyboard::Key::Named(keyboard::key::Named::Enter))
                    && (modifiers.command() || modifiers.control()) =>
            {
                Some(Message::RunShortcut)
            }
            event::Event::Window(iced::window::Event::RedrawRequested(instant)) => {
                if FIRST_REDRAW_SEEN.swap(true, AtomicOrdering::Relaxed) {
                    None
                } else {
                    Some(Message::FirstFrame(instant))
                }
            }
            _ => None,
        })
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match &message {
            Message::Editor(EditorMessage::Enter) | Message::RunShortcut => {}
            _ => self.editor_enter_pending = false,
        }

        match message {
            Message::BootLoaded(data) => {
                self.server_version = data.version;
                // Fonts are registered by iced after `GridApp::new`, so re-measure
                // the editor now that the bundled JetBrains Mono is loaded.
                self.editor.set_font(theme::MONO);
                self.editor.set_font_size(13.0, true);
                self.query_running = false;
                match &data.result {
                    Ok(result) => tracing::info!(
                        "boot query returned {} rows across {} columns in {:.1} ms",
                        result.rows.len(),
                        result.columns.len(),
                        result.elapsed.as_secs_f64() * 1000.0
                    ),
                    Err(error) => tracing::warn!("boot query failed: {error}"),
                }
                self.apply_query_result(data.result);
                Task::none()
            }
            Message::Editor(editor_message) => {
                if matches!(editor_message, EditorMessage::Enter) {
                    self.editor_enter_pending = true;
                }
                self.editor.update(&editor_message).map(Message::Editor)
            }
            Message::FirstFrame(instant) => {
                if let Some(start) = PROCESS_START.get() {
                    let ms = instant.saturating_duration_since(*start).as_secs_f64() * 1000.0;
                    self.first_frame_ms = Some(ms);
                    tracing::info!("first frame presented at {ms:.1} ms");
                }
                Task::none()
            }
            Message::QueryFinished(result) => {
                self.query_running = false;
                match &result {
                    Ok(result) => tracing::info!(
                        "query returned {} rows across {} columns in {:.1} ms",
                        result.rows.len(),
                        result.columns.len(),
                        result.elapsed.as_secs_f64() * 1000.0
                    ),
                    Err(error) => tracing::warn!("query failed: {error}"),
                }
                self.apply_query_result(result);
                Task::none()
            }
            Message::Refresh => match self.active_tab {
                Tab::Query => self.start_query(),
                Tab::Table => Task::none(),
            },
            Message::RunClicked => self.start_query(),
            Message::RunShortcut => {
                let mut tasks = Vec::new();
                if self.editor_enter_pending {
                    self.editor_enter_pending = false;
                    // The editor already inserted the newline from the Enter key;
                    // undo it before running so the shortcut leaves the buffer
                    // untouched.
                    tasks.push(
                        self.editor
                            .update(&EditorMessage::Backspace)
                            .map(Message::Editor),
                    );
                }
                tasks.push(self.start_query());
                Task::batch(tasks)
            }
            Message::SelectTab(tab) => {
                self.active_tab = tab;
                Task::none()
            }
            Message::TableSample(message) => {
                handle_table_message(&mut self.sample_state, &mut self.sample, message)
            }
            Message::TableQuery(message) => match (&mut self.query_state, &mut self.query_result) {
                (Some(state), Some(result)) => handle_table_message(state, result, message),
                _ => Task::none(),
            },
        }
    }

    fn start_query(&mut self) -> Task<Message> {
        let sql = self.editor.content();
        if sql.trim().is_empty() {
            self.query_error = Some("Nothing to run — the editor is empty.".to_string());
            return Task::none();
        }

        self.query_running = true;
        self.query_error = None;

        Task::perform(
            run_query_async(
                self.pool.clone(),
                self.profile.clone(),
                self.password.clone(),
                self.database.clone(),
                sql,
            ),
            Message::QueryFinished,
        )
    }

    fn apply_query_result(&mut self, result: Result<QueryResult, String>) {
        match result {
            Ok(result) => {
                self.query_error = None;
                match &mut self.query_state {
                    Some(state) => state.resize_to(&result.columns),
                    None => {
                        self.query_state =
                            Some(TableState::new(TableTarget::Query, &result.columns))
                    }
                }
                self.query_result = Some(result);
            }
            Err(error) => {
                self.query_error = Some(error);
                self.query_result = None;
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

        let layout = column![
            self.top_bar(),
            hline(),
            row![self.sidebar(), vline(), self.main_area()].height(Fill),
            hline(),
            self.status_bar(),
        ]
        .width(Fill)
        .height(Fill);

        container(layout)
            .width(Fill)
            .height(Fill)
            .style(theme::app_background)
            .into()
    }

    fn top_bar(&self) -> Element<'_, Message> {
        let connected = self.query_error.is_none();
        let dot_color = if connected {
            theme::MOSS_GREEN
        } else {
            theme::TERRACOTTA
        };

        let connection_label = format!(
            "{}:{} · {}",
            self.profile.host, self.profile.port, self.database
        );

        container(
            row![
                text("GRID")
                    .font(theme::MONO_BOLD)
                    .size(13.0)
                    .color(theme::SUMI_INK),
                container(
                    text("MYSQL")
                        .font(theme::MONO_MEDIUM)
                        .size(8.5)
                        .color(theme::WOOD_ASH)
                )
                .padding([2, 6])
                .style(theme::badge),
                Space::new().width(Length::Fill),
                text("●").size(8.0).color(dot_color),
                text(connection_label)
                    .font(theme::MONO)
                    .size(10.0)
                    .color(theme::WOOD_ASH),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([0, 16])
        .height(44)
        .width(Fill)
        .style(theme::app_background)
        .into()
    }

    fn sidebar(&self) -> Element<'_, Message> {
        let table_selected = self.active_tab == Tab::Table;
        let query_selected = self.active_tab == Tab::Query;

        let items = column![
            section_label("DATABASES"),
            sidebar_header("grid_spike", true),
            sidebar_item(
                "orders",
                true,
                table_selected,
                Message::SelectTab(Tab::Table),
            ),
            sidebar_header("mysql", false),
            sidebar_header("sys", false),
            Space::new().height(Length::Fixed(18.0)),
            section_label("QUERIES"),
            sidebar_item(
                "query.sql",
                true,
                query_selected,
                Message::SelectTab(Tab::Query),
            ),
        ]
        .spacing(1);

        container(items)
            .padding([10, 8])
            .width(220)
            .height(Fill)
            .style(theme::sidebar_background)
            .into()
    }

    fn main_area(&self) -> Element<'_, Message> {
        let body: Element<'_, Message> = match self.active_tab {
            Tab::Table => self.table_body(),
            Tab::Query => self.query_body(),
        };

        column![self.tab_strip(), self.toolbar(), body]
            .width(Fill)
            .height(Fill)
            .into()
    }

    fn tab_strip(&self) -> Element<'_, Message> {
        container(
            row![
                self.tab_button("TABLE", "orders", Tab::Table),
                self.tab_button("SQL", "query.sql", Tab::Query),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([0, 8])
        .height(38)
        .width(Fill)
        .align_y(Alignment::Center)
        .style(|_| container::Style {
            background: Some(theme::KRAFT_SAND.into()),
            ..Default::default()
        })
        .into()
    }

    fn tab_button(
        &self,
        kind: &'static str,
        label: &'static str,
        tab: Tab,
    ) -> Element<'_, Message> {
        let active = self.active_tab == tab;
        let kind_color = if active {
            theme::MUJI_RED
        } else {
            theme::WOOD_ASH
        };
        let label_color = if active {
            theme::SUMI_INK
        } else {
            theme::WOOD_ASH
        };

        button(
            row![
                text(kind)
                    .font(theme::MONO_MEDIUM)
                    .size(8.5)
                    .color(kind_color),
                text(label)
                    .font(if active {
                        theme::SANS_SEMIBOLD
                    } else {
                        theme::SANS
                    })
                    .size(12.0)
                    .color(label_color),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::SelectTab(tab))
        .style(move |theme, status| theme::tab_button(theme, status, active))
        .padding([6, 12])
        .into()
    }

    fn toolbar(&self) -> Element<'_, Message> {
        let content: Element<'_, Message> = match self.active_tab {
            Tab::Table => row![
                text("orders")
                    .font(theme::SANS_SEMIBOLD)
                    .size(14.0)
                    .color(theme::SUMI_INK),
                text(format!(
                    "{} COLUMNS · {} ROWS",
                    self.sample.columns.len(),
                    self.sample.rows.len()
                ))
                .font(theme::MONO)
                .size(9.5)
                .color(theme::WOOD_ASH),
                Space::new().width(Length::Fill),
                button(
                    text("REFRESH")
                        .font(theme::MONO_MEDIUM)
                        .size(9.5)
                        .color(theme::WOOD_ASH)
                )
                .on_press(Message::Refresh)
                .style(theme::ghost_button)
                .padding([5, 10]),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into(),

            Tab::Query => {
                let run_label = if self.query_running {
                    "RUNNING…".to_string()
                } else if cfg!(target_os = "macos") {
                    "RUN  ⌘↵".to_string()
                } else {
                    "RUN  CTRL+↵".to_string()
                };
                let run_button = button(
                    text(run_label)
                        .font(theme::MONO_MEDIUM)
                        .size(9.5)
                        .color(theme::WHITE),
                )
                .on_press_maybe((!self.query_running).then_some(Message::RunClicked))
                .style(theme::primary_button)
                .padding([6, 12]);

                row![
                    text("query.sql")
                        .font(theme::SANS_SEMIBOLD)
                        .size(14.0)
                        .color(theme::SUMI_INK),
                    text("SQL")
                        .font(theme::MONO)
                        .size(9.5)
                        .color(theme::WOOD_ASH),
                    Space::new().width(Length::Fill),
                    run_button,
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
            }
        };

        container(content)
            .padding([10, 16])
            .width(Fill)
            .style(theme::app_background)
            .into()
    }

    fn table_body(&self) -> Element<'_, Message> {
        let grid = table::view(&self.sample, &self.sample_state);

        let card = container(column![
            container(grid).width(Fill).height(Fill).padding([2, 2]),
            hline(),
            pagination_bar(self.sample.rows.len()),
        ])
        .width(Fill)
        .height(Fill)
        .clip(true)
        .style(theme::card);

        container(card)
            .padding(Padding::new(0.0).right(16.0).bottom(16.0).left(16.0))
            .width(Fill)
            .height(Fill)
            .into()
    }

    fn query_body(&self) -> Element<'_, Message> {
        let editor = container(self.editor.view().map(Message::Editor))
            .width(Fill)
            .height(Length::Fixed(188.0))
            .clip(true)
            .style(theme::card);

        let results: Element<'_, Message> = if let Some(error) = &self.query_error {
            container(
                column![
                    text("QUERY FAILED")
                        .font(theme::MONO_MEDIUM)
                        .size(9.5)
                        .color(theme::TERRACOTTA),
                    text(error.as_str())
                        .font(theme::MONO)
                        .size(11.0)
                        .color(theme::SUMI_INK),
                ]
                .spacing(8)
                .max_width(680),
            )
            .padding(20)
            .width(Fill)
            .height(Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(theme::error_card)
            .into()
        } else if let (Some(result), Some(state)) = (&self.query_result, &self.query_state) {
            if result.columns.is_empty() {
                empty_state(
                    if self.query_running {
                        "RUNNING…"
                    } else {
                        "QUERY OK"
                    },
                    "The statement returned no result set.",
                )
            } else {
                let grid = table::view(result, state);
                let title = if self.query_running {
                    "RUNNING…".to_string()
                } else {
                    format!(
                        "{} ROWS · {:.1} MS",
                        result.rows.len(),
                        result.elapsed.as_secs_f64() * 1000.0
                    )
                };
                let card = container(column![
                    container(grid).width(Fill).height(Fill).padding([2, 2]),
                    hline(),
                    container(
                        row![
                            text(title)
                                .font(theme::MONO)
                                .size(9.5)
                                .color(theme::WOOD_ASH),
                            Space::new().width(Length::Fill),
                            text("READ ONLY")
                                .font(theme::MONO)
                                .size(9.5)
                                .color(theme::WOOD_ASH),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .padding([0, 12])
                    .height(32)
                    .align_y(Alignment::Center),
                ])
                .width(Fill)
                .height(Fill)
                .clip(true)
                .style(theme::card);

                container(card).width(Fill).height(Fill).into()
            }
        } else if self.query_running {
            empty_state("RUNNING…", "Waiting for MySQL to answer.")
        } else {
            empty_state(
                "NO RESULT YET",
                if cfg!(target_os = "macos") {
                    "Press ⌘↵ in the editor to run the query."
                } else {
                    "Press Ctrl+Enter in the editor to run the query."
                },
            )
        };

        let body = column![editor, Space::new().height(Length::Fixed(12.0)), results]
            .width(Fill)
            .height(Fill);

        container(body)
            .padding(Padding::new(0.0).right(16.0).bottom(16.0).left(16.0))
            .width(Fill)
            .height(Fill)
            .into()
    }

    fn status_bar(&self) -> Element<'_, Message> {
        let left = format!(
            "MySQL {} · {}",
            self.server_version.as_deref().unwrap_or("—"),
            self.database
        );

        let right = match self.active_tab {
            Tab::Table => format!(
                "{} rows · {} columns · 50 per page",
                self.sample.rows.len(),
                self.sample.columns.len()
            ),
            Tab::Query => {
                if self.query_error.is_some() {
                    "query error".to_string()
                } else if let Some(result) = &self.query_result {
                    format!(
                        "{} rows · {:.1} ms",
                        result.rows.len(),
                        result.elapsed.as_secs_f64() * 1000.0
                    )
                } else if self.query_running {
                    "running…".to_string()
                } else {
                    "idle".to_string()
                }
            }
        };

        let frame = self
            .first_frame_ms
            .map(|ms| format!(" · first frame {ms:.0} ms"))
            .unwrap_or_default();

        container(
            row![
                text(left)
                    .font(theme::MONO)
                    .size(9.5)
                    .color(theme::WOOD_ASH),
                Space::new().width(Length::Fill),
                text(format!("{right}{frame}"))
                    .font(theme::MONO)
                    .size(9.5)
                    .color(theme::WOOD_ASH),
            ]
            .align_y(Alignment::Center),
        )
        .padding([0, 12])
        .height(24)
        .width(Fill)
        .align_y(Alignment::Center)
        .style(theme::app_background)
        .into()
    }
}

fn hline() -> Element<'static, Message> {
    container(Space::new().width(Length::Fill).height(Length::Fixed(0.5)))
        .width(Fill)
        .height(Length::Fixed(0.5))
        .style(theme::hairline_fill)
        .into()
}

fn vline() -> Element<'static, Message> {
    container(Space::new().width(Length::Fixed(0.5)).height(Fill))
        .width(Length::Fixed(0.5))
        .height(Fill)
        .style(theme::hairline_fill)
        .into()
}

fn section_label(label: &'static str) -> Element<'static, Message> {
    container(
        text(label)
            .font(theme::MONO_MEDIUM)
            .size(9.0)
            .color(theme::WOOD_ASH),
    )
    .padding(Padding::new(8.0).right(8.0).bottom(4.0).left(10.0))
    .width(Fill)
    .into()
}

fn sidebar_header(label: &'static str, expanded: bool) -> Element<'static, Message> {
    container(
        row![
            text(if expanded { "▾" } else { "▸" })
                .font(theme::MONO)
                .size(9.0)
                .color(theme::WOOD_ASH),
            text(label)
                .font(theme::SANS_MEDIUM)
                .size(12.0)
                .color(theme::SUMI_INK),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding(Padding::new(5.0).right(8.0).bottom(5.0).left(6.0))
    .width(Fill)
    .into()
}

fn sidebar_item(
    label: &'static str,
    indented: bool,
    selected: bool,
    message: Message,
) -> Element<'static, Message> {
    let accent = container(
        Space::new()
            .width(Length::Fixed(2.0))
            .height(Length::Fixed(16.0)),
    )
    .style(move |_| container::Style {
        background: Some(if selected {
            theme::MUJI_RED.into()
        } else {
            iced::Color::TRANSPARENT.into()
        }),
        ..Default::default()
    });

    let content = row![
        accent,
        Space::new().width(Length::Fixed(if indented { 10.0 } else { 0.0 })),
        text(label)
            .font(theme::SANS)
            .size(12.5)
            .color(theme::SUMI_INK),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    button(content)
        .on_press(message)
        .style(move |theme, status| theme::sidebar_item(theme, status, selected))
        .padding([4, 4])
        .width(Fill)
        .into()
}

fn pagination_bar(total_rows: usize) -> Element<'static, Message> {
    container(
        row![
            text(format!("{total_rows} ROWS"))
                .font(theme::MONO)
                .size(9.5)
                .color(theme::WOOD_ASH),
            Space::new().width(Length::Fill),
            button(
                text("PREV")
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(theme::HINT)
            )
            .on_press_maybe(None)
            .style(theme::ghost_button)
            .padding([4, 8]),
            text("PAGE 1 / 1")
                .font(theme::MONO)
                .size(9.5)
                .color(theme::WOOD_ASH),
            button(
                text("NEXT")
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(theme::HINT)
            )
            .on_press_maybe(None)
            .style(theme::ghost_button)
            .padding([4, 8]),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([0, 12])
    .height(34)
    .width(Fill)
    .align_y(Alignment::Center)
    .into()
}

fn empty_state(title: &'static str, hint: &'static str) -> Element<'static, Message> {
    container(
        column![
            text(title)
                .font(theme::MONO_MEDIUM)
                .size(10.0)
                .color(theme::WOOD_ASH),
            text(hint)
                .font(theme::SANS)
                .size(12.5)
                .color(theme::WOOD_ASH),
        ]
        .spacing(6)
        .align_x(Alignment::Center),
    )
    .width(Fill)
    .height(Fill)
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .style(theme::card)
    .into()
}

fn handle_table_message(
    state: &mut TableState,
    result: &mut QueryResult,
    message: TableMessage,
) -> Task<Message> {
    match message {
        TableMessage::Synced(offset) => {
            let header = state.header_id.clone();
            iced::widget::operation::scroll_to(
                header,
                AbsoluteOffset {
                    x: offset.x,
                    y: 0.0,
                },
            )
        }
        TableMessage::Resized(column, delta) => {
            state.drag_resize(column, delta);
            Task::none()
        }
        TableMessage::ResizeFinished => {
            state.finish_resize();
            Task::none()
        }
        TableMessage::Sort(column) => {
            if let Some((column, ascending)) = state.toggle_sort(column) {
                table::sort_result(result, column, ascending);
            }
            Task::none()
        }
    }
}

fn spike_config() -> (ConnectionProfile, String, Option<String>) {
    let host = std::env::var("GRID_SPIKE_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let port = std::env::var("GRID_SPIKE_PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(3306);
    let user = std::env::var("GRID_SPIKE_USER").unwrap_or_else(|_| "root".to_string());
    let database =
        std::env::var("GRID_SPIKE_DATABASE").unwrap_or_else(|_| "grid_spike".to_string());
    let password = std::env::var("GRID_SPIKE_PASSWORD").ok();

    let profile = ConnectionProfile {
        id: "local-spike".to_string(),
        name: "Local MySQL".to_string(),
        host,
        port,
        user,
        database: Some(database.clone()),
    };

    (profile, database, password)
}

async fn boot_query(
    pool: Arc<PoolManager>,
    profile: ConnectionProfile,
    password: Option<String>,
    database: String,
    sql: String,
) -> BootData {
    let pool = match pool
        .pool(&profile, password.as_deref(), Some(database.as_str()))
        .await
    {
        Ok(pool) => pool,
        Err(error) => {
            return BootData {
                version: None,
                result: Err(format!(
                    "Could not connect to MySQL at {}:{} — {error}",
                    profile.host, profile.port
                )),
            };
        }
    };

    let version = match grid_core::query::run_query(&pool, "SELECT VERSION() AS version").await {
        Ok(result) => result
            .rows
            .first()
            .and_then(|row| row.first())
            .map(CellValue::display),
        Err(_) => None,
    };

    let result = grid_core::query::run_query(&pool, &sql)
        .await
        .map_err(|error| error.to_string());

    BootData { version, result }
}

async fn run_query_async(
    pool: Arc<PoolManager>,
    profile: ConnectionProfile,
    password: Option<String>,
    database: String,
    sql: String,
) -> Result<QueryResult, String> {
    let pool = pool
        .pool(&profile, password.as_deref(), Some(database.as_str()))
        .await
        .map_err(|error| error.to_string())?;
    grid_core::query::run_query(&pool, &sql)
        .await
        .map_err(|error| error.to_string())
}

fn sample_result() -> QueryResult {
    let names = [
        "Ayu Lestari",
        "Budi Santoso",
        "Chen Wei",
        "Dewi Kartika",
        "Elena Petrova",
        "Farhan Maulana",
        "Grace Kim",
        "山田 太郎",
        "Hiroshi Sato",
        "Indah Permata",
    ];
    let statuses = ["paid", "pending", "shipped", "refunded", "cancelled"];
    let currencies = ["IDR", "USD", "EUR", "JPY", "SGD"];
    let countries = [
        "Indonesia",
        "Singapore",
        "Japan",
        "Germany",
        "United States",
    ];
    let cities = ["Jakarta", "Singapore", "Tokyo", "Berlin", "Austin"];
    let warehouses = ["JKT-01", "SIN-02", "TYO-03", "BER-01"];
    let notes = [
        "Leave at the front desk.",
        "Gift wrap requested — no invoice inside.",
        "Café ☕ delivery, 特急便 🚚",
        "Long note: customer asked for delivery after 6pm, call the lobby phone and ask for the ninth floor reception, then use the service lift behind the parking desk.",
        "Handle with care.",
    ];

    let columns = vec![
        ColumnMeta {
            name: "id".into(),
            type_name: "INT".into(),
        },
        ColumnMeta {
            name: "order_no".into(),
            type_name: "VARCHAR".into(),
        },
        ColumnMeta {
            name: "customer".into(),
            type_name: "VARCHAR".into(),
        },
        ColumnMeta {
            name: "email".into(),
            type_name: "VARCHAR".into(),
        },
        ColumnMeta {
            name: "status".into(),
            type_name: "VARCHAR".into(),
        },
        ColumnMeta {
            name: "items".into(),
            type_name: "INT".into(),
        },
        ColumnMeta {
            name: "subtotal".into(),
            type_name: "DECIMAL".into(),
        },
        ColumnMeta {
            name: "tax".into(),
            type_name: "DECIMAL".into(),
        },
        ColumnMeta {
            name: "total".into(),
            type_name: "DECIMAL".into(),
        },
        ColumnMeta {
            name: "currency".into(),
            type_name: "CHAR".into(),
        },
        ColumnMeta {
            name: "country".into(),
            type_name: "VARCHAR".into(),
        },
        ColumnMeta {
            name: "city".into(),
            type_name: "VARCHAR".into(),
        },
        ColumnMeta {
            name: "created_at".into(),
            type_name: "DATETIME".into(),
        },
        ColumnMeta {
            name: "updated_at".into(),
            type_name: "DATETIME".into(),
        },
        ColumnMeta {
            name: "paid_at".into(),
            type_name: "DATETIME".into(),
        },
        ColumnMeta {
            name: "notes".into(),
            type_name: "TEXT".into(),
        },
        ColumnMeta {
            name: "priority".into(),
            type_name: "TINYINT".into(),
        },
        ColumnMeta {
            name: "coupon".into(),
            type_name: "VARCHAR".into(),
        },
        ColumnMeta {
            name: "warehouse".into(),
            type_name: "VARCHAR".into(),
        },
        ColumnMeta {
            name: "payload".into(),
            type_name: "BLOB".into(),
        },
    ];

    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize
    };

    let mut rows = Vec::with_capacity(50);
    for index in 0..50usize {
        let id = index + 1;
        let rand = next();
        let items = 1 + (rand % 9);
        let subtotal_cents = 15_000 + ((rand >> 4) % 420_000);
        let tax_cents = subtotal_cents * 11 / 100;
        let total_cents = subtotal_cents + tax_cents;
        let month = 1 + (index % 12);
        let day = 1 + ((index * 7) % 28);
        let hour = (rand >> 8) % 24;
        let minute = (rand >> 16) % 60;
        let created_at = format!("2026-{month:02}-{day:02} {hour:02}:{minute:02}:00");
        let updated_at = format!(
            "2026-{month:02}-{day:02} {:02}:{:02}:00",
            (hour + 2) % 24,
            minute
        );
        let paid_at = if index % 5 == 0 {
            CellValue::Null
        } else {
            CellValue::DateTime(created_at.clone())
        };
        let notes_cell = if index % 4 == 0 {
            CellValue::Null
        } else {
            CellValue::Text(notes[index % notes.len()].to_string())
        };

        let row = vec![
            CellValue::Int(id as i64),
            CellValue::Text(format!("ORD-{:05}", 10_000 + id)),
            CellValue::Text(names[index % names.len()].to_string()),
            CellValue::Text(format!("customer{id}@example.com")),
            CellValue::Text(statuses[index % statuses.len()].to_string()),
            CellValue::Int(items as i64),
            CellValue::Decimal(format!(
                "{}.{:02}",
                subtotal_cents / 100,
                subtotal_cents % 100
            )),
            CellValue::Decimal(format!("{}.{:02}", tax_cents / 100, tax_cents % 100)),
            CellValue::Decimal(format!("{}.{:02}", total_cents / 100, total_cents % 100)),
            CellValue::Text(currencies[index % currencies.len()].to_string()),
            CellValue::Text(countries[index % countries.len()].to_string()),
            CellValue::Text(cities[index % cities.len()].to_string()),
            CellValue::DateTime(created_at),
            CellValue::DateTime(updated_at),
            paid_at,
            notes_cell,
            CellValue::Int((1 + index % 3) as i64),
            if index % 3 == 0 {
                CellValue::Null
            } else {
                CellValue::Text(format!("SAVE{}", 10 + index % 40))
            },
            CellValue::Text(warehouses[index % warehouses.len()].to_string()),
            CellValue::Bytes(vec![0xDE, 0xAD, 0xBE, (index & 0xFF) as u8]),
        ];
        rows.push(row);
    }

    QueryResult {
        columns,
        rows,
        affected_rows: 0,
        elapsed: Duration::ZERO,
    }
}
