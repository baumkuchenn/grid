//! Workspace shell: sidebar schema tree, tab strip, content area, and
//! connection status. Table tabs render the table browser; query tabs
//! render the SQL editor.

use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{
    button, column, container, opaque, row, scrollable, stack, text, text_input, tooltip, Space,
};
use iced::{Alignment, Element, Fill, Length, Padding};

use crate::app::Message;
use crate::state::workspace::{
    DdlDialogKind, DdlDialogState, TabKind, WorkspaceState, WorkspaceStatus, WorkspaceTab,
};
use crate::theme;
use crate::ui::query as query_ui;
use crate::ui::table as table_ui;

pub const SCHEMA_SEARCH_ID: &str = "workspace-schema-search";
pub const DDL_NAME_ID: &str = "workspace-ddl-name";

const SIDEBAR_WIDTH: f32 = 280.0;
const HEADER_HEIGHT: f32 = 52.0;
const TAB_STRIP_HEIGHT: f32 = 48.0;
const TAB_HEIGHT: f32 = 47.5;
const STATUS_BAR_HEIGHT: f32 = 26.0;

pub fn view(state: &WorkspaceState) -> Element<'_, Message> {
    let body = workspace_body(state);
    let base: Element<'_, Message> = container(
        column![header(state), hline(), body, hline(), status_bar(state),]
            .width(Fill)
            .height(Fill),
    )
    .width(Fill)
    .height(Fill)
    .style(theme::app_background)
    .into();

    let modal = state
        .ddl_dialog
        .as_ref()
        .map(|dialog| ddl_modal(state, dialog))
        .or_else(|| {
            state
                .active_tab()
                .and_then(|tab| tab.table_state())
                .and_then(table_ui::modal_layer)
        });
    match modal {
        Some(modal) => stack![base, modal].width(Fill).height(Fill).into(),
        None => base,
    }
}

// ---------------------------------------------------------------------------
// Header
// ---------------------------------------------------------------------------

fn header(state: &WorkspaceState) -> Element<'_, Message> {
    let back = button(
        row![
            crate::ui::icons::icon(crate::ui::icons::Icon::ArrowBack, 16.0, theme::WOOD_ASH,),
            text("CONNECTIONS")
                .font(theme::MONO_MEDIUM)
                .size(9.5)
                .color(theme::WOOD_ASH),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::BackToConnections)
    .style(theme::ghost_button)
    .padding([5, 10]);

    let sidebar_label = if state.sidebar_visible {
        "HIDE SIDEBAR"
    } else {
        "SHOW SIDEBAR"
    };
    let sidebar_icon = if state.sidebar_visible {
        crate::ui::icons::Icon::MenuOpen
    } else {
        crate::ui::icons::Icon::Menu
    };
    let sidebar_toggle = button(
        row![
            crate::ui::icons::icon(sidebar_icon, 16.0, theme::WOOD_ASH),
            text(sidebar_label)
                .font(theme::MONO_MEDIUM)
                .size(9.5)
                .color(theme::WOOD_ASH),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::ToggleSidebar)
    .style(theme::ghost_button)
    .padding([5, 10]);

    let profile = &state.profile;
    let header_row = row![
        back,
        sidebar_toggle,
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
        text(profile.name.as_str())
            .font(theme::SANS_SEMIBOLD)
            .size(13.0)
            .color(theme::SUMI_INK),
        text(format!("{}:{}", profile.host, profile.port))
            .font(theme::MONO)
            .size(10.0)
            .color(theme::WOOD_ASH),
        Space::new().width(Length::Fill),
        connection_indicator(state),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    container(header_row)
        .padding([0, 16])
        .height(Length::Fixed(HEADER_HEIGHT))
        .width(Fill)
        .align_y(Alignment::Center)
        .style(theme::app_background)
        .into()
}

fn connection_indicator(state: &WorkspaceState) -> Element<'_, Message> {
    let (color, label) = match &state.status {
        WorkspaceStatus::Connecting => (theme::WOOD_ASH, "CONNECTING…"),
        WorkspaceStatus::Connected(_) if state.health.alive => (theme::MOSS_GREEN, "CONNECTED"),
        WorkspaceStatus::Connected(_) if state.health.checking => (theme::WOOD_ASH, "CHECKING…"),
        WorkspaceStatus::Connected(_) => (theme::TERRACOTTA, "OFFLINE"),
        WorkspaceStatus::Error(_) => (theme::TERRACOTTA, "OFFLINE"),
    };

    let mut status_row = row![
        crate::ui::icons::icon(crate::ui::icons::Icon::Circle, 8.0, color),
        text(label).font(theme::MONO_MEDIUM).size(9.5).color(color),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if matches!(state.status, WorkspaceStatus::Connected(_))
        && !state.health.alive
        && !state.health.checking
    {
        status_row = status_row.push(
            button(
                text("RECONNECT")
                    .font(theme::MONO_MEDIUM)
                    .size(9.0)
                    .color(theme::SUMI_INK),
            )
            .on_press(Message::WorkspaceRetry)
            .style(theme::ghost_button)
            .padding([4, 8]),
        );
    }

    status_row.into()
}

// ---------------------------------------------------------------------------
// Body: sidebar + main area
// ---------------------------------------------------------------------------

fn workspace_body(state: &WorkspaceState) -> Element<'_, Message> {
    let mut body = row![].width(Fill).height(Fill);

    if state.sidebar_visible {
        body = body
            .push(
                container(sidebar(state))
                    .width(Length::Fixed(SIDEBAR_WIDTH))
                    .height(Fill)
                    .style(theme::sidebar_background),
            )
            .push(
                container(Space::new().width(Length::Fixed(1.0)).height(Fill))
                    .width(Length::Fixed(1.0))
                    .height(Fill)
                    .style(theme::hairline_fill),
            );
    }

    body.push(
        container(main_area(state))
            .width(Fill)
            .height(Fill)
            .style(theme::app_background),
    )
    .into()
}

fn main_area(state: &WorkspaceState) -> Element<'_, Message> {
    let mut main = column![tabs_bar(state)].width(Fill).height(Fill);

    if let WorkspaceStatus::Error(error) = &state.status {
        main = main.push(connection_error_view(state, error));
        return main.into();
    }

    if matches!(state.status, WorkspaceStatus::Connected(_)) && !state.health.alive {
        main = main.push(offline_banner());
    }

    let content = match state.active_tab() {
        Some(tab) => {
            if let Some(table) = tab.table_state() {
                table_ui::view(table)
            } else if let Some(query) = tab.query_state() {
                query_ui::view(query, &state.query_history)
            } else {
                tab_placeholder(tab)
            }
        }
        None => empty_workspace(),
    };
    main = main.push(content);
    main.into()
}

fn offline_banner() -> Element<'static, Message> {
    container(
        row![
            text("●").size(8.0).color(theme::TERRACOTTA),
            text("CONNECTION LOST")
                .font(theme::MONO_MEDIUM)
                .size(9.5)
                .color(theme::TERRACOTTA),
            text("Heartbeat failed. Reconnect to continue browsing.")
                .font(theme::SANS)
                .size(12.0)
                .color(theme::WOOD_ASH),
            Space::new().width(Length::Fill),
            button(
                text("RECONNECT")
                    .font(theme::MONO_MEDIUM)
                    .size(9.0)
                    .color(theme::SUMI_INK),
            )
            .on_press(Message::WorkspaceRetry)
            .style(theme::outline_button)
            .padding([4, 10]),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([0, 16])
    .height(Length::Fixed(38.0))
    .width(Fill)
    .align_y(Alignment::Center)
    .style(theme::offline_banner)
    .into()
}

// ---------------------------------------------------------------------------
// Tab strip
// ---------------------------------------------------------------------------

fn tabs_bar(state: &WorkspaceState) -> Element<'_, Message> {
    let mut strip = row![]
        .height(Length::Fixed(TAB_HEIGHT))
        .align_y(Alignment::Center);
    for tab in &state.tabs {
        let active = state.active_tab.as_deref() == Some(tab.id.as_str());
        strip = strip.push(tab_item(tab, active));
    }

    let inner: Element<'_, Message> = if state.tabs.is_empty() {
        Space::new().width(Fill).height(Fill).into()
    } else {
        scrollable(strip)
            .direction(Direction::Horizontal(Scrollbar::hidden()))
            .width(Fill)
            .height(Fill)
            .into()
    };

    column![
        container(inner)
            .width(Fill)
            .height(Length::Fixed(TAB_HEIGHT))
            .style(theme::tab_strip_background),
        hline(),
    ]
    .width(Fill)
    .height(Length::Fixed(TAB_STRIP_HEIGHT))
    .into()
}

fn tab_item(tab: &WorkspaceTab, active: bool) -> Element<'_, Message> {
    let text_color = if active {
        theme::SUMI_INK
    } else {
        theme::WOOD_ASH
    };

    let select = button(
        row![
            container(
                text(tab.badge())
                    .font(theme::MONO_MEDIUM)
                    .size(7.5)
                    .color(theme::WOOD_ASH)
            )
            .padding([2, 4])
            .style(theme::badge),
            text(tab.title.as_str())
                .font(if active {
                    theme::SANS_SEMIBOLD
                } else {
                    theme::SANS
                })
                .size(13.0)
                .color(text_color),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .on_press(Message::SelectTab(tab.id.clone()))
    .style(move |theme, status| theme::tab_item_button(theme, status, active))
    .padding([0, 10]);

    let close = button(
        text("×")
            .font(theme::MONO_MEDIUM)
            .size(12.0)
            .color(text_color),
    )
    .on_press(Message::CloseTab(tab.id.clone()))
    .style(theme::ghost_button)
    .padding([4, 8]);

    let accent: Element<'_, Message> = if active {
        container(Space::new().width(Fill).height(Length::Fixed(2.0)))
            .width(Fill)
            .height(Length::Fixed(2.0))
            .style(theme::accent_fill)
            .into()
    } else {
        Space::new().width(Fill).height(Length::Fixed(2.0)).into()
    };

    container(
        column![
            accent,
            container(row![select, close].align_y(Alignment::Center))
                .height(Length::Fixed(TAB_HEIGHT - 2.0))
                .align_y(Alignment::Center),
        ]
        .width(Length::Shrink),
    )
    .height(Length::Fixed(TAB_HEIGHT))
    .style(theme::tab_surface(active))
    .into()
}

// ---------------------------------------------------------------------------
// Sidebar
// ---------------------------------------------------------------------------

fn sidebar(state: &WorkspaceState) -> Element<'_, Message> {
    let search_value = state.schema.search.as_str();
    let search_input = text_input("Search databases or tables…", search_value)
        .id(SCHEMA_SEARCH_ID)
        .on_input(Message::SchemaSearchChanged)
        .style(theme::search_input_style)
        .font(theme::SANS)
        .size(12.5)
        .padding([8, 10])
        .width(Fill);

    let search_trailing: Element<'_, Message> = if state.schema.search.is_empty() {
        container(
            text("/")
                .font(theme::MONO_BOLD)
                .size(10.0)
                .color(theme::WOOD_ASH),
        )
        .padding([3, 6])
        .style(theme::badge)
        .into()
    } else {
        button(
            text("×")
                .font(theme::MONO_MEDIUM)
                .size(12.0)
                .color(theme::WOOD_ASH),
        )
        .on_press(Message::SchemaSearchClear)
        .style(theme::ghost_button)
        .padding([4, 8])
        .into()
    };

    let search_row = row![search_input, search_trailing]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Fill);

    let new_query = button(
        row![
            container(
                text("SQL")
                    .font(theme::MONO_MEDIUM)
                    .size(7.5)
                    .color(theme::WOOD_ASH)
            )
            .padding([2, 4])
            .style(theme::badge),
            text("New Query")
                .font(theme::SANS_SEMIBOLD)
                .size(13.0)
                .color(theme::SUMI_INK),
            Space::new().width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .on_press(Message::OpenQueryTab)
    .style(|theme, status| theme::sidebar_item(theme, status, false))
    .padding([8, 8])
    .width(Fill);

    let can_refresh =
        matches!(state.status, WorkspaceStatus::Connected(_)) && !state.schema.loading;
    let refresh_label = if state.schema.loading {
        "LOADING…"
    } else {
        "REFRESH"
    };
    let refresh_color = if can_refresh {
        theme::WOOD_ASH
    } else {
        theme::HINT
    };
    let can_ddl = can_refresh && !state.ddl_busy();
    let new_db_color = if can_ddl {
        theme::SUMI_INK
    } else {
        theme::HINT
    };
    let databases_header = row![
        text("DATABASES")
            .font(theme::MONO_MEDIUM)
            .size(9.5)
            .color(theme::WOOD_ASH),
        Space::new().width(Length::Fill),
        button(
            text("+ NEW")
                .font(theme::MONO_MEDIUM)
                .size(8.5)
                .color(new_db_color)
        )
        .on_press_maybe(can_ddl.then_some(Message::OpenDdlDialog(DdlDialogKind::CreateDatabase)))
        .style(theme::ghost_button)
        .padding([2, 6]),
        button(
            text(refresh_label)
                .font(theme::MONO_MEDIUM)
                .size(8.5)
                .color(refresh_color)
        )
        .on_press_maybe(can_refresh.then_some(Message::SchemaRefresh))
        .style(theme::ghost_button)
        .padding([2, 6]),
    ]
    .align_y(Alignment::Center);

    let top = container(
        column![
            search_row,
            Space::new().height(Length::Fixed(14.0)),
            new_query,
            Space::new().height(Length::Fixed(14.0)),
            databases_header,
        ]
        .width(Fill),
    )
    .padding(Padding::new(16.0).top(16.0).bottom(8.0))
    .width(Fill);

    let body: Element<'_, Message> = if matches!(state.status, WorkspaceStatus::Error(_)) {
        sidebar_note("OFFLINE", "Reconnect to load the database schema.")
    } else if state.schema.loading {
        schema_skeleton()
    } else if let Some(error) = &state.schema.error {
        schema_error_panel(error)
    } else if state.schema.databases.is_empty() {
        sidebar_note(
            "NO DATABASES",
            "This server exposes no accessible databases.",
        )
    } else {
        let visible = state.schema.visible_databases();
        if visible.is_empty() {
            sidebar_note(
                "NO MATCHES",
                "No databases or tables match the current search.",
            )
        } else {
            scrollable(schema_tree(state, &visible))
                .width(Fill)
                .height(Fill)
                .into()
        }
    };

    let root = column![top, body].width(Fill).height(Fill);
    container(root)
        .width(Fill)
        .height(Fill)
        .style(theme::sidebar_background)
        .into()
}

fn schema_tree<'a>(
    state: &'a WorkspaceState,
    visible: &[crate::state::workspace::VisibleDatabase<'a>],
) -> Element<'a, Message> {
    let mut list = column![].spacing(1).width(Fill);

    let connected = matches!(state.status, WorkspaceStatus::Connected(_));
    let can_ddl = connected && !state.ddl_busy();

    for entry in visible {
        let database = entry.database.name.as_str();
        let expanded = state.schema.is_expanded(database);

        let header = button(
            row![
                text(if expanded { "v" } else { ">" })
                    .font(theme::MONO_MEDIUM)
                    .size(10.0)
                    .color(theme::WOOD_ASH)
                    .width(Length::Fixed(12.0)),
                text(database)
                    .font(theme::SANS_SEMIBOLD)
                    .size(13.0)
                    .color(theme::SUMI_INK)
                    .wrapping(iced::widget::text::Wrapping::None),
                Space::new().width(Length::Fill),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .on_press(Message::SchemaToggleDatabase(database.to_string()))
        .style(|theme, status| theme::sidebar_item(theme, status, false))
        .padding([6, 4])
        .width(Fill);

        let create_table = schema_action(
            "TBL+",
            "Create table",
            can_ddl,
            Message::OpenDdlDialog(DdlDialogKind::CreateTable {
                database: database.to_string(),
            }),
        );
        let rename_db = schema_action(
            "REN",
            "Rename database",
            can_ddl,
            Message::OpenDdlDialog(DdlDialogKind::RenameDatabase {
                old: database.to_string(),
                tables: entry.database.tables.clone(),
            }),
        );
        let drop_db = schema_action_danger(
            "DROP",
            "Drop database",
            can_ddl,
            Message::OpenDdlDialog(DdlDialogKind::DropDatabase {
                database: database.to_string(),
            }),
        );

        list = list.push(
            container(
                row![header, create_table, rename_db, drop_db]
                    .spacing(1)
                    .align_y(Alignment::Center),
            )
            .padding(Padding::new(0.0).left(8.0).right(6.0))
            .width(Fill),
        );

        if !expanded {
            continue;
        }

        if entry.tables.is_empty() {
            list = list.push(
                container(
                    text("No tables")
                        .font(theme::SANS)
                        .size(11.5)
                        .color(theme::HINT),
                )
                .padding(Padding::new(0.0).left(34.0).right(8.0).top(3.0).bottom(6.0))
                .width(Fill),
            );
            continue;
        }

        for table in &entry.tables {
            let selected = state
                .active_tab()
                .is_some_and(|tab| tab.table_target() == Some((database, *table)));

            let table_button = button(
                row![
                    text("TBL")
                        .font(theme::MONO_MEDIUM)
                        .size(7.5)
                        .color(if selected {
                            theme::WOOD_ASH
                        } else {
                            theme::HINT
                        })
                        .width(Length::Fixed(24.0)),
                    text(*table)
                        .font(theme::SANS)
                        .size(12.5)
                        .color(theme::SUMI_INK)
                        .wrapping(iced::widget::text::Wrapping::None),
                    Space::new().width(Length::Fill),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .on_press(Message::OpenTableTab {
                database: database.to_string(),
                table: (*table).to_string(),
            })
            .style(move |theme, status| theme::sidebar_item(theme, status, selected))
            .padding([5, 4])
            .width(Fill);

            let clone = schema_action(
                "COPY",
                "Clone table",
                can_ddl,
                Message::OpenDdlDialog(DdlDialogKind::CloneTable {
                    database: database.to_string(),
                    table: (*table).to_string(),
                }),
            );
            let truncate = schema_action_danger(
                "TRUNC",
                "Truncate table",
                can_ddl,
                Message::OpenDdlDialog(DdlDialogKind::TruncateTable {
                    database: database.to_string(),
                    table: (*table).to_string(),
                }),
            );
            let drop = schema_action_danger(
                "DROP",
                "Drop table",
                can_ddl,
                Message::OpenDdlDialog(DdlDialogKind::DropTable {
                    database: database.to_string(),
                    table: (*table).to_string(),
                }),
            );

            list = list.push(
                container(
                    row![table_button, clone, truncate, drop]
                        .spacing(1)
                        .align_y(Alignment::Center),
                )
                .padding(Padding::new(0.0).left(26.0).right(6.0))
                .width(Fill)
                .clip(true),
            );
        }
    }

    container(list)
        .width(Fill)
        .padding(Padding::new(0.0).top(2.0).bottom(12.0))
        .into()
}

fn schema_action(
    label: &'static str,
    hint: &'static str,
    enabled: bool,
    message: Message,
) -> Element<'static, Message> {
    let color = if enabled {
        theme::WOOD_ASH
    } else {
        theme::HINT
    };
    tooltip(
        button(text(label).font(theme::MONO_MEDIUM).size(7.5).color(color))
            .on_press_maybe(enabled.then_some(message))
            .style(theme::ghost_button)
            .padding([3, 4]),
        schema_tooltip(hint.to_string()),
        tooltip::Position::Bottom,
    )
    .into()
}

fn schema_action_danger(
    label: &'static str,
    hint: &'static str,
    enabled: bool,
    message: Message,
) -> Element<'static, Message> {
    let color = if enabled {
        theme::TERRACOTTA
    } else {
        theme::HINT
    };
    tooltip(
        button(text(label).font(theme::MONO_MEDIUM).size(7.5).color(color))
            .on_press_maybe(enabled.then_some(message))
            .style(theme::ghost_button)
            .padding([3, 4]),
        schema_tooltip(hint.to_string()),
        tooltip::Position::Bottom,
    )
    .into()
}

fn schema_tooltip(value: String) -> Element<'static, Message> {
    container(text(value).font(theme::MONO).size(10.0).color(theme::WHITE))
        .padding([5, 8])
        .max_width(260.0)
        .style(theme::tooltip_box)
        .into()
}

fn ddl_modal<'a>(state: &'a WorkspaceState, dialog: &'a DdlDialogState) -> Element<'a, Message> {
    let busy = dialog.busy;
    let (kicker, title, detail): (&str, &str, String) = match &dialog.kind {
        DdlDialogKind::CreateDatabase => (
            "CREATE DATABASE",
            "New Database",
            "Create a new database on this server.".to_string(),
        ),
        DdlDialogKind::RenameDatabase { old, tables } => (
            "RENAME DATABASE",
            "Rename Database",
            format!(
                "Renames '{old}' by creating the new database, moving {} table{}, and dropping '{old}'.",
                tables.len(),
                if tables.len() == 1 { "" } else { "s" }
            ),
        ),
        DdlDialogKind::DropDatabase { database } => (
            "DROP DATABASE",
            "Drop Database",
            format!(
                "Are you sure you want to drop database '{database}'? All tables and data will be lost. This cannot be undone."
            ),
        ),
        DdlDialogKind::CreateTable { database } => (
            "CREATE TABLE",
            "New Table",
            format!(
                "Creates a table in '{database}' with a default id INT PRIMARY KEY AUTO_INCREMENT column."
            ),
        ),
        DdlDialogKind::CloneTable { database, table } => (
            "CLONE TABLE",
            "Clone Table",
            format!("Copies '{database}.{table}' into a new table."),
        ),
        DdlDialogKind::TruncateTable { database, table } => (
            "TRUNCATE TABLE",
            "Truncate Table",
            format!(
                "Are you sure you want to truncate '{database}.{table}'? All data will be lost."
            ),
        ),
        DdlDialogKind::DropTable { database, table } => (
            "DROP TABLE",
            "Drop Table",
            format!(
                "Are you sure you want to drop '{database}.{table}'? This action cannot be undone."
            ),
        ),
    };

    let destructive = dialog.kind.is_destructive();
    let kicker_color = if destructive {
        theme::TERRACOTTA
    } else {
        theme::WOOD_ASH
    };

    let mut content = column![
        text(kicker)
            .font(theme::MONO_BOLD)
            .size(11.0)
            .color(kicker_color),
        text(title)
            .font(theme::SANS_SEMIBOLD)
            .size(16.0)
            .color(theme::SUMI_INK),
        text(detail)
            .font(theme::SANS)
            .size(12.5)
            .color(theme::WOOD_ASH)
            .width(Fill),
    ]
    .spacing(8)
    .width(Fill);

    if dialog.kind.is_form() {
        let (label, placeholder) = match &dialog.kind {
            DdlDialogKind::CreateDatabase => ("DATABASE NAME", "database_name"),
            DdlDialogKind::RenameDatabase { .. } => ("NEW DATABASE NAME", "new_database"),
            DdlDialogKind::CreateTable { .. } => ("TABLE NAME", "table_name"),
            DdlDialogKind::CloneTable { .. } => ("NEW TABLE NAME", "table_copy"),
            _ => ("NAME", "name"),
        };
        content = content.push(
            column![
                text(label)
                    .font(theme::MONO_MEDIUM)
                    .size(9.0)
                    .color(theme::WOOD_ASH),
                text_input(placeholder, dialog.name.as_str())
                    .id(DDL_NAME_ID)
                    .on_input(Message::DdlNameChanged)
                    .on_submit_maybe((!busy).then_some(Message::DdlSubmit))
                    .style(theme::input_style)
                    .font(theme::SANS)
                    .size(13.0)
                    .padding([8, 10])
                    .width(Fill),
            ]
            .spacing(6)
            .width(Fill),
        );
    }

    if matches!(dialog.kind, DdlDialogKind::CloneTable { .. }) {
        content = content.push(checkbox_row(
            "Duplicate data",
            dialog.duplicate_data,
            busy,
            Message::DdlToggleDuplicateData,
        ));
    }

    if dialog.kind.has_fk_checkbox() {
        content = content.push(checkbox_row(
            "Disable Foreign Key Checks",
            dialog.disable_fk,
            busy,
            Message::DdlToggleDisableFk,
        ));
    }

    if let Some(error) = dialog.error.as_deref() {
        content = content.push(
            container(
                row![
                    text("●").size(8.0).color(theme::TERRACOTTA),
                    text(error)
                        .font(theme::MONO)
                        .size(10.5)
                        .color(theme::TERRACOTTA)
                        .width(Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([8, 10])
            .width(Fill)
            .style(theme::error_card),
        );
    }

    let confirm_label = match &dialog.kind {
        DdlDialogKind::CreateDatabase | DdlDialogKind::CreateTable { .. } => "CREATE",
        DdlDialogKind::RenameDatabase { .. } => "RENAME",
        DdlDialogKind::DropDatabase { .. } | DdlDialogKind::DropTable { .. } => "DROP",
        DdlDialogKind::CloneTable { .. } => "CLONE",
        DdlDialogKind::TruncateTable { .. } => "TRUNCATE",
    };
    let confirm_label = if busy { "WORKING…" } else { confirm_label };

    let confirm_button = button(
        text(confirm_label)
            .font(theme::MONO_MEDIUM)
            .size(9.5)
            .color(if busy { theme::WOOD_ASH } else { theme::WHITE }),
    )
    .on_press_maybe((!busy).then_some(Message::DdlSubmit))
    .style(if destructive {
        theme::danger_button
    } else {
        theme::primary_button
    })
    .padding([8, 14]);

    content = content.push(
        row![
            Space::new().width(Length::Fill),
            button(
                text("CANCEL")
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(if busy { theme::HINT } else { theme::WOOD_ASH }),
            )
            .on_press_maybe((!busy).then_some(Message::DdlClose))
            .style(theme::ghost_button)
            .padding([8, 14]),
            confirm_button,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    let _ = state;
    modal_card(content.into(), 560.0)
}

fn checkbox_row(
    label: &'static str,
    checked: bool,
    disabled: bool,
    message: Message,
) -> Element<'static, Message> {
    let mark = if checked { "✓" } else { "" };
    row![
        button(
            container(
                text(mark)
                    .font(theme::MONO_BOLD)
                    .size(10.0)
                    .color(theme::WHITE),
            )
            .width(Length::Fixed(16.0))
            .height(Length::Fixed(16.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .on_press_maybe((!disabled).then_some(message))
        .style(theme::checkbox_button(checked))
        .padding(0),
        text(label)
            .font(theme::SANS)
            .size(12.5)
            .color(theme::SUMI_INK),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .into()
}

fn modal_card<'a>(content: Element<'a, Message>, max_width: f32) -> Element<'a, Message> {
    let card = container(content)
        .padding(24)
        .width(Fill)
        .max_width(max_width)
        .style(theme::modal_card);

    let backdrop = container(card)
        .width(Fill)
        .height(Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .padding(24)
        .style(theme::modal_backdrop);

    opaque(backdrop)
}

fn schema_skeleton() -> Element<'static, Message> {
    let bar = |width: f32| -> Element<'static, Message> {
        container(Space::new())
            .width(Length::Fixed(width))
            .height(Length::Fixed(9.0))
            .style(theme::skeleton_bar)
            .into()
    };

    container(
        column![
            text("LOADING SCHEMA…")
                .font(theme::MONO_MEDIUM)
                .size(9.5)
                .color(theme::WOOD_ASH),
            Space::new().height(Length::Fixed(16.0)),
            row![bar(12.0), bar(130.0)].spacing(8),
            Space::new().height(Length::Fixed(12.0)),
            row![bar(12.0), bar(100.0)].spacing(8),
            Space::new().height(Length::Fixed(12.0)),
            row![bar(12.0), bar(158.0)].spacing(8),
            Space::new().height(Length::Fixed(12.0)),
            row![bar(12.0), bar(118.0)].spacing(8),
            Space::new().height(Length::Fixed(12.0)),
            row![bar(12.0), bar(142.0)].spacing(8),
        ]
        .width(Fill),
    )
    .padding(16)
    .width(Fill)
    .into()
}

fn sidebar_note(title: &'static str, hint: &'static str) -> Element<'static, Message> {
    container(
        column![
            text(title)
                .font(theme::MONO_MEDIUM)
                .size(9.5)
                .color(theme::WOOD_ASH),
            text(hint)
                .font(theme::SANS)
                .size(12.0)
                .color(theme::WOOD_ASH),
        ]
        .spacing(6)
        .width(Fill),
    )
    .padding(16)
    .width(Fill)
    .into()
}

fn schema_error_panel(error: &str) -> Element<'_, Message> {
    container(
        column![
            text("COULD NOT LOAD SCHEMA")
                .font(theme::MONO_MEDIUM)
                .size(9.5)
                .color(theme::TERRACOTTA),
            text(error)
                .font(theme::MONO)
                .size(10.5)
                .color(theme::SUMI_INK)
                .width(Fill),
            button(
                text("RETRY")
                    .font(theme::MONO_MEDIUM)
                    .size(9.0)
                    .color(theme::SUMI_INK),
            )
            .on_press(Message::SchemaRefresh)
            .style(theme::outline_button)
            .padding([6, 12]),
        ]
        .spacing(10)
        .width(Fill),
    )
    .padding(16)
    .width(Fill)
    .into()
}

// ---------------------------------------------------------------------------
// Main content states
// ---------------------------------------------------------------------------

fn connection_error_view<'a>(state: &'a WorkspaceState, error: &'a str) -> Element<'a, Message> {
    let profile = &state.profile;
    let card = container(
        column![
            text("CONNECTION FAILED")
                .font(theme::MONO_MEDIUM)
                .size(9.5)
                .color(theme::TERRACOTTA),
            text(profile.name.as_str())
                .font(theme::SANS_SEMIBOLD)
                .size(18.0)
                .color(theme::SUMI_INK),
            text(format!(
                "{}@{}:{}",
                profile.user, profile.host, profile.port
            ))
            .font(theme::MONO)
            .size(10.5)
            .color(theme::WOOD_ASH),
            container(
                text(error)
                    .font(theme::MONO)
                    .size(11.0)
                    .color(theme::SUMI_INK)
                    .width(Fill),
            )
            .padding(12)
            .width(Fill)
            .style(theme::error_card),
            row![
                button(
                    text("RETRY")
                        .font(theme::MONO_MEDIUM)
                        .size(9.5)
                        .color(theme::SUMI_INK),
                )
                .on_press(Message::WorkspaceRetry)
                .style(theme::outline_button)
                .padding([8, 14]),
                button(
                    text("BACK TO CONNECTIONS")
                        .font(theme::MONO_MEDIUM)
                        .size(9.5)
                        .color(theme::WOOD_ASH),
                )
                .on_press(Message::BackToConnections)
                .style(theme::ghost_button)
                .padding([8, 14]),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(12)
        .width(Fill),
    )
    .padding(24)
    .width(Fill)
    .max_width(560)
    .style(theme::card);

    container(card)
        .width(Fill)
        .height(Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .padding(24)
        .into()
}

fn empty_workspace() -> Element<'static, Message> {
    let red_rule = container(
        Space::new()
            .width(Length::Fixed(40.0))
            .height(Length::Fixed(1.0)),
    )
    .width(Length::Fixed(40.0))
    .height(Length::Fixed(1.0))
    .style(theme::accent_fill);

    let panel = column![
        text("GRID")
            .font(theme::MONO_BOLD)
            .size(18.0)
            .color(theme::MUJI_RED),
        Space::new().height(Length::Fixed(8.0)),
        text("Minimalist database workspace built for speed and visual clarity.")
            .font(theme::SANS)
            .size(13.0)
            .color(theme::WOOD_ASH),
        Space::new().height(Length::Fixed(24.0)),
        red_rule,
        Space::new().height(Length::Fixed(24.0)),
        section_label("QUICK ACTIONS"),
        Space::new().height(Length::Fixed(10.0)),
        shortcut_row("Click a table", "to browse data"),
        shortcut_row("Click 'New Query'", "to write custom SQL"),
        Space::new().height(Length::Fixed(16.0)),
        section_label("KEYBOARD SHORTCUTS"),
        Space::new().height(Length::Fixed(10.0)),
        shortcut_row("Cmd/Ctrl + B", "Toggle sidebar"),
        shortcut_row("/ or Cmd/Ctrl + F", "Focus sidebar search"),
        shortcut_row("Cmd/Ctrl + R", "Refresh schema / re-run query"),
        shortcut_row("Cmd/Ctrl + Enter", "Run query"),
        shortcut_row("Cmd/Ctrl + T / W", "New / close query tab"),
    ]
    .spacing(0)
    .width(Length::Fixed(360.0))
    .align_x(Alignment::Start);

    container(panel)
        .width(Fill)
        .height(Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .padding(32)
        .into()
}

fn tab_placeholder(tab: &WorkspaceTab) -> Element<'_, Message> {
    let (kicker, title, detail): (&str, String, String) = match &tab.kind {
        TabKind::Table { database, table } => (
            "TABLE",
            table.clone(),
            format!("{database}.{table} — table browsing arrives in the next phase."),
        ),
        TabKind::Query { .. } => {
            let database = tab.database();
            (
                "QUERY",
                "New Query".to_string(),
                if database.is_empty() {
                    "Custom SQL.".to_string()
                } else {
                    format!("{database} — custom SQL.")
                },
            )
        }
    };

    let card = container(
        column![
            text(kicker)
                .font(theme::MONO_MEDIUM)
                .size(9.5)
                .color(theme::WOOD_ASH),
            text(title)
                .font(theme::SANS_SEMIBOLD)
                .size(20.0)
                .color(theme::SUMI_INK),
            text(detail)
                .font(theme::MONO)
                .size(11.0)
                .color(theme::WOOD_ASH)
                .width(Fill),
        ]
        .spacing(8)
        .width(Fill),
    )
    .padding(24)
    .width(Fill)
    .max_width(560)
    .style(theme::card);

    container(card)
        .width(Fill)
        .height(Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .padding(24)
        .into()
}

// ---------------------------------------------------------------------------
// Status bar
// ---------------------------------------------------------------------------

fn status_bar(state: &WorkspaceState) -> Element<'_, Message> {
    let (dot_color, label) = match &state.status {
        WorkspaceStatus::Connecting => (theme::WOOD_ASH, "CONNECTING…"),
        WorkspaceStatus::Connected(_) if state.health.alive => (theme::MOSS_GREEN, "CONNECTED"),
        WorkspaceStatus::Connected(_) if state.health.checking => (theme::WOOD_ASH, "CHECKING…"),
        WorkspaceStatus::Connected(_) => (theme::TERRACOTTA, "OFFLINE"),
        WorkspaceStatus::Error(_) => (theme::TERRACOTTA, "OFFLINE"),
    };

    let mut left = row![
        text("●").size(7.0).color(dot_color),
        text(label)
            .font(theme::MONO_MEDIUM)
            .size(9.0)
            .color(dot_color),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if let WorkspaceStatus::Connected(version) = &state.status {
        left = left.push(
            text(format!("MySQL {version}"))
                .font(theme::MONO)
                .size(9.0)
                .color(theme::SUMI_INK),
        );
    }

    let profile = &state.profile;
    let mut profile_text = format!("{}@{}:{}", profile.user, profile.host, profile.port);
    if let Some(database) = &profile.database {
        profile_text.push_str(&format!(" · {database}"));
    }
    left = left.push(
        text(profile_text)
            .font(theme::MONO)
            .size(9.0)
            .color(theme::WOOD_ASH),
    );

    let schema_summary = if matches!(state.status, WorkspaceStatus::Error(_)) {
        String::from("OFFLINE")
    } else if state.schema.loading {
        String::from("LOADING SCHEMA…")
    } else if state.schema.error.is_some() {
        String::from("SCHEMA ERROR")
    } else {
        let (databases, tables) = state.schema_counts();
        format!(
            "{databases} DATABASE{} · {tables} TABLE{}",
            if databases == 1 { "" } else { "S" },
            if tables == 1 { "" } else { "S" },
        )
    };

    container(
        row![
            left,
            Space::new().width(Length::Fill),
            text(schema_summary)
                .font(theme::MONO_MEDIUM)
                .size(9.0)
                .color(theme::WOOD_ASH),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding([0, 16])
    .height(Length::Fixed(STATUS_BAR_HEIGHT))
    .width(Fill)
    .align_y(Alignment::Center)
    .style(theme::status_bar)
    .into()
}

// ---------------------------------------------------------------------------
// Shared bits
// ---------------------------------------------------------------------------

fn section_label(label: &'static str) -> Element<'static, Message> {
    text(label)
        .font(theme::MONO_MEDIUM)
        .size(9.5)
        .color(theme::WOOD_ASH)
        .into()
}

fn shortcut_row(trigger: &'static str, description: &'static str) -> Element<'static, Message> {
    row![
        container(
            text(trigger)
                .font(theme::MONO_MEDIUM)
                .size(10.0)
                .color(theme::SUMI_INK)
        )
        .padding([2, 6])
        .style(theme::badge),
        text(description)
            .font(theme::SANS)
            .size(12.0)
            .color(theme::WOOD_ASH),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .into()
}

fn hline() -> Element<'static, Message> {
    container(Space::new().width(Length::Fill).height(Length::Fixed(0.5)))
        .width(Fill)
        .height(Length::Fixed(0.5))
        .style(theme::hairline_fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::workspace::WorkspaceState;
    use grid_core::{ConnectionProfile, DatabaseSchema, SchemaOverview};

    fn workspace() -> WorkspaceState {
        let profile = ConnectionProfile {
            id: "p1".into(),
            name: "Local".into(),
            host: "127.0.0.1".into(),
            port: 3306,
            user: "root".into(),
            database: None,
        };
        let mut state = WorkspaceState::new(1, profile);
        let epoch = state.begin_connect();
        state.mark_connected("9.7.1".into());
        assert_eq!(state.connection_epoch, epoch);
        let request = state.begin_schema_load();
        state.apply_schema_result(
            request,
            Ok(SchemaOverview {
                databases: vec![DatabaseSchema {
                    name: "shop".into(),
                    tables: vec!["orders".into(), "customers".into()],
                }],
            }),
        );
        state
    }

    #[test]
    fn workspace_and_all_ddl_dialogs_construct() {
        let mut state = workspace();
        let _ = view(&state);
        state.open_table_tab("shop", "orders");
        let _ = view(&state);
        state.open_query_tab();
        let _ = view(&state);

        let kinds = vec![
            DdlDialogKind::CreateDatabase,
            DdlDialogKind::RenameDatabase {
                old: "shop".into(),
                tables: vec!["orders".into(), "customers".into()],
            },
            DdlDialogKind::DropDatabase {
                database: "shop".into(),
            },
            DdlDialogKind::CreateTable {
                database: "shop".into(),
            },
            DdlDialogKind::CloneTable {
                database: "shop".into(),
                table: "orders".into(),
            },
            DdlDialogKind::TruncateTable {
                database: "shop".into(),
                table: "orders".into(),
            },
            DdlDialogKind::DropTable {
                database: "shop".into(),
                table: "orders".into(),
            },
        ];

        for kind in kinds {
            assert!(state.open_ddl_dialog(kind));
            assert!(state.ddl_dialog.is_some());
            let _ = view(&state);
            if let Some(dialog) = state.ddl_dialog.as_mut() {
                dialog.error = Some("example error".into());
            }
            let _ = view(&state);
            assert!(state.close_ddl_dialog());
            assert!(state.ddl_dialog.is_none());
        }
    }
}
