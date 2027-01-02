//! Connections screen: saved list, create/edit form, delete confirmation,
//! and the one-time legacy import prompt.

use grid_core::ConnectionProfile;
use iced::widget::{
    button, column, container, mouse_area, opaque, row, scrollable, stack, text, text_input, Space,
};
use iced::{Alignment, Border, Element, Fill, Length, Padding, Theme};

use crate::app::Message;
use crate::state::connections::{
    ConnectionForm, ConnectionTest, ConnectionsModal, ConnectionsState, FormField,
};
use crate::theme::{self, Tokens};
use crate::ui::icons::{icon, Icon};

pub const FORM_NAME_ID: &str = "connection-form-name";
const FORM_HOST_ID: &str = "connection-form-host";
const FORM_PORT_ID: &str = "connection-form-port";
const FORM_USER_ID: &str = "connection-form-user";
const FORM_PASSWORD_ID: &str = "connection-form-password";
const FORM_DATABASE_ID: &str = "connection-form-database";
const SEARCH_ID: &str = "connections-search";

pub fn view<'a>(state: &'a ConnectionsState, theme: &Theme) -> Element<'a, Message> {
    let t = Tokens::for_theme(theme);
    let base: Element<'_, Message> = match &state.form {
        Some(form) => form_page(form, t),
        None => list_page(state, t),
    };

    match &state.modal {
        Some(modal) => stack![base, modal_layer(state, modal, t)]
            .width(Fill)
            .height(Fill)
            .into(),
        None => base,
    }
}

// ---------------------------------------------------------------------------
// Connections list
// ---------------------------------------------------------------------------

fn list_page<'a>(state: &'a ConnectionsState, t: &'static Tokens) -> Element<'a, Message> {
    // Flutter parity (Stage 4.1): plain-text action with a leading `+`
    // icon, pinned to the AppBar's right edge — not a filled button.
    let add_button = button(
        row![
            icon(Icon::Add, 16.0, t.sumi_ink),
            text("ADD CONNECTION")
                .font(theme::SANS_SEMIBOLD)
                .size(11.0)
                .color(t.sumi_ink),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::AddConnection)
    .style(theme::ghost_button)
    .padding([8, 16]);

    // Flutter AppBar: centered title with the action at the right edge.
    // Equal `Fill` sides keep the title centered whatever the button's
    // width is.
    let header = container(
        row![
            container(Space::new()).width(Fill),
            text("CONNECTIONS")
                .font(theme::MONO_BOLD)
                .size(14.0)
                .color(t.sumi_ink),
            container(add_button).width(Fill).align_x(Alignment::End),
        ]
        .align_y(Alignment::Center),
    )
    .padding([0, 12])
    .height(56)
    .width(Fill)
    .style(theme::app_background);

    // Flutter parity (Stage 4.2): search icon as a prefix and a clear
    // `×` as a suffix, both inside the field. Iced's `text_input` has no
    // adornments, so the icons are overlay layers in a `stack` (the same
    // technique Stage 5 reuses). The input keeps permanent side padding
    // for both icons so typed text never shifts when the clear button
    // appears.
    let search_pad = Padding::new(0.0)
        .left(38.0)
        .right(36.0)
        .top(10.0)
        .bottom(10.0);
    let search_input = text_input("Search connections...", &state.search)
        .id(SEARCH_ID)
        .on_input(Message::SearchChanged)
        .style(theme::search_input_style)
        .font(theme::SANS)
        .size(13.0)
        .padding(search_pad)
        .width(Fill);
    let mut search_layers: Vec<Element<'_, Message>> = vec![
        search_input.into(),
        container(icon(Icon::Search, 16.0, t.wood_ash))
            .height(Fill)
            .align_y(Alignment::Center)
            .padding(Padding::new(0.0).left(12.0))
            .into(),
    ];
    if !state.search.is_empty() {
        search_layers.push(
            container(
                button(icon(Icon::Clear, 14.0, t.wood_ash))
                    .on_press(Message::ClearSearch)
                    .style(theme::ghost_button)
                    .padding(6),
            )
            .width(Fill)
            .height(Fill)
            .align_x(Alignment::End)
            .align_y(Alignment::Center)
            .padding(Padding::new(0.0).right(6.0))
            .into(),
        );
    }
    let search_row = container(stack(search_layers).width(Fill))
        .padding([16, 20])
        .width(Fill)
        .max_width(600);

    let body: Element<'_, Message> = if !state.loaded {
        centered_note("LOADING CONNECTIONS…", "Reading saved profiles.", t)
    } else if let Some(error) = &state.load_error {
        container(
            column![
                text("COULD NOT LOAD CONNECTIONS")
                    .font(theme::MONO_MEDIUM)
                    .size(10.0)
                    .color(t.terracotta),
                text(error.as_str())
                    .font(theme::MONO)
                    .size(11.0)
                    .color(t.sumi_ink)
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
                    t,
                )
            } else {
                centered_note("NO CONNECTIONS FOUND", "Try a different search.", t)
            }
        } else {
            let mut cards = column![].spacing(12).width(Fill);
            for profile in filtered {
                cards = cards.push(connection_card(profile, state, t));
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
                    .max_width(600),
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
            .max_width(600),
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
    t: &'a Tokens,
) -> Element<'a, Message> {
    let profile_id = profile.id.as_str();
    let testing = state.testing_saved.as_deref() == Some(profile_id);
    let hovered = state.hovered_profile.as_deref() == Some(profile_id);
    let menu_open = state.open_menu_profile.as_deref() == Some(profile_id);

    let mut details = format!("{}@{}:{}", profile.user, profile.host, profile.port);
    if let Some(database) = &profile.database {
        details.push_str(&format!(" · {}", database));
    }

    let open_area = button(
        row![
            container(icon(Icon::DnsOutlined, 18.0, t.wood_ash))
                .width(40)
                .height(40)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(icon_tile),
            column![
                text(profile.name.as_str())
                    .font(theme::SANS_SEMIBOLD)
                    .size(14.0)
                    .color(t.sumi_ink),
                // Flutter detail line is sans (Stage 4.4 font mapping);
                // it was mono in the pre-parity Iced screen.
                text(details).font(theme::SANS).size(11.0).color(t.wood_ash),
            ]
            .spacing(4)
            .width(Fill),
        ]
        .spacing(16)
        .align_y(Alignment::Center),
    )
    .on_press(Message::OpenConnection(profile.id.clone()))
    .style(theme::card_open_button)
    .padding(16)
    .width(Fill);

    // Flutter parity (Stage 4.3): the `⋯` menu button only appears on
    // hover (it always occupies its place, like Flutter's `Opacity`).
    // It stays visible while its menu is open or a test is running.
    // Test is an Iced addition with no Flutter counterpart; it lives in
    // the same menu so it stays discoverable.
    let menu_button: Element<'_, Message> = if hovered || menu_open || testing {
        button(icon(Icon::MoreHoriz, 20.0, t.wood_ash))
            .on_press(Message::ConnectionMenuToggled(profile.id.clone()))
            .style(theme::ghost_button)
            .padding([6, 8])
            .into()
    } else {
        Space::new()
            .width(Length::Fixed(36.0))
            .height(Length::Fixed(32.0))
            .into()
    };

    let mut card_column =
        column![row![open_area, menu_button].align_y(Alignment::Center),].width(Fill);

    if menu_open {
        card_column = card_column.push(
            container(
                container(
                    column![
                        card_menu_entry(
                            "Edit",
                            t.sumi_ink,
                            Some(Message::EditConnection(profile.id.clone())),
                        ),
                        card_menu_entry(
                            if testing { "Testing…" } else { "Test" },
                            if testing { t.hint } else { t.sumi_ink },
                            (!testing).then(|| Message::TestSavedProfile(profile.id.clone())),
                        ),
                        card_menu_entry(
                            "Delete",
                            t.terracotta,
                            Some(Message::DeleteRequested(profile.id.clone())),
                        ),
                    ]
                    .spacing(2)
                    .padding([4, 0]),
                )
                .width(160)
                .style(move |theme| {
                    let t = Tokens::for_theme(theme);
                    container::Style {
                        background: Some(t.white.into()),
                        text_color: Some(t.sumi_ink),
                        border: Border {
                            color: t.divider_clay,
                            width: t.hairline,
                            radius: t.radius.into(),
                        },
                        ..Default::default()
                    }
                }),
            )
            .width(Fill)
            .align_x(Alignment::End)
            .padding(Padding::new(0.0).top(8.0).right(8.0).bottom(8.0)),
        );
    }

    let card = container(card_column)
        .width(Fill)
        .style(theme::connection_card);

    mouse_area(card)
        .on_enter(Message::ConnectionCardHovered(profile.id.clone()))
        .on_exit(Message::ConnectionCardUnhovered(profile.id.clone()))
        .into()
}

fn card_menu_entry<'a>(
    label: &'a str,
    color: iced::Color,
    message: Option<Message>,
) -> Element<'a, Message> {
    button(
        text(label)
            .font(theme::SANS)
            .size(13.0)
            .color(color)
            .width(Fill),
    )
    .on_press_maybe(message)
    .style(theme::ghost_button)
    .padding([8, 12])
    .width(Fill)
    .into()
}

fn icon_tile(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.washi_cream.into()),
        text_color: Some(t.wood_ash),
        border: Border {
            color: t.divider_clay,
            width: t.hairline,
            radius: t.radius.into(),
        },
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Create / edit form
// ---------------------------------------------------------------------------

fn form_page<'a>(form: &'a ConnectionForm, t: &'a Tokens) -> Element<'a, Message> {
    let back_button = button(
        text("← CONNECTIONS")
            .font(theme::MONO_MEDIUM)
            .size(9.5)
            .color(t.wood_ash),
    )
    .on_press_maybe((!form.saving).then_some(Message::FormBack))
    .style(theme::ghost_button)
    .padding([5, 10]);

    let mut header_row = row![
        back_button,
        text(form.title())
            .font(theme::MONO_BOLD)
            .size(13.0)
            .color(t.sumi_ink),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    header_row = header_row.push(Space::new().width(Length::Fill));
    if form.saving {
        header_row = header_row.push(
            text("SAVING…")
                .font(theme::MONO_MEDIUM)
                .size(9.5)
                .color(t.wood_ash),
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
            t,
        ));
    }
    password_controls = password_controls.push(small_text_button(
        if form.show_password { "HIDE" } else { "SHOW" },
        Message::FormToggleShowPassword,
        !form.saving,
        t,
    ));

    let mut content = column![
        section_label("DATABASE SERVER", t),
        Space::new().height(Length::Fixed(10.0)),
        mysql_pill(t),
        Space::new().height(Length::Fixed(26.0)),
        section_label("CONNECTION DETAILS", t),
        Space::new().height(Length::Fixed(14.0)),
        labeled_field(
            "CONNECTION NAME",
            name_input.into(),
            form.errors.name.as_deref(),
            None,
            t,
        ),
        Space::new().height(Length::Fixed(14.0)),
        row![
            container(labeled_field(
                "HOST",
                host_input.into(),
                form.errors.host.as_deref(),
                None,
                t,
            ))
            .width(Fill),
            container(labeled_field(
                "PORT",
                port_input.into(),
                form.errors.port.as_deref(),
                None,
                t,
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
            t,
        ),
        Space::new().height(Length::Fixed(14.0)),
        labeled_field(
            "PASSWORD",
            password_input.into(),
            None,
            Some(password_controls.into()),
            t,
        ),
        Space::new().height(Length::Fixed(14.0)),
        labeled_field("DATABASE", database_input.into(), None, None, t),
        Space::new().height(Length::Fixed(20.0)),
    ]
    .width(Fill)
    .max_width(480);

    if let Some(test) = test_status(&form.test, t) {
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
                            .color(t.terracotta),
                        text(error.as_str())
                            .font(theme::MONO)
                            .size(11.0)
                            .color(t.sumi_ink)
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
    let test_button = button(
        text(test_label)
            .font(theme::MONO_MEDIUM)
            .size(9.5)
            .color(if form.busy() { t.hint } else { t.sumi_ink }),
    )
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
            .color(t.white),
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
    t: &Tokens,
) -> Element<'a, Message> {
    let mut label_row = row![text(label)
        .font(theme::MONO_MEDIUM)
        .size(9.0)
        .color(t.wood_ash)];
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
        block = block
            .push(Space::new().height(Length::Fixed(4.0)))
            .push(text(error).font(theme::SANS).size(10.5).color(t.terracotta));
    }
    block.into()
}

fn small_text_button(
    label: &'static str,
    message: Message,
    enabled: bool,
    t: &Tokens,
) -> Element<'static, Message> {
    button(
        text(label)
            .font(theme::MONO_MEDIUM)
            .size(8.0)
            .color(t.wood_ash),
    )
    .on_press_maybe(enabled.then_some(message))
    .style(theme::ghost_button)
    .padding([2, 6])
    .into()
}

fn section_label(label: &'static str, t: &Tokens) -> Element<'static, Message> {
    text(label)
        .font(theme::MONO_MEDIUM)
        .size(9.5)
        .color(t.wood_ash)
        .into()
}

fn mysql_pill(t: &Tokens) -> Element<'static, Message> {
    let t = *t;
    let dot = icon(Icon::Circle, 6.0, t.muji_red);

    container(
        row![
            dot,
            text("MySQL Server")
                .font(theme::SANS_SEMIBOLD)
                .size(12.5)
                .color(t.sumi_ink),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([9, 14])
    .style(move |_| container::Style {
        background: Some(t.kraft_sand.into()),
        border: Border {
            color: t.divider_clay,
            width: t.hairline,
            radius: t.radius.into(),
        },
        ..Default::default()
    })
    .into()
}

fn test_status<'a>(test: &'a ConnectionTest, t: &'a Tokens) -> Option<Element<'a, Message>> {
    match test {
        ConnectionTest::Idle => None,
        ConnectionTest::Testing => {
            let line: Element<'a, Message> = row![
                icon(Icon::Circle, 10.0, t.wood_ash),
                text("TESTING CONNECTION…")
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(t.wood_ash),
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
                        icon(Icon::CheckCircle, 14.0, t.moss_green),
                        text("CONNECTED")
                            .font(theme::MONO_MEDIUM)
                            .size(9.5)
                            .color(t.moss_green),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    text(format!("MySQL {version}"))
                        .font(theme::MONO)
                        .size(11.0)
                        .color(t.sumi_ink),
                ]
                .spacing(6),
            )
            .padding(12)
            .width(Fill)
            .style(|_| container::Style {
                background: Some(t.white.into()),
                border: Border {
                    color: t.moss_green,
                    width: t.hairline,
                    radius: t.radius.into(),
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
                        .color(t.terracotta),
                    text(error.as_str())
                        .font(theme::MONO)
                        .size(11.0)
                        .color(t.sumi_ink)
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
    t: &'a Tokens,
) -> Element<'a, Message> {
    let card: Element<'a, Message> = match modal {
        ConnectionsModal::ConfirmDelete { name, .. } => {
            let deleting = state.deleting_profile.is_some();
            let deleting_line: Element<'a, Message> = if deleting {
                row![
                    icon(Icon::Circle, 10.0, t.wood_ash),
                    text("DELETING…")
                        .font(theme::MONO_MEDIUM)
                        .size(9.5)
                        .color(t.wood_ash),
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
                    .color(t.terracotta),
                text(format!("Delete \"{name}\"?"))
                    .font(theme::SANS_SEMIBOLD)
                    .size(16.0)
                    .color(t.sumi_ink),
                text("The saved profile and its keyring password will be removed. This cannot be undone.")
                    .font(theme::SANS)
                    .size(12.5)
                    .color(t.wood_ash)
                    .width(Fill),
                Space::new().height(Length::Fixed(6.0)),
                deleting_line,
                row![
                    Space::new().width(Length::Fill),
                    button(
                        text("CANCEL")
                            .font(theme::MONO_MEDIUM)
                            .size(9.5)
                            .color(t.wood_ash),
                    )
                    .on_press_maybe((!deleting).then_some(Message::ModalDismiss))
                    .style(theme::ghost_button)
                    .padding([8, 14]),
                    button(
                        text(if deleting { "DELETING…" } else { "DELETE" })
                            .font(theme::MONO_MEDIUM)
                            .size(9.5)
                            .color(t.white),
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
                    .color(t.wood_ash),
                text(format!(
                    "Found {} saved connection{}",
                    summary.connection_count,
                    if summary.connection_count == 1 { "" } else { "s" }
                ))
                .font(theme::SANS_SEMIBOLD)
                .size(16.0)
                .color(t.sumi_ink),
                text("Grid can import them into the new config and move their passwords to the system keyring. The original file is backed up first, then rewritten without passwords.")
                    .font(theme::SANS)
                    .size(12.5)
                    .color(t.wood_ash)
                    .width(Fill),
                Space::new().height(Length::Fixed(4.0)),
                labeled_path("LEGACY FILE", summary.path.display().to_string(), t),
                labeled_path("BACKUP TO", summary.backup_path.display().to_string(), t),
                Space::new().height(Length::Fixed(4.0)),
            ]
            .spacing(10)
            .width(Fill);

            if importing {
                content = content.push(
                    row![
                        icon(Icon::Circle, 10.0, t.wood_ash),
                        text("IMPORTING…")
                            .font(theme::MONO_MEDIUM)
                            .size(9.5)
                            .color(t.wood_ash),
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
                                .color(t.terracotta),
                            text(error.as_str())
                                .font(theme::MONO)
                                .size(11.0)
                                .color(t.sumi_ink)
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
                            .color(t.wood_ash),
                    )
                    .on_press_maybe((!importing).then_some(Message::ModalDismiss))
                    .style(theme::ghost_button)
                    .padding([8, 14]),
                    button(
                        text(if importing { "IMPORTING…" } else { "IMPORT" })
                            .font(theme::MONO_MEDIUM)
                            .size(9.5)
                            .color(t.white),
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

fn labeled_path<'a>(label: &'static str, value: String, t: &Tokens) -> Element<'a, Message> {
    column![
        text(label)
            .font(theme::MONO_MEDIUM)
            .size(8.5)
            .color(t.wood_ash),
        text(value)
            .font(theme::MONO)
            .size(10.0)
            .color(t.sumi_ink)
            .width(Fill),
    ]
    .spacing(3)
    .width(Fill)
    .into()
}

fn centered_note(title: &'static str, hint: &'static str, t: &Tokens) -> Element<'static, Message> {
    container(
        column![
            text(title)
                .font(theme::MONO_MEDIUM)
                .size(10.0)
                .color(t.wood_ash),
            text(hint).font(theme::SANS).size(12.5).color(t.wood_ash),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    fn profile(id: &str) -> ConnectionProfile {
        ConnectionProfile {
            id: id.to_string(),
            name: "local".to_string(),
            host: "127.0.0.1".to_string(),
            port: 3306,
            user: "root".to_string(),
            database: Some("app".to_string()),
        }
    }

    #[test]
    fn list_page_constructs_in_every_card_state() {
        let theme = theme::muji();
        for state in [
            ConnectionsState::default(),
            ConnectionsState {
                loaded: true,
                profiles: vec![profile("p1")],
                ..Default::default()
            },
            ConnectionsState {
                loaded: true,
                profiles: vec![profile("p1")],
                search: "loc".to_string(),
                hovered_profile: Some("p1".to_string()),
                ..Default::default()
            },
            ConnectionsState {
                loaded: true,
                profiles: vec![profile("p1")],
                open_menu_profile: Some("p1".to_string()),
                ..Default::default()
            },
            ConnectionsState {
                loaded: true,
                profiles: vec![profile("p1")],
                testing_saved: Some("p1".to_string()),
                open_menu_profile: Some("p1".to_string()),
                ..Default::default()
            },
        ] {
            let _ = view(&state, &theme);
        }
    }

    #[test]
    fn form_and_modals_construct() {
        let theme = theme::muji();
        let mut form = ConnectionForm::edit(&profile("p1"));
        form.test = ConnectionTest::Success("8.0.36".to_string());
        let _ = view(
            &ConnectionsState {
                form: Some(form),
                ..Default::default()
            },
            &theme,
        );
        let _ = view(
            &ConnectionsState {
                loaded: true,
                profiles: vec![profile("p1")],
                modal: Some(ConnectionsModal::ConfirmDelete {
                    profile_id: "p1".to_string(),
                    name: "local".to_string(),
                }),
                deleting_profile: Some("p1".to_string()),
                ..Default::default()
            },
            &theme,
        );
    }
}
