//! Connections screen: saved list, create/edit form, delete confirmation,
//! and the one-time legacy import prompt.

use grid_core::ConnectionProfile;
use iced::widget::{
    button, column, container, opaque, row, scrollable, stack, text, text_input, Space,
};
use iced::{Alignment, Border, Element, Fill, Length, Padding, Theme};

use crate::app::Message;
use crate::state::connections::{
    ConnectionForm, ConnectionTest, ConnectionsModal, ConnectionsState, FormField,
};
use crate::theme;

pub const FORM_NAME_ID: &str = "connection-form-name";
const FORM_HOST_ID: &str = "connection-form-host";
const FORM_PORT_ID: &str = "connection-form-port";
const FORM_USER_ID: &str = "connection-form-user";
const FORM_PASSWORD_ID: &str = "connection-form-password";
const FORM_DATABASE_ID: &str = "connection-form-database";
const SEARCH_ID: &str = "connections-search";

pub fn view(state: &ConnectionsState) -> Element<'_, Message> {
    let base: Element<'_, Message> = match &state.form {
        Some(form) => form_page(form),
        None => list_page(state),
    };

    match &state.modal {
        Some(modal) => stack![base, modal_layer(state, modal)]
            .width(Fill)
            .height(Fill)
            .into(),
        None => base,
    }
}

// ---------------------------------------------------------------------------
// Connections list
// ---------------------------------------------------------------------------

fn list_page(state: &ConnectionsState) -> Element<'_, Message> {
    let add_button = button(
        text("+ ADD CONNECTION")
            .font(theme::MONO_MEDIUM)
            .size(9.5)
            .color(theme::WHITE),
    )
    .on_press(Message::AddConnection)
    .style(theme::primary_button)
    .padding([8, 14]);

    let header = container(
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
            text("CONNECTIONS")
                .font(theme::MONO_BOLD)
                .size(13.0)
                .color(theme::SUMI_INK),
            Space::new().width(Length::Fill),
            add_button,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([0, 20])
    .height(52)
    .width(Fill)
    .style(theme::app_background);

    let clear_button: Element<'_, Message> = if state.search.is_empty() {
        Space::new().width(Length::Fixed(0.0)).into()
    } else {
        button(
            text("CLEAR")
                .font(theme::MONO_MEDIUM)
                .size(9.0)
                .color(theme::WOOD_ASH),
        )
        .on_press(Message::ClearSearch)
        .style(theme::ghost_button)
        .padding([8, 10])
        .into()
    };
    let search_row = container(
        row![
            text_input("Search connections…", &state.search)
                .id(SEARCH_ID)
                .on_input(Message::SearchChanged)
                .style(theme::search_input_style)
                .font(theme::SANS)
                .size(13.0)
                .padding([10, 12])
                .width(Fill),
            clear_button,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(
        Padding::new(0.0)
            .top(16.0)
            .right(20.0)
            .bottom(8.0)
            .left(20.0),
    )
    .width(Fill)
    .max_width(680);

    let body: Element<'_, Message> = if !state.loaded {
        centered_note("LOADING CONNECTIONS…", "Reading saved profiles.")
    } else if let Some(error) = &state.load_error {
        container(
            column![
                text("COULD NOT LOAD CONNECTIONS")
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(theme::TERRACOTTA),
                text(error.as_str())
                    .font(theme::MONO)
                    .size(11.0)
                    .color(theme::SUMI_INK)
                    .width(Fill),
            ]
            .spacing(8),
        )
        .padding(18)
        .max_width(560)
        .width(Fill)
        .style(theme::error_card)
        .into()
    } else {
        let filtered = state.filtered_profiles();
        if filtered.is_empty() {
            if state.profiles.is_empty() {
                centered_note(
                    "NO CONNECTIONS YET",
                    "Use + ADD CONNECTION to save your first MySQL server.",
                )
            } else {
                centered_note("NO CONNECTIONS FOUND", "Try a different search.")
            }
        } else {
            let mut cards = column![].spacing(10).width(Fill);
            for profile in filtered {
                cards = cards.push(connection_card(profile, state));
            }
            scrollable(
                container(cards)
                    .padding(
                        Padding::new(0.0)
                            .top(8.0)
                            .right(20.0)
                            .bottom(24.0)
                            .left(20.0),
                    )
                    .width(Fill)
                    .max_width(680),
            )
            .width(Fill)
            .height(Fill)
            .into()
        }
    };

    let body_wrapper = container(
        column![search_row, body]
            .width(Fill)
            .height(Fill)
            .max_width(680),
    )
    .width(Fill)
    .height(Fill)
    .align_x(Alignment::Center);

    container(
        column![header, hline(), body_wrapper]
            .width(Fill)
            .height(Fill),
    )
    .width(Fill)
    .height(Fill)
    .style(theme::app_background)
    .into()
}

fn connection_card<'a>(
    profile: &'a ConnectionProfile,
    state: &'a ConnectionsState,
) -> Element<'a, Message> {
    let testing = state.testing_saved.as_deref() == Some(profile.id.as_str());

    let mut details = format!("{}@{}:{}", profile.user, profile.host, profile.port);
    if let Some(database) = &profile.database {
        details.push_str(&format!(" · {}", database));
    }

    let open_area = button(
        row![
            container(
                text("DB")
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(theme::WOOD_ASH)
            )
            .width(40)
            .height(40)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(icon_tile),
            column![
                text(profile.name.as_str())
                    .font(theme::SANS_SEMIBOLD)
                    .size(14.0)
                    .color(theme::SUMI_INK),
                text(details)
                    .font(theme::MONO)
                    .size(10.5)
                    .color(theme::WOOD_ASH),
            ]
            .spacing(4)
            .width(Fill),
        ]
        .spacing(14)
        .align_y(Alignment::Center),
    )
    .on_press(Message::OpenConnection(profile.id.clone()))
    .style(theme::card_open_button)
    .padding(16)
    .width(Fill);

    let actions = row![
        small_action(
            if testing { "TESTING…" } else { "TEST" },
            theme::WOOD_ASH,
            (!testing).then(|| Message::TestSavedProfile(profile.id.clone())),
        ),
        small_action(
            "EDIT",
            theme::WOOD_ASH,
            Some(Message::EditConnection(profile.id.clone())),
        ),
        small_action(
            "DELETE",
            theme::TERRACOTTA,
            Some(Message::DeleteRequested(profile.id.clone())),
        ),
    ]
    .spacing(2)
    .align_y(Alignment::Center);

    container(row![open_area, actions].align_y(Alignment::Center))
        .width(Fill)
        .style(theme::connection_card)
        .into()
}

fn icon_tile(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(theme::WASHI_CREAM.into()),
        text_color: Some(theme::WOOD_ASH),
        border: Border {
            color: theme::DIVIDER_CLAY,
            width: theme::HAIRLINE,
            radius: theme::RADIUS.into(),
        },
        ..Default::default()
    }
}

fn small_action<'a>(
    label: &'a str,
    color: iced::Color,
    message: Option<Message>,
) -> Element<'a, Message> {
    button(text(label).font(theme::MONO_MEDIUM).size(9.0).color(color))
        .on_press_maybe(message)
        .style(theme::ghost_button)
        .padding([5, 8])
        .into()
}

// ---------------------------------------------------------------------------
// Create / edit form
// ---------------------------------------------------------------------------

fn form_page(form: &ConnectionForm) -> Element<'_, Message> {
    let back_button = button(
        text("← CONNECTIONS")
            .font(theme::MONO_MEDIUM)
            .size(9.5)
            .color(theme::WOOD_ASH),
    )
    .on_press_maybe((!form.saving).then_some(Message::FormBack))
    .style(theme::ghost_button)
    .padding([5, 10]);

    let mut header_row = row![
        back_button,
        text(form.title())
            .font(theme::MONO_BOLD)
            .size(13.0)
            .color(theme::SUMI_INK),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    header_row = header_row.push(Space::new().width(Length::Fill));
    if form.saving {
        header_row = header_row.push(
            text("SAVING…")
                .font(theme::MONO_MEDIUM)
                .size(9.5)
                .color(theme::WOOD_ASH),
        );
    }
    let header = container(header_row)
        .padding([0, 20])
        .height(52)
        .width(Fill)
        .style(theme::app_background);

    let name_input = text_input("e.g., Local Database", &form.name)
        .id(FORM_NAME_ID)
        .on_input(|value| Message::FormField(FormField::Name, value))
        .on_submit(Message::FormSubmit)
        .style(theme::input_style)
        .font(theme::SANS)
        .size(13.0)
        .padding([10, 12]);

    let host_input = text_input("127.0.0.1", &form.host)
        .id(FORM_HOST_ID)
        .on_input(|value| Message::FormField(FormField::Host, value))
        .on_submit(Message::FormSubmit)
        .style(theme::input_style)
        .font(theme::SANS)
        .size(13.0)
        .padding([10, 12]);

    let port_input = text_input("3306", &form.port)
        .id(FORM_PORT_ID)
        .on_input(|value| Message::FormField(FormField::Port, value))
        .on_submit(Message::FormSubmit)
        .style(theme::input_style)
        .font(theme::MONO)
        .size(13.0)
        .padding([10, 12]);

    let user_input = text_input("root", &form.user)
        .id(FORM_USER_ID)
        .on_input(|value| Message::FormField(FormField::User, value))
        .on_submit(Message::FormSubmit)
        .style(theme::input_style)
        .font(theme::SANS)
        .size(13.0)
        .padding([10, 12]);

    let password_placeholder = if form.is_edit() {
        if form.clear_saved_password {
            "Saved password will be removed on save"
        } else {
            "Leave blank to keep the saved password"
        }
    } else {
        "Leave blank if no password"
    };
    let password_input = text_input(password_placeholder, &form.password)
        .id(FORM_PASSWORD_ID)
        .secure(!form.show_password)
        .on_input(|value| Message::FormField(FormField::Password, value))
        .on_submit(Message::FormSubmit)
        .style(theme::input_style)
        .font(theme::SANS)
        .size(13.0)
        .padding([10, 12]);

    let database_input = text_input("Optional — server default", &form.database)
        .id(FORM_DATABASE_ID)
        .on_input(|value| Message::FormField(FormField::Database, value))
        .on_submit(Message::FormSubmit)
        .style(theme::input_style)
        .font(theme::SANS)
        .size(13.0)
        .padding([10, 12]);

    let mut password_controls = row![].spacing(4).align_y(Alignment::Center);
    if form.is_edit() {
        password_controls = password_controls.push(small_text_button(
            if form.clear_saved_password {
                "KEEP SAVED PASSWORD"
            } else {
                "CLEAR SAVED PASSWORD"
            },
            Message::FormToggleClearPassword,
            !form.saving,
        ));
    }
    password_controls = password_controls.push(small_text_button(
        if form.show_password { "HIDE" } else { "SHOW" },
        Message::FormToggleShowPassword,
        !form.saving,
    ));

    let mut content = column![
        section_label("DATABASE SERVER"),
        Space::new().height(Length::Fixed(10.0)),
        mysql_pill(),
        Space::new().height(Length::Fixed(26.0)),
        section_label("CONNECTION DETAILS"),
        Space::new().height(Length::Fixed(14.0)),
        labeled_field(
            "CONNECTION NAME",
            name_input.into(),
            form.errors.name.as_deref(),
            None,
        ),
        Space::new().height(Length::Fixed(14.0)),
        row![
            container(labeled_field(
                "HOST",
                host_input.into(),
                form.errors.host.as_deref(),
                None,
            ))
            .width(Fill),
            container(labeled_field(
                "PORT",
                port_input.into(),
                form.errors.port.as_deref(),
                None,
            ))
            .width(120),
        ]
        .spacing(12)
        .align_y(Alignment::Start),
        Space::new().height(Length::Fixed(14.0)),
        labeled_field(
            "USERNAME",
            user_input.into(),
            form.errors.user.as_deref(),
            None,
        ),
        Space::new().height(Length::Fixed(14.0)),
        labeled_field(
            "PASSWORD",
            password_input.into(),
            None,
            Some(password_controls.into()),
        ),
        Space::new().height(Length::Fixed(14.0)),
        labeled_field("DATABASE", database_input.into(), None, None),
        Space::new().height(Length::Fixed(20.0)),
    ]
    .width(Fill)
    .max_width(480);

    if let Some(test) = test_status(&form.test) {
        content = content
            .push(Space::new().height(Length::Fixed(4.0)))
            .push(test)
            .push(Space::new().height(Length::Fixed(4.0)));
    }

    if let Some(error) = &form.save_error {
        content = content
            .push(Space::new().height(Length::Fixed(4.0)))
            .push(
                container(
                    column![
                        text("COULD NOT SAVE CONNECTION")
                            .font(theme::MONO_MEDIUM)
                            .size(9.5)
                            .color(theme::TERRACOTTA),
                        text(error.as_str())
                            .font(theme::MONO)
                            .size(11.0)
                            .color(theme::SUMI_INK)
                            .width(Fill),
                    ]
                    .spacing(6),
                )
                .padding(12)
                .width(Fill)
                .style(theme::error_card),
            )
            .push(Space::new().height(Length::Fixed(4.0)));
    }

    let test_label = if form.test == ConnectionTest::Testing {
        "TESTING…"
    } else {
        "TEST CONNECTION"
    };
    let test_button = button(text(test_label).font(theme::MONO_MEDIUM).size(9.5).color(
        if form.busy() {
            theme::HINT
        } else {
            theme::SUMI_INK
        },
    ))
    .on_press_maybe((!form.busy()).then_some(Message::FormTest))
    .style(theme::outline_button)
    .padding([10, 16]);

    let submit_label = if form.saving {
        "SAVING…"
    } else if form.is_edit() {
        "SAVE CHANGES"
    } else {
        "CREATE CONNECTION"
    };
    let submit_button = button(
        text(submit_label)
            .font(theme::MONO_MEDIUM)
            .size(9.5)
            .color(theme::WHITE),
    )
    .on_press_maybe((!form.busy()).then_some(Message::FormSubmit))
    .style(theme::primary_button)
    .padding([10, 18]);

    content = content.push(Space::new().height(Length::Fixed(20.0))).push(
        row![test_button, Space::new().width(Length::Fill), submit_button,]
            .spacing(10)
            .align_y(Alignment::Center),
    );

    let scrolled = scrollable(
        container(content)
            .width(Fill)
            .align_x(Alignment::Center)
            .padding(
                Padding::new(0.0)
                    .top(24.0)
                    .right(24.0)
                    .bottom(32.0)
                    .left(24.0),
            ),
    )
    .width(Fill)
    .height(Fill);

    container(column![header, hline(), scrolled].width(Fill).height(Fill))
        .width(Fill)
        .height(Fill)
        .style(theme::app_background)
        .into()
}

fn labeled_field<'a>(
    label: &'static str,
    input: Element<'a, Message>,
    error: Option<&'a str>,
    right: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut label_row = row![text(label)
        .font(theme::MONO_MEDIUM)
        .size(9.0)
        .color(theme::WOOD_ASH)];
    if let Some(right) = right {
        label_row = label_row.push(Space::new().width(Length::Fill)).push(right);
    }

    let mut block = column![
        label_row.align_y(Alignment::Center),
        Space::new().height(Length::Fixed(6.0)),
        input,
    ]
    .width(Fill);

    if let Some(error) = error {
        block = block.push(Space::new().height(Length::Fixed(4.0))).push(
            text(error)
                .font(theme::SANS)
                .size(10.5)
                .color(theme::TERRACOTTA),
        );
    }
    block.into()
}

fn small_text_button(
    label: &'static str,
    message: Message,
    enabled: bool,
) -> Element<'static, Message> {
    button(
        text(label)
            .font(theme::MONO_MEDIUM)
            .size(8.0)
            .color(theme::WOOD_ASH),
    )
    .on_press_maybe(enabled.then_some(message))
    .style(theme::ghost_button)
    .padding([2, 6])
    .into()
}

fn section_label(label: &'static str) -> Element<'static, Message> {
    text(label)
        .font(theme::MONO_MEDIUM)
        .size(9.5)
        .color(theme::WOOD_ASH)
        .into()
}

fn mysql_pill() -> Element<'static, Message> {
    let dot = container(
        Space::new()
            .width(Length::Fixed(6.0))
            .height(Length::Fixed(6.0)),
    )
    .style(|_| container::Style {
        background: Some(theme::MUJI_RED.into()),
        border: Border {
            radius: 3.0.into(),
            ..Default::default()
        },
        ..Default::default()
    });

    container(
        row![
            dot,
            text("MySQL Server")
                .font(theme::SANS_SEMIBOLD)
                .size(12.5)
                .color(theme::SUMI_INK),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([9, 14])
    .style(|_| container::Style {
        background: Some(theme::KRAFT_SAND.into()),
        border: Border {
            color: theme::DIVIDER_CLAY,
            width: theme::HAIRLINE,
            radius: theme::RADIUS.into(),
        },
        ..Default::default()
    })
    .into()
}

fn test_status<'a>(test: &'a ConnectionTest) -> Option<Element<'a, Message>> {
    match test {
        ConnectionTest::Idle => None,
        ConnectionTest::Testing => {
            let line: Element<'a, Message> = row![
                text("●").size(8.0).color(theme::WOOD_ASH),
                text("TESTING CONNECTION…")
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(theme::WOOD_ASH),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into();
            Some(line)
        }
        ConnectionTest::Success(version) => Some(
            container(
                column![
                    row![
                        text("●").size(8.0).color(theme::MOSS_GREEN),
                        text("CONNECTED")
                            .font(theme::MONO_MEDIUM)
                            .size(9.5)
                            .color(theme::MOSS_GREEN),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    text(format!("MySQL {version}"))
                        .font(theme::MONO)
                        .size(11.0)
                        .color(theme::SUMI_INK),
                ]
                .spacing(6),
            )
            .padding(12)
            .width(Fill)
            .style(|_| container::Style {
                background: Some(theme::WHITE.into()),
                border: Border {
                    color: theme::MOSS_GREEN,
                    width: theme::HAIRLINE,
                    radius: theme::RADIUS.into(),
                },
                ..Default::default()
            })
            .into(),
        ),
        ConnectionTest::Error(error) => Some(
            container(
                column![
                    text("CONNECTION FAILED")
                        .font(theme::MONO_MEDIUM)
                        .size(9.5)
                        .color(theme::TERRACOTTA),
                    text(error.as_str())
                        .font(theme::MONO)
                        .size(11.0)
                        .color(theme::SUMI_INK)
                        .width(Fill),
                ]
                .spacing(6),
            )
            .padding(12)
            .width(Fill)
            .style(theme::error_card)
            .into(),
        ),
    }
}

// ---------------------------------------------------------------------------
// Modals
// ---------------------------------------------------------------------------

fn modal_layer<'a>(
    state: &'a ConnectionsState,
    modal: &'a ConnectionsModal,
) -> Element<'a, Message> {
    let card: Element<'a, Message> = match modal {
        ConnectionsModal::ConfirmDelete { name, .. } => {
            let deleting = state.deleting_profile.is_some();
            let deleting_line: Element<'a, Message> = if deleting {
                row![
                    text("●").size(8.0).color(theme::WOOD_ASH),
                    text("DELETING…")
                        .font(theme::MONO_MEDIUM)
                        .size(9.5)
                        .color(theme::WOOD_ASH),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
            } else {
                Space::new().width(Length::Fixed(0.0)).into()
            };
            let content = column![
                text("DELETE CONNECTION")
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(theme::TERRACOTTA),
                text(format!("Delete \"{name}\"?"))
                    .font(theme::SANS_SEMIBOLD)
                    .size(16.0)
                    .color(theme::SUMI_INK),
                text("The saved profile and its keyring password will be removed. This cannot be undone.")
                    .font(theme::SANS)
                    .size(12.5)
                    .color(theme::WOOD_ASH)
                    .width(Fill),
                Space::new().height(Length::Fixed(6.0)),
                deleting_line,
                row![
                    Space::new().width(Length::Fill),
                    button(
                        text("CANCEL")
                            .font(theme::MONO_MEDIUM)
                            .size(9.5)
                            .color(theme::WOOD_ASH),
                    )
                    .on_press_maybe((!deleting).then_some(Message::ModalDismiss))
                    .style(theme::ghost_button)
                    .padding([8, 14]),
                    button(
                        text(if deleting { "DELETING…" } else { "DELETE" })
                            .font(theme::MONO_MEDIUM)
                            .size(9.5)
                            .color(theme::WHITE),
                    )
                    .on_press_maybe((!deleting).then_some(Message::DeleteConfirmed))
                    .style(theme::danger_button)
                    .padding([8, 14]),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(10)
            .width(Fill);

            modal_card(content, 420.0)
        }
        ConnectionsModal::LegacyImport { summary } => {
            let importing = state.importing;
            let mut content = column![
                text("IMPORT LEGACY CONNECTIONS")
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(theme::WOOD_ASH),
                text(format!(
                    "Found {} saved connection{}",
                    summary.connection_count,
                    if summary.connection_count == 1 { "" } else { "s" }
                ))
                .font(theme::SANS_SEMIBOLD)
                .size(16.0)
                .color(theme::SUMI_INK),
                text("Grid can import them into the new config and move their passwords to the system keyring. The original file is backed up first, then rewritten without passwords.")
                    .font(theme::SANS)
                    .size(12.5)
                    .color(theme::WOOD_ASH)
                    .width(Fill),
                Space::new().height(Length::Fixed(4.0)),
                labeled_path("LEGACY FILE", summary.path.display().to_string()),
                labeled_path("BACKUP TO", summary.backup_path.display().to_string()),
                Space::new().height(Length::Fixed(4.0)),
            ]
            .spacing(10)
            .width(Fill);

            if importing {
                content = content.push(
                    row![
                        text("●").size(8.0).color(theme::WOOD_ASH),
                        text("IMPORTING…")
                            .font(theme::MONO_MEDIUM)
                            .size(9.5)
                            .color(theme::WOOD_ASH),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }

            if let Some(error) = &state.import_error {
                content = content.push(
                    container(
                        column![
                            text("IMPORT FAILED")
                                .font(theme::MONO_MEDIUM)
                                .size(9.5)
                                .color(theme::TERRACOTTA),
                            text(error.as_str())
                                .font(theme::MONO)
                                .size(11.0)
                                .color(theme::SUMI_INK)
                                .width(Fill),
                        ]
                        .spacing(6),
                    )
                    .padding(12)
                    .width(Fill)
                    .style(theme::error_card),
                );
            }

            content = content.push(
                row![
                    Space::new().width(Length::Fill),
                    button(
                        text("NOT NOW")
                            .font(theme::MONO_MEDIUM)
                            .size(9.5)
                            .color(theme::WOOD_ASH),
                    )
                    .on_press_maybe((!importing).then_some(Message::ModalDismiss))
                    .style(theme::ghost_button)
                    .padding([8, 14]),
                    button(
                        text(if importing { "IMPORTING…" } else { "IMPORT" })
                            .font(theme::MONO_MEDIUM)
                            .size(9.5)
                            .color(theme::WHITE),
                    )
                    .on_press_maybe((!importing).then_some(Message::ImportConfirm))
                    .style(theme::primary_button)
                    .padding([8, 14]),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );

            modal_card(content, 480.0)
        }
    };

    let backdrop = container(card)
        .width(Fill)
        .height(Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .padding(24)
        .style(theme::modal_backdrop);

    opaque(backdrop)
}

fn modal_card<'a>(
    content: impl Into<Element<'a, Message>>,
    max_width: f32,
) -> Element<'a, Message> {
    container(content.into())
        .padding(24)
        .width(Fill)
        .max_width(max_width)
        .style(theme::modal_card)
        .into()
}

fn labeled_path<'a>(label: &'static str, value: String) -> Element<'a, Message> {
    column![
        text(label)
            .font(theme::MONO_MEDIUM)
            .size(8.5)
            .color(theme::WOOD_ASH),
        text(value)
            .font(theme::MONO)
            .size(10.0)
            .color(theme::SUMI_INK)
            .width(Fill),
    ]
    .spacing(3)
    .width(Fill)
    .into()
}

fn centered_note(title: &'static str, hint: &'static str) -> Element<'static, Message> {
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
    .into()
}

fn hline() -> Element<'static, Message> {
    container(Space::new().width(Length::Fill).height(Length::Fixed(0.5)))
        .width(Fill)
        .height(Length::Fixed(0.5))
        .style(theme::hairline_fill)
        .into()
}
