//! Table browser: toolbar, filter bar, iced_table grid, pagination footer,
//! schema inspector modal, and filter SQL export modal.

use std::fmt;

use grid_core::{CellValue, FilterOperator, QueryResult};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{
    button, column, container, mouse_area, opaque, pick_list, row, scrollable, text, text_input,
    tooltip, Space,
};
use iced::{alignment, mouse, Alignment, Element, Fill, Length, Padding, Theme};
use iced_table::table;

use crate::app::Message;
use crate::state::table::{
    add_row_field_id, inline_edit_input_id, AddRowState, CellPosition, DeleteConfirmState,
    ExportState, ExportStatus, GridColumn, GridColumnKind, InlineEditSnapshot, InlineEditState,
    InspectorQueryState, InspectorState, InspectorTab, TableMessage, TableTabState,
    MIN_COLUMN_WIDTH,
};
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OperatorChoice(FilterOperator);

impl fmt::Display for OperatorChoice {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0.label())
    }
}

// ---------------------------------------------------------------------------
// iced_table column model
// ---------------------------------------------------------------------------

impl<'a> table::Column<'a, Message, Theme, iced::Renderer> for GridColumn {
    type Row = Vec<CellValue>;

    fn header(&'a self, _col_index: usize) -> Element<'a, Message> {
        match &self.kind {
            GridColumnKind::Select => {
                let all_selected = self.selection.all_selected;
                let some_selected = self.selection.some_selected;
                let mark = if all_selected {
                    "✓"
                } else if some_selected {
                    "–"
                } else {
                    ""
                };
                container(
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
                    .on_press(Message::Table(TableMessage::ToggleAllRows))
                    .style(theme::checkbox_button(all_selected || some_selected))
                    .padding(0),
                )
                .width(Fill)
                .align_x(Alignment::Center)
                .into()
            }
            GridColumnKind::Data { name, type_name } => {
                let label_color = if self.sorted.is_some() {
                    theme::MUJI_RED
                } else {
                    theme::WOOD_ASH
                };
                let max_chars = max_chars_for_width(self.width);
                let label = truncate(&name.to_uppercase(), max_chars);

                let mut content = row![text(label)
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(label_color)
                    .wrapping(iced::widget::text::Wrapping::None)]
                .spacing(4)
                .align_y(Alignment::Center);

                if let Some(ascending) = self.sorted {
                    content = content.push(
                        text(if ascending { "↑" } else { "↓" })
                            .font(theme::MONO_MEDIUM)
                            .size(10.0)
                            .color(theme::MUJI_RED),
                    );
                }

                let sort_index = self.data_index.unwrap_or(0);
                let sort_button = button(content)
                    .on_press(Message::Table(TableMessage::SortColumn(sort_index)))
                    .style(theme::table_header_button)
                    .padding([2, 0])
                    .width(Fill);

                tooltip(
                    sort_button,
                    tooltip_box(format!("{name} · {type_name}")),
                    tooltip::Position::Bottom,
                )
                .into()
            }
        }
    }

    fn cell(
        &'a self,
        _col_index: usize,
        row_index: usize,
        row: &'a Self::Row,
    ) -> Element<'a, Message> {
        match &self.kind {
            GridColumnKind::Select => {
                let selected = self.selection.rows.get(row_index).copied().unwrap_or(false);
                container(
                    button(
                        container(
                            text(if selected { "✓" } else { "" })
                                .font(theme::MONO_BOLD)
                                .size(10.0)
                                .color(theme::WHITE),
                        )
                        .width(Length::Fixed(16.0))
                        .height(Length::Fixed(16.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::Table(TableMessage::ToggleRow(row_index)))
                    .style(theme::checkbox_button(selected))
                    .padding(0),
                )
                .width(Fill)
                .align_x(Alignment::Center)
                .into()
            }
            GridColumnKind::Data { .. } => {
                let data_index = self.data_index.unwrap_or(0);
                let Some(cell) = row.get(data_index) else {
                    return text("").into();
                };

                if let Some(editing) = self
                    .selection
                    .editing
                    .as_ref()
                    .filter(|edit| edit.row == row_index && edit.col == data_index)
                {
                    return inline_editor_cell(editing, row_index, data_index, self.width);
                }

                let row_selected = self.selection.rows.get(row_index).copied().unwrap_or(false);
                let cell_selected = self.selection.cell
                    == Some(CellPosition {
                        row: row_index,
                        col: data_index,
                    });
                let max_chars = max_chars_for_width(self.width);
                let full_display = cell.display();
                let truncated = full_display.chars().count() > max_chars;

                let value: Element<'a, Message> = match cell {
                    CellValue::Null => text("NULL")
                        .font(theme::MONO)
                        .size(10.5)
                        .color(theme::WOOD_ASH)
                        .into(),
                    CellValue::Bytes(_) => container(
                        text("BLOB")
                            .font(theme::MONO_MEDIUM)
                            .size(9.0)
                            .color(theme::SUMI_INK),
                    )
                    .padding([2, 6])
                    .style(theme::blob_pill)
                    .into(),
                    CellValue::Int(_)
                    | CellValue::UInt(_)
                    | CellValue::Float(_)
                    | CellValue::Decimal(_) => container(
                        text(truncate(&full_display, max_chars))
                            .font(theme::MONO)
                            .size(11.0)
                            .color(theme::SUMI_INK)
                            .wrapping(iced::widget::text::Wrapping::None),
                    )
                    .width(Fill)
                    .align_x(alignment::Horizontal::Right)
                    .into(),
                    CellValue::Date(_) | CellValue::DateTime(_) | CellValue::Time(_) => {
                        text(truncate(&full_display, max_chars))
                            .font(theme::MONO)
                            .size(10.5)
                            .color(theme::WOOD_ASH)
                            .wrapping(iced::widget::text::Wrapping::None)
                            .into()
                    }
                    _ => text(truncate(&full_display, max_chars))
                        .font(theme::SANS)
                        .size(12.0)
                        .color(theme::SUMI_INK)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .into(),
                };

                let content: Element<'a, Message> =
                    if truncated && !matches!(cell, CellValue::Bytes(_)) {
                        tooltip(
                            container(value).width(Fill),
                            tooltip_box(full_display),
                            tooltip::Position::Top,
                        )
                        .into()
                    } else {
                        value
                    };

                let inner = container(content)
                    .width(Fill)
                    .padding([4, 6])
                    .style(move |theme| {
                        if cell_selected {
                            theme::table_cell_selected(theme)
                        } else if row_selected {
                            theme::table_row_selected(theme)
                        } else {
                            iced::widget::container::Style::default()
                        }
                    });

                mouse_area(inner)
                    .on_press(Message::Table(TableMessage::SelectCell {
                        row: row_index,
                        col: data_index,
                    }))
                    .interaction(mouse::Interaction::Pointer)
                    .into()
            }
        }
    }

    fn width(&self) -> f32 {
        self.width
    }

    fn resize_offset(&self) -> Option<f32> {
        self.resize_offset
    }
}

fn inline_editor_cell<'a>(
    editing: &InlineEditSnapshot,
    row: usize,
    col: usize,
    width: f32,
) -> Element<'a, Message> {
    let input_height = 22.0;
    let _ = width;
    let input = text_input(
        if editing.set_null { "NULL" } else { "" },
        editing.input.as_str(),
    )
    .id(inline_edit_input_id(row, col))
    .on_input(|value| Message::Table(TableMessage::InlineEditInput(value)))
    .on_submit(Message::Table(TableMessage::InlineEditSubmit))
    .style(theme::input_style)
    .font(theme::MONO)
    .size(10.5)
    .padding([3, 5])
    .width(Fill);

    let null_label = if editing.set_null { "VALUE" } else { "NULL" };
    let null_button = button(text(null_label).font(theme::MONO_MEDIUM).size(7.5).color(
        if editing.set_null {
            theme::MUJI_RED
        } else {
            theme::WOOD_ASH
        },
    ))
    .on_press_maybe((!editing.saving).then_some(Message::Table(TableMessage::InlineEditToggleNull)))
    .style(theme::ghost_button)
    .padding([2, 4]);

    container(
        row![input, null_button]
            .spacing(2)
            .align_y(Alignment::Center)
            .height(Length::Fixed(input_height)),
    )
    .width(Fill)
    .padding([2, 3])
    .style(theme::table_cell_selected)
    .into()
}

pub(crate) fn max_chars_for_width(width: f32) -> usize {
    (((width.max(MIN_COLUMN_WIDTH) - 24.0) / 7.2).floor() as usize).max(4)
}

pub(crate) fn truncate(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    let mut out: String = value.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

pub(crate) fn tooltip_box<'a>(value: String) -> Element<'a, Message> {
    container(text(value).font(theme::MONO).size(10.0).color(theme::WHITE))
        .padding([5, 8])
        .max_width(420.0)
        .style(theme::tooltip_box)
        .into()
}

fn table_sync(offset: iced::widget::scrollable::AbsoluteOffset) -> Message {
    Message::Table(TableMessage::Synced(
        iced::widget::scrollable::AbsoluteOffset {
            x: offset.x,
            y: 0.0,
        },
    ))
}

fn table_resize(column: usize, delta: f32) -> Message {
    Message::Table(TableMessage::ResizeColumn(column, delta))
}

// ---------------------------------------------------------------------------
// Main table view
// ---------------------------------------------------------------------------

pub fn view(table: &TableTabState) -> Element<'_, Message> {
    let mut content = column![toolbar(table), hline()].width(Fill).height(Fill);

    if table.show_filter_bar {
        content = content.push(filter_bar(table)).push(hline());
    }

    content
        .push(grid_section(table))
        .push(hline())
        .push(footer(table))
        .into()
}

fn toolbar(table: &TableTabState) -> Element<'_, Message> {
    let title = format!(
        "DATABASE: {} > TABLE: {}",
        table.database.to_uppercase(),
        table.table.to_uppercase()
    );

    let mut left = row![text(title)
        .font(theme::MONO_MEDIUM)
        .size(9.5)
        .color(theme::WOOD_ASH)
        .wrapping(iced::widget::text::Wrapping::None)]
    .spacing(10)
    .align_y(Alignment::Center);

    let selected = table.selection_count();
    if selected > 0 {
        left = left.push(
            text(format!("{selected} SELECTED"))
                .font(theme::MONO_BOLD)
                .size(9.0)
                .color(theme::TERRACOTTA),
        );
    }

    let has_filters = table.has_active_filters();
    let active_filters = table.active_filter_count();
    let mut filter_content =
        row![text("FILTER")
            .font(theme::MONO_MEDIUM)
            .size(9.0)
            .color(if has_filters {
                theme::MUJI_RED
            } else {
                theme::SUMI_INK
            })]
        .spacing(5)
        .align_y(Alignment::Center);
    if active_filters > 0 {
        filter_content = filter_content.push(
            container(
                text(active_filters.to_string())
                    .font(theme::MONO_BOLD)
                    .size(8.0)
                    .color(theme::WHITE),
            )
            .padding([1, 5])
            .style(theme::active_badge),
        );
    }

    let filter_button = button(filter_content)
        .on_press(Message::Table(TableMessage::ToggleFilterBar))
        .style(theme::outline_button)
        .padding([6, 10]);

    let export_enabled = has_filters;
    let copy_all_enabled = table.result.is_some();
    let copy_selection_enabled = table.has_selection();
    let add_row_enabled = table.can_add_row();
    let delete_enabled = table.can_delete_selected();

    container(
        row![
            container(left).width(Fill).clip(true),
            filter_button,
            toolbar_button(
                "+ ADD ROW",
                add_row_enabled,
                false,
                Message::Table(TableMessage::OpenAddRow),
            ),
            toolbar_danger_button(
                "DELETE",
                delete_enabled,
                Message::Table(TableMessage::OpenDeleteConfirm),
            ),
            toolbar_button(
                "EXPORT SQL",
                export_enabled,
                false,
                Message::Table(TableMessage::OpenExport),
            ),
            toolbar_button(
                "SCHEMA",
                true,
                false,
                Message::Table(TableMessage::OpenInspector),
            ),
            toolbar_button(
                "COPY ALL",
                copy_all_enabled,
                false,
                Message::Table(TableMessage::CopyAll),
            ),
            toolbar_button(
                "COPY",
                copy_selection_enabled,
                false,
                Message::Table(TableMessage::CopySelection),
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([8, 16])
    .height(Length::Fixed(44.0))
    .width(Fill)
    .align_y(Alignment::Center)
    .style(theme::app_background)
    .into()
}

fn toolbar_button(
    label: &'static str,
    enabled: bool,
    active: bool,
    message: Message,
) -> Element<'static, Message> {
    let color = if !enabled {
        theme::HINT
    } else if active {
        theme::MUJI_RED
    } else {
        theme::SUMI_INK
    };
    button(text(label).font(theme::MONO_MEDIUM).size(9.0).color(color))
        .on_press_maybe(enabled.then_some(message))
        .style(theme::outline_button)
        .padding([6, 10])
        .into()
}

fn toolbar_danger_button(
    label: &'static str,
    enabled: bool,
    message: Message,
) -> Element<'static, Message> {
    let color = if enabled {
        theme::TERRACOTTA
    } else {
        theme::HINT
    };
    button(text(label).font(theme::MONO_MEDIUM).size(9.0).color(color))
        .on_press_maybe(enabled.then_some(message))
        .style(theme::outline_button)
        .padding([6, 10])
        .into()
}

fn filter_bar(table: &TableTabState) -> Element<'_, Message> {
    let columns: Vec<String> = table
        .result
        .as_ref()
        .map(|result| result.columns.iter().map(|col| col.name.clone()).collect())
        .unwrap_or_default();

    let mut header = row![text("FILTER RULES")
        .font(theme::MONO_BOLD)
        .size(9.0)
        .color(theme::WOOD_ASH)]
    .align_y(Alignment::Center);
    header = header.push(Space::new().width(Length::Fill));
    if !table.filters.is_empty() {
        header = header.push(
            button(
                text("CLEAR ALL")
                    .font(theme::MONO_MEDIUM)
                    .size(9.0)
                    .color(theme::TERRACOTTA),
            )
            .on_press(Message::Table(TableMessage::FilterClear))
            .style(theme::outline_button)
            .padding([6, 10]),
        );
    }

    let mut content = column![header].spacing(10).width(Fill);

    if !table.filters.is_empty() {
        let mut filter_rows = column![].spacing(8).width(Fill);
        for (index, filter) in table.filters.iter().enumerate() {
            let connector = if index == 0 { "WHERE" } else { "AND" };
            let column_options = columns.clone();
            let column_picker = pick_list(
                column_options,
                Some(filter.column_name.clone()),
                move |column| Message::Table(TableMessage::FilterColumnChanged { index, column }),
            )
            .placeholder("Column")
            .width(Length::Fixed(150.0))
            .padding([6, 8])
            .text_size(11.0)
            .font(theme::SANS)
            .style(theme::pick_list_style)
            .menu_style(theme::pick_list_menu_style);

            let operator_options: Vec<OperatorChoice> = FilterOperator::ALL
                .into_iter()
                .map(OperatorChoice)
                .collect();
            let operator_picker = pick_list(
                operator_options,
                Some(OperatorChoice(filter.operator)),
                move |choice| {
                    Message::Table(TableMessage::FilterOperatorChanged {
                        index,
                        operator: choice.0,
                    })
                },
            )
            .width(Length::Fixed(150.0))
            .padding([6, 8])
            .text_size(11.0)
            .font(theme::SANS)
            .style(theme::pick_list_style)
            .menu_style(theme::pick_list_menu_style);

            let value_input: Element<'_, Message> = if filter.operator.ignores_value() {
                Space::new().width(Fill).into()
            } else {
                text_input("Value…", &filter.value)
                    .on_input(move |value| {
                        Message::Table(TableMessage::FilterValueChanged { index, value })
                    })
                    .style(theme::input_style)
                    .font(theme::SANS)
                    .size(12.0)
                    .padding([6, 8])
                    .width(Fill)
                    .into()
            };

            let remove = button(
                text("×")
                    .font(theme::MONO_MEDIUM)
                    .size(12.0)
                    .color(theme::WOOD_ASH),
            )
            .on_press(Message::Table(TableMessage::FilterRemove(index)))
            .style(theme::ghost_button)
            .padding([4, 8]);

            filter_rows = filter_rows.push(
                row![
                    text(connector)
                        .font(theme::MONO_BOLD)
                        .size(9.0)
                        .color(theme::WOOD_ASH)
                        .width(Length::Fixed(44.0)),
                    column_picker,
                    operator_picker,
                    value_input,
                    remove,
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Fill),
            );
        }

        let rows_element: Element<'_, Message> = if table.filters.len() > 4 {
            scrollable(filter_rows)
                .direction(Direction::Vertical(
                    Scrollbar::new().width(5).scroller_width(4),
                ))
                .height(Length::Fixed(170.0))
                .into()
        } else {
            filter_rows.into()
        };
        content = content.push(rows_element);
    }

    let can_add = !columns.is_empty();
    content = content.push(
        row![button(
            text("+ ADD FILTER")
                .font(theme::MONO_MEDIUM)
                .size(9.0)
                .color(if can_add {
                    theme::SUMI_INK
                } else {
                    theme::HINT
                }),
        )
        .on_press_maybe(can_add.then_some(Message::Table(TableMessage::FilterAdd)))
        .style(theme::outline_button)
        .padding([6, 12])]
        .width(Fill),
    );

    container(content)
        .padding(Padding::new(14.0).left(16.0).right(16.0))
        .width(Fill)
        .style(theme::filter_bar_background)
        .into()
}

fn grid_section(table: &TableTabState) -> Element<'_, Message> {
    let Some(result) = table.result.as_ref() else {
        if table.loading {
            return centered_note("LOADING TABLE…", "Fetching rows from the database.");
        }
        if let Some(error) = &table.error {
            return error_panel(error);
        }
        return centered_note("NO DATA", "Refresh to load this table.");
    };

    if result.columns.is_empty() {
        return centered_note("EMPTY RESULT", "0 rows returned.");
    }

    if result.rows.is_empty() && !table.loading {
        let hint = if table.has_active_filters() {
            "No rows match the current filters."
        } else {
            "0 rows returned."
        };
        return centered_note("NO ROWS", hint);
    }

    let mut section = column![].width(Fill).height(Fill);

    if let Some(error) = &table.error {
        section = section.push(
            container(
                row![
                    text("●").size(8.0).color(theme::TERRACOTTA),
                    text(error.as_str())
                        .font(theme::MONO)
                        .size(10.5)
                        .color(theme::SUMI_INK)
                        .width(Fill),
                    button(
                        text("RETRY")
                            .font(theme::MONO_MEDIUM)
                            .size(8.5)
                            .color(theme::SUMI_INK),
                    )
                    .on_press(Message::Table(TableMessage::Refresh))
                    .style(theme::outline_button)
                    .padding([4, 10]),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([6, 16])
            .width(Fill)
            .style(theme::error_card),
        );
    }

    if table.loading {
        section = section.push(
            container(
                row![
                    text("●").size(8.0).color(theme::WOOD_ASH),
                    text("LOADING…")
                        .font(theme::MONO_MEDIUM)
                        .size(9.0)
                        .color(theme::WOOD_ASH),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([5, 16])
            .width(Fill)
            .style(theme::filter_bar_background),
        );
    }

    if let Some(edit) = table.inline_edit.as_ref() {
        section = section.push(inline_edit_strip(table, edit));
    }

    let data_table = table::table(
        table.header_id.clone(),
        table.body_id.clone(),
        &table.columns,
        &result.rows,
        table_sync,
    )
    .on_column_resize(table_resize, Message::Table(TableMessage::ResizeFinished))
    .min_column_width(MIN_COLUMN_WIDTH)
    .divider_width(0.5)
    .cell_padding([3, 4]);

    section
        .push(container(data_table).width(Fill).height(Fill))
        .into()
}

fn inline_edit_strip<'a>(
    table: &'a TableTabState,
    edit: &'a InlineEditState,
) -> Element<'a, Message> {
    let row_label = format!("{} · ROW {}", edit.column.to_uppercase(), edit.row + 1);
    let mut left = column![row![
        text("EDITING")
            .font(theme::MONO_BOLD)
            .size(9.0)
            .color(theme::MUJI_RED),
        text(row_label)
            .font(theme::MONO_MEDIUM)
            .size(9.0)
            .color(theme::SUMI_INK),
        text(format!("({})", edit.type_name))
            .font(theme::MONO)
            .size(9.0)
            .color(theme::WOOD_ASH),
    ]
    .spacing(8)
    .align_y(Alignment::Center),]
    .spacing(4);
    if let Some(error) = edit.error.as_deref() {
        left = left.push(
            text(error)
                .font(theme::MONO)
                .size(10.0)
                .color(theme::TERRACOTTA),
        );
    } else {
        left = left.push(
            text(
                "Type a value, then press Enter to save or Esc to cancel. Use NULL for a SQL NULL.",
            )
            .font(theme::SANS)
            .size(11.0)
            .color(theme::WOOD_ASH),
        );
    }

    let saving = edit.saving;
    let null_label = if edit.set_null {
        "SET VALUE"
    } else {
        "SET NULL"
    };
    let null_button = button(text(null_label).font(theme::MONO_MEDIUM).size(8.5).color(
        if edit.set_null {
            theme::MUJI_RED
        } else {
            theme::SUMI_INK
        },
    ))
    .on_press_maybe((!saving).then_some(Message::Table(TableMessage::InlineEditToggleNull)))
    .style(theme::outline_button)
    .padding([6, 10]);

    let cancel = button(
        text("CANCEL")
            .font(theme::MONO_MEDIUM)
            .size(8.5)
            .color(if saving { theme::HINT } else { theme::WOOD_ASH }),
    )
    .on_press_maybe((!saving).then_some(Message::Table(TableMessage::CancelInlineEdit)))
    .style(theme::ghost_button)
    .padding([6, 10]);

    let save = button(
        text(if saving { "SAVING…" } else { "SAVE" })
            .font(theme::MONO_MEDIUM)
            .size(8.5)
            .color(if saving {
                theme::WOOD_ASH
            } else {
                theme::WHITE
            }),
    )
    .on_press_maybe((!saving).then_some(Message::Table(TableMessage::InlineEditSubmit)))
    .style(theme::primary_button)
    .padding([6, 12]);

    let _ = table;
    container(
        row![container(left).width(Fill), null_button, cancel, save,]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .padding([8, 16])
    .width(Fill)
    .style(theme::offline_banner)
    .into()
}

fn footer(table: &TableTabState) -> Element<'_, Message> {
    let total_label = if table.loading_count {
        "Loading count...".to_string()
    } else {
        format!("Total: {} rows", table.total_rows)
    };

    let can_previous = table.can_previous_page();
    let can_next = table.can_next_page();
    let can_refresh = !table.loading;

    let previous = button(
        text("←")
            .font(theme::MONO_MEDIUM)
            .size(12.0)
            .color(if can_previous {
                theme::SUMI_INK
            } else {
                theme::HINT
            }),
    )
    .on_press_maybe(can_previous.then_some(Message::Table(TableMessage::PreviousPage)))
    .style(theme::ghost_button)
    .padding([4, 10]);

    let next = button(
        text("→")
            .font(theme::MONO_MEDIUM)
            .size(12.0)
            .color(if can_next {
                theme::SUMI_INK
            } else {
                theme::HINT
            }),
    )
    .on_press_maybe(can_next.then_some(Message::Table(TableMessage::NextPage)))
    .style(theme::ghost_button)
    .padding([4, 10]);

    let refresh = button(text("REFRESH").font(theme::MONO_MEDIUM).size(8.5).color(
        if can_refresh {
            theme::SUMI_INK
        } else {
            theme::HINT
        },
    ))
    .on_press_maybe(can_refresh.then_some(Message::Table(TableMessage::Refresh)))
    .style(theme::outline_button)
    .padding([5, 10]);

    container(
        row![
            text(total_label)
                .font(theme::SANS_MEDIUM)
                .size(12.0)
                .color(theme::WOOD_ASH),
            Space::new().width(Length::Fill),
            refresh,
            text(format!(
                "Page {} of {}",
                table.current_page_display(),
                table.total_pages()
            ))
            .font(theme::SANS_SEMIBOLD)
            .size(12.0)
            .color(theme::SUMI_INK),
            previous,
            next,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([8, 16])
    .height(Length::Fixed(42.0))
    .width(Fill)
    .align_y(Alignment::Center)
    .style(theme::app_background)
    .into()
}

// ---------------------------------------------------------------------------
// Modals
// ---------------------------------------------------------------------------

pub fn modal_layer(table: &TableTabState) -> Option<Element<'_, Message>> {
    if let Some(add_row) = table.add_row.as_ref() {
        return Some(add_row_modal(table, add_row));
    }
    if let Some(delete) = table.delete_confirm.as_ref() {
        return Some(delete_confirm_modal(table, delete));
    }
    if let Some(inspector) = table.inspector.as_ref() {
        return Some(inspector_modal(table, inspector));
    }
    if let Some(export) = table.export.as_ref() {
        return Some(export_modal(table, export));
    }
    None
}

fn add_row_modal<'a>(table: &'a TableTabState, add_row: &'a AddRowState) -> Element<'a, Message> {
    let saving = add_row.saving;
    let mut fields = column![].spacing(8).width(Fill);
    for (index, field) in add_row.fields.iter().enumerate() {
        let input = text_input("default (empty omits column)", field.value.as_str())
            .id(add_row_field_id(index))
            .on_input(move |value| {
                Message::Table(TableMessage::AddRowFieldChanged { index, value })
            })
            .on_submit(Message::Table(TableMessage::AddRowSubmit))
            .style(theme::input_style)
            .font(theme::SANS)
            .size(12.0)
            .padding([6, 8])
            .width(Fill);
        fields = fields.push(
            row![
                column![
                    text(field.column.as_str())
                        .font(theme::MONO_MEDIUM)
                        .size(9.5)
                        .color(theme::SUMI_INK),
                    text(field.type_name.as_str())
                        .font(theme::MONO)
                        .size(8.5)
                        .color(theme::WOOD_ASH),
                ]
                .spacing(2)
                .width(Length::Fixed(170.0)),
                input,
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Fill),
        );
    }

    let fields_element: Element<'a, Message> = scrollable(fields)
        .direction(Direction::Vertical(
            Scrollbar::new().width(6).scroller_width(4),
        ))
        .height(Length::Fixed(360.0))
        .into();

    let mut content = column![
        text(format!("ADD ROW · {}", table.table.to_uppercase()))
            .font(theme::MONO_BOLD)
            .size(11.0)
            .color(theme::SUMI_INK),
        text(format!(
            "{}.{} — empty fields are omitted so MySQL applies column defaults.",
            table.database, table.table
        ))
        .font(theme::MONO)
        .size(9.5)
        .color(theme::WOOD_ASH),
        fields_element,
    ]
    .spacing(12)
    .width(Fill);

    if let Some(error) = add_row.error.as_deref() {
        content = content.push(error_banner(error));
    }

    content = content.push(
        row![
            Space::new().width(Length::Fill),
            button(
                text("CANCEL")
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(if saving { theme::HINT } else { theme::WOOD_ASH }),
            )
            .on_press_maybe((!saving).then_some(Message::Table(TableMessage::CloseAddRow)))
            .style(theme::ghost_button)
            .padding([8, 14]),
            button(
                text(if saving { "INSERTING…" } else { "INSERT" })
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(if saving {
                        theme::WOOD_ASH
                    } else {
                        theme::WHITE
                    }),
            )
            .on_press_maybe((!saving).then_some(Message::Table(TableMessage::AddRowSubmit)))
            .style(theme::primary_button)
            .padding([8, 14]),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    modal_card(content.into(), 680.0)
}

fn delete_confirm_modal<'a>(
    table: &'a TableTabState,
    delete: &'a DeleteConfirmState,
) -> Element<'a, Message> {
    let saving = delete.saving;
    let count = delete.count();
    let mut content = column![
        text("DELETE SELECTED ROWS")
            .font(theme::MONO_BOLD)
            .size(11.0)
            .color(theme::TERRACOTTA),
        text(format!(
            "Delete {count} row{} from {}.{}? This cannot be undone.",
            if count == 1 { "" } else { "s" },
            table.database,
            table.table
        ))
        .font(theme::SANS)
        .size(12.5)
        .color(theme::SUMI_INK)
        .width(Fill),
        text("Rows are matched on every column with NULL-safe equality.")
            .font(theme::MONO)
            .size(9.5)
            .color(theme::WOOD_ASH),
    ]
    .spacing(10)
    .width(Fill);

    if let Some(error) = delete.error.as_deref() {
        content = content.push(error_banner(error));
    }

    content = content.push(
        row![
            Space::new().width(Length::Fill),
            button(
                text("CANCEL")
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(if saving { theme::HINT } else { theme::WOOD_ASH }),
            )
            .on_press_maybe((!saving).then_some(Message::Table(TableMessage::CloseDeleteConfirm)))
            .style(theme::ghost_button)
            .padding([8, 14]),
            button(
                text(if saving { "DELETING…" } else { "DELETE" })
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(if saving {
                        theme::WOOD_ASH
                    } else {
                        theme::WHITE
                    }),
            )
            .on_press_maybe((!saving).then_some(Message::Table(TableMessage::DeleteConfirm)))
            .style(theme::danger_button)
            .padding([8, 14]),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    modal_card(content.into(), 520.0)
}

fn error_banner(error: &str) -> Element<'_, Message> {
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
    .style(theme::error_card)
    .into()
}

fn inspector_modal<'a>(
    table: &'a TableTabState,
    inspector: &'a InspectorState,
) -> Element<'a, Message> {
    let close = button(
        text("×")
            .font(theme::MONO_MEDIUM)
            .size(14.0)
            .color(theme::WOOD_ASH),
    )
    .on_press(Message::Table(TableMessage::CloseInspector))
    .style(theme::ghost_button)
    .padding([4, 8]);

    let header = row![
        column![
            text(format!("TABLE INFO: {}", table.table.to_uppercase()))
                .font(theme::MONO_BOLD)
                .size(11.0)
                .color(theme::SUMI_INK),
            text(format!("{}.{}", table.database, table.table))
                .font(theme::MONO)
                .size(10.0)
                .color(theme::WOOD_ASH),
        ]
        .spacing(3),
        Space::new().width(Length::Fill),
        close,
    ]
    .align_y(Alignment::Start);

    let columns_active = inspector.tab == InspectorTab::Columns;
    let columns_tab = modal_tab("COLUMNS", columns_active, InspectorTab::Columns);
    let indexes_tab = modal_tab("INDEXES", !columns_active, InspectorTab::Indexes);

    let body: Element<'a, Message> = match inspector.tab {
        InspectorTab::Columns => inspector_query_view(
            &inspector.columns,
            "Loading columns…",
            "Error fetching columns",
            "No column metadata found.",
        ),
        InspectorTab::Indexes => inspector_query_view(
            &inspector.indexes,
            "Loading indexes…",
            "Error fetching indexes",
            "No indexes found on this table.",
        ),
    };

    let content = column![
        header,
        row![columns_tab, indexes_tab]
            .spacing(4)
            .align_y(Alignment::Center),
        hline(),
        container(body).width(Fill).height(Length::Fixed(360.0)),
        row![
            Space::new().width(Length::Fill),
            button(
                text("CLOSE")
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(theme::WOOD_ASH),
            )
            .on_press(Message::Table(TableMessage::CloseInspector))
            .style(theme::ghost_button)
            .padding([8, 14]),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(12)
    .width(Fill);

    modal_card(content.into(), 800.0)
}

fn modal_tab(label: &'static str, active: bool, target: InspectorTab) -> Element<'static, Message> {
    button(
        text(label)
            .font(if active {
                theme::MONO_BOLD
            } else {
                theme::MONO_MEDIUM
            })
            .size(9.5)
            .color(if active {
                theme::SUMI_INK
            } else {
                theme::WOOD_ASH
            }),
    )
    .on_press(Message::Table(TableMessage::InspectorTab(target)))
    .style(move |theme, status| theme::tab_button(theme, status, active))
    .padding([6, 10])
    .into()
}

fn inspector_query_view<'a>(
    state: &'a InspectorQueryState,
    loading_label: &'static str,
    error_title: &'static str,
    empty_message: &'static str,
) -> Element<'a, Message> {
    if state.loading {
        return centered_note("LOADING…", loading_label);
    }
    if let Some(error) = state.error.as_deref() {
        return container(
            column![
                text(error_title)
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(theme::TERRACOTTA),
                text(error)
                    .font(theme::MONO)
                    .size(10.5)
                    .color(theme::SUMI_INK)
                    .width(Fill),
            ]
            .spacing(6)
            .width(Fill),
        )
        .padding(12)
        .width(Fill)
        .style(theme::error_card)
        .into();
    }
    let Some(result) = state.result.as_ref() else {
        return centered_note("NO METADATA", empty_message);
    };
    if result.columns.is_empty() || result.rows.is_empty() {
        return centered_note("NO METADATA", empty_message);
    }
    inspector_grid(result)
}

fn inspector_grid(result: &QueryResult) -> Element<'_, Message> {
    const CELL_WIDTH: f32 = 170.0;

    let mut header = row![].width(Length::Shrink);
    for column in &result.columns {
        header = header.push(
            container(
                text(column.name.to_uppercase())
                    .font(theme::MONO_MEDIUM)
                    .size(8.5)
                    .color(theme::WOOD_ASH),
            )
            .width(Length::Fixed(CELL_WIDTH))
            .padding([6, 8])
            .style(theme::inspector_header_cell),
        );
    }

    let mut grid = column![header].width(Length::Shrink);
    for data_row in &result.rows {
        let mut grid_row = row![].width(Length::Shrink);
        for cell in data_row {
            let display = truncate(&cell.display(), 30);
            let color = if cell.is_null() {
                theme::WOOD_ASH
            } else {
                theme::SUMI_INK
            };
            grid_row = grid_row.push(
                container(
                    text(display)
                        .font(theme::MONO)
                        .size(10.0)
                        .color(color)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .width(Length::Fixed(CELL_WIDTH))
                .padding([5, 8])
                .style(theme::inspector_cell),
            );
        }
        grid = grid.push(grid_row);
    }

    container(scrollable(grid).direction(Direction::Both {
        vertical: Scrollbar::new().width(6).scroller_width(4),
        horizontal: Scrollbar::new().width(6).scroller_width(4),
    }))
    .width(Fill)
    .height(Fill)
    .style(theme::inspector_surface)
    .into()
}

fn export_modal<'a>(table: &'a TableTabState, export: &'a ExportState) -> Element<'a, Message> {
    let exporting = export.status == ExportStatus::Exporting;
    let status_color = match export.status {
        ExportStatus::Idle => theme::WOOD_ASH,
        ExportStatus::Exporting => theme::WOOD_ASH,
        ExportStatus::Success => theme::MOSS_GREEN,
        ExportStatus::Error => theme::TERRACOTTA,
    };

    let mut content = column![
        text("EXPORT FILTER SQL")
            .font(theme::MONO_BOLD)
            .size(11.0)
            .color(theme::SUMI_INK),
        text(format!("Default file: {}", table.export_file_name()))
            .font(theme::MONO)
            .size(9.5)
            .color(theme::WOOD_ASH),
        container(
            scrollable(
                text(export.sql.as_str())
                    .font(theme::MONO)
                    .size(11.5)
                    .color(theme::SUMI_INK)
                    .width(Fill),
            )
            .direction(Direction::Vertical(
                Scrollbar::new().width(6).scroller_width(4)
            )),
        )
        .padding(12)
        .width(Fill)
        .height(Length::Fixed(190.0))
        .style(theme::sql_preview),
    ]
    .spacing(10)
    .width(Fill);

    if !export.message.is_empty() {
        content = content.push(
            row![
                text("●").size(8.0).color(status_color),
                text(export.message.as_str())
                    .font(theme::MONO)
                    .size(10.5)
                    .color(if export.status == ExportStatus::Error {
                        theme::TERRACOTTA
                    } else {
                        theme::SUMI_INK
                    })
                    .width(Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }

    let cancel_label = if export.status == ExportStatus::Success {
        "CLOSE"
    } else {
        "CANCEL"
    };

    content = content.push(
        row![
            Space::new().width(Length::Fill),
            button(
                text(cancel_label)
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(theme::WOOD_ASH),
            )
            .on_press_maybe((!exporting).then_some(Message::Table(TableMessage::CloseExport)))
            .style(theme::ghost_button)
            .padding([8, 14]),
            button(
                text(if exporting { "EXPORTING…" } else { "EXPORT" })
                    .font(theme::MONO_MEDIUM)
                    .size(9.5)
                    .color(theme::WHITE),
            )
            .on_press_maybe((!exporting).then_some(Message::Table(TableMessage::ExportRequest)))
            .style(theme::primary_button)
            .padding([8, 14]),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    modal_card(content.into(), 620.0)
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

// ---------------------------------------------------------------------------
// Shared bits
// ---------------------------------------------------------------------------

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

fn error_panel(error: &str) -> Element<'_, Message> {
    container(
        column![
            text("COULD NOT LOAD TABLE")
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
            .on_press(Message::Table(TableMessage::Refresh))
            .style(theme::outline_button)
            .padding([6, 12]),
        ]
        .spacing(10)
        .width(Fill),
    )
    .padding(16)
    .width(Fill)
    .max_width(520)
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
    use crate::state::table::{InspectorQueryKind, InspectorTab, TableTabState};
    use grid_core::{ColumnMeta, QueryResult, TablePage};

    fn sample_result() -> QueryResult {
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
                vec![CellValue::UInt(3), CellValue::Bytes(vec![0xff, 0xfe])],
            ],
            affected_rows: 0,
            elapsed: Default::default(),
        }
    }

    fn loaded_table() -> TableTabState {
        let mut state = TableTabState::new("shop", "orders");
        let request = state.begin_page_load();
        state.apply_page_result(
            request,
            Ok(TablePage {
                result: sample_result(),
                total_rows: 120,
            }),
        );
        state
    }

    #[test]
    fn views_and_modals_construct_for_all_table_states() {
        let mut loading = TableTabState::new("shop", "orders");
        let request = loading.begin_page_load();
        let _ = view(&loading);
        loading.apply_page_result(request, Err("connection refused".into()));
        let _ = view(&loading);

        let mut empty = TableTabState::new("shop", "orders");
        let request = empty.begin_page_load();
        empty.apply_page_result(
            request,
            Ok(TablePage {
                result: QueryResult {
                    columns: sample_result().columns,
                    rows: Vec::new(),
                    affected_rows: 0,
                    elapsed: Default::default(),
                },
                total_rows: 0,
            }),
        );
        let _ = view(&empty);

        let mut state = loaded_table();
        let _ = view(&state);
        state.toggle_filter_bar();
        state.add_filter();
        state.update_filter_operator(0, FilterOperator::IsNull);
        state.select_cell(0, 0);
        let _ = view(&state);

        let inspector_request = state.open_inspector();
        assert!(modal_layer(&state).is_some());
        assert!(state.apply_inspector_result(
            inspector_request,
            InspectorQueryKind::Columns,
            Ok(sample_result())
        ));
        state.set_inspector_tab(InspectorTab::Indexes);
        assert!(modal_layer(&state).is_some());
        assert!(state.apply_inspector_result(
            inspector_request,
            InspectorQueryKind::Indexes,
            Err("Error fetching indexes".into())
        ));
        assert!(modal_layer(&state).is_some());
        state.close_inspector();

        state.update_filter_operator(0, FilterOperator::Contains);
        state.update_filter_value(0, "Ak".into());
        assert!(state.open_export_preview());
        assert!(modal_layer(&state).is_some());
        let (export_request, _) = state.begin_export().unwrap();
        assert!(modal_layer(&state).is_some());
        assert!(state.apply_export_result(
            export_request,
            Ok(Some("/tmp/shop_orders_filter.sql".into()))
        ));
        assert!(modal_layer(&state).is_some());
        state.close_export();

        state.toggle_row(0);
        assert!(state.open_delete_confirm());
        assert!(modal_layer(&state).is_some());
        let _ = view(&state);
        assert!(state.close_delete_confirm());

        assert!(state.open_add_row());
        assert!(modal_layer(&state).is_some());
        let _ = view(&state);
        assert!(state.update_add_row_field(1, "O'Hara".into()));
        assert!(state.close_add_row());

        state.clear_selection();
        assert!(state.select_cell(0, 1));
        assert!(state.edit_selected_cell());
        assert!(modal_layer(&state).is_none(), "inline edit is in-grid");
        let _ = view(&state);
        assert!(state.update_inline_edit_input("O'Hara".into()));
        assert!(state.cancel_inline_edit());
        let _ = view(&state);
    }
}
