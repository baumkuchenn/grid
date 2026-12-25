//! Query editor tab: SQL editor (`iced-code-editor`), run/cancel toolbar,
//! in-memory history panel, and a read-only result grid reusing the table
//! browser's `iced_table` styling (NULL dimming, numeric alignment, BLOB
//! badge, truncation tooltips, resizable columns).

use grid_core::CellValue;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{button, column, container, mouse_area, row, scrollable, text, tooltip, Space};
use iced::{alignment, mouse, Alignment, Element, Fill, Length};
use iced_table::table;

use crate::app::Message;
use crate::state::query::{QueryMessage, QueryTabState, ReadOnlyGridColumn};
use crate::state::table::{CellPosition, MIN_COLUMN_WIDTH};
use crate::theme;
use crate::ui::table::{max_chars_for_width, tooltip_box, truncate};

const EDITOR_HEIGHT: f32 = 184.0;
const HISTORY_HEIGHT: f32 = 160.0;

// ---------------------------------------------------------------------------
// iced_table read-only column model
// ---------------------------------------------------------------------------

impl<'a> table::Column<'a, Message, iced::Theme, iced::Renderer> for ReadOnlyGridColumn {
    type Row = Vec<CellValue>;

    fn header(&'a self, _col_index: usize) -> Element<'a, Message> {
        let max_chars = max_chars_for_width(self.width);
        let label = truncate(&self.name.to_uppercase(), max_chars);
        let content = container(
            text(label)
                .font(theme::MONO_MEDIUM)
                .size(9.5)
                .color(theme::WOOD_ASH)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .width(Fill)
        .padding([2, 0]);

        tooltip(
            content,
            tooltip_box(format!("{} · {}", self.name, self.type_name)),
            tooltip::Position::Bottom,
        )
        .into()
    }

    fn cell(
        &'a self,
        col_index: usize,
        row_index: usize,
        row: &'a Self::Row,
    ) -> Element<'a, Message> {
        let Some(cell) = row.get(col_index) else {
            return text("").into();
        };
        let selected = self.selected_cell
            == Some(CellPosition {
                row: row_index,
                col: col_index,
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

        let content: Element<'a, Message> = if truncated && !matches!(cell, CellValue::Bytes(_)) {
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
                if selected {
                    theme::table_cell_selected(theme)
                } else {
                    iced::widget::container::Style::default()
                }
            });

        mouse_area(inner)
            .on_press(Message::Query(QueryMessage::SelectCell {
                row: row_index,
                col: col_index,
            }))
            .interaction(mouse::Interaction::Pointer)
            .into()
    }

    fn width(&self) -> f32 {
        self.width
    }

    fn resize_offset(&self) -> Option<f32> {
        self.resize_offset
    }
}

fn grid_sync(offset: iced::widget::scrollable::AbsoluteOffset) -> Message {
    Message::Query(QueryMessage::Synced(offset))
}

fn grid_resize(column: usize, delta: f32) -> Message {
    Message::Query(QueryMessage::ResizeColumn(column, delta))
}

// ---------------------------------------------------------------------------
// Main query view
// ---------------------------------------------------------------------------

pub fn view<'a>(state: &'a QueryTabState, history: &'a [String]) -> Element<'a, Message> {
    let mut content = column![
        toolbar(state, history.len()),
        hline(),
        container(
            state
                .editor
                .view()
                .map(|message| Message::Query(QueryMessage::Editor(message)))
        )
        .width(Fill)
        .height(Length::Fixed(EDITOR_HEIGHT))
        .style(theme::sql_preview),
        hline(),
    ]
    .width(Fill)
    .height(Fill);

    if state.show_history {
        content = content.push(history_panel(history)).push(hline());
    }

    content.push(results_section(state)).into()
}

fn toolbar(state: &QueryTabState, history_count: usize) -> Element<'_, Message> {
    let database = if state.database.is_empty() {
        "(NONE)"
    } else {
        &state.database
    };
    let left = row![
        text("QUERYING DATABASE:")
            .font(theme::MONO_MEDIUM)
            .size(9.5)
            .color(theme::WOOD_ASH),
        text(database.to_uppercase())
            .font(theme::MONO_BOLD)
            .size(9.5)
            .color(theme::SUMI_INK),
        text("Cmd/Ctrl+Enter to run")
            .font(theme::MONO)
            .size(9.0)
            .color(theme::HINT),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let history_button = button(
        text(format!("HISTORY ({history_count})"))
            .font(theme::MONO_MEDIUM)
            .size(9.0)
            .color(if state.show_history {
                theme::MUJI_RED
            } else {
                theme::SUMI_INK
            }),
    )
    .on_press(Message::Query(QueryMessage::ToggleHistory))
    .style(theme::outline_button)
    .padding([6, 10]);

    let copy_enabled = state
        .result
        .as_ref()
        .is_some_and(|result| !result.columns.is_empty());
    let copy_button = button(text("COPY ALL").font(theme::MONO_MEDIUM).size(9.0).color(
        if copy_enabled {
            theme::SUMI_INK
        } else {
            theme::HINT
        },
    ))
    .on_press_maybe(copy_enabled.then_some(Message::Query(QueryMessage::CopyAll)))
    .style(theme::outline_button)
    .padding([6, 10]);

    let run_controls: Element<'_, Message> = if state.running {
        row![
            text("RUNNING…")
                .font(theme::MONO_MEDIUM)
                .size(9.0)
                .color(theme::WOOD_ASH),
            button(
                text("CANCEL")
                    .font(theme::MONO_MEDIUM)
                    .size(9.0)
                    .color(theme::WHITE),
            )
            .on_press(Message::Query(QueryMessage::Cancel))
            .style(theme::danger_button)
            .padding([6, 12]),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    } else {
        button(
            text("RUN QUERY")
                .font(theme::MONO_MEDIUM)
                .size(9.0)
                .color(theme::WHITE),
        )
        .on_press(Message::Query(QueryMessage::Run))
        .style(theme::primary_button)
        .padding([6, 12])
        .into()
    };

    container(
        row![
            container(left).width(Fill).clip(true),
            history_button,
            copy_button,
            run_controls,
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

fn history_panel(history: &[String]) -> Element<'_, Message> {
    let mut header = row![text("QUERY HISTORY")
        .font(theme::MONO_BOLD)
        .size(9.0)
        .color(theme::WOOD_ASH)]
    .align_y(Alignment::Center)
    .push(Space::new().width(Length::Fill));

    if !history.is_empty() {
        header = header.push(
            button(
                text("CLEAR")
                    .font(theme::MONO_MEDIUM)
                    .size(9.0)
                    .color(theme::TERRACOTTA),
            )
            .on_press(Message::Query(QueryMessage::ClearHistory))
            .style(theme::outline_button)
            .padding([4, 10]),
        );
    }

    let body: Element<'_, Message> = if history.is_empty() {
        text("No queries yet this session.")
            .font(theme::SANS)
            .size(12.0)
            .color(theme::WOOD_ASH)
            .into()
    } else {
        let mut list = column![].spacing(2).width(Fill);
        for (index, entry) in history.iter().enumerate() {
            let first_line = entry
                .lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or(entry.as_str())
                .trim();
            list = list.push(
                button(
                    text(truncate(first_line, 100))
                        .font(theme::MONO)
                        .size(11.0)
                        .color(theme::SUMI_INK)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .on_press(Message::Query(QueryMessage::LoadHistory(index)))
                .style(theme::ghost_button)
                .padding([4, 8])
                .width(Fill),
            );
        }
        scrollable(list)
            .direction(Direction::Vertical(
                Scrollbar::new().width(6).scroller_width(4),
            ))
            .height(Length::Fixed(HISTORY_HEIGHT))
            .into()
    };

    container(column![header, body].spacing(8).width(Fill))
        .padding([10, 16])
        .width(Fill)
        .style(theme::filter_bar_background)
        .into()
}

fn results_section(state: &QueryTabState) -> Element<'_, Message> {
    let mut section = column![].width(Fill).height(Fill);

    if state.running {
        section = section.push(
            container(
                row![
                    text("●").size(8.0).color(theme::WOOD_ASH),
                    text("RUNNING…")
                        .font(theme::MONO_MEDIUM)
                        .size(9.0)
                        .color(theme::WOOD_ASH),
                    if state.result.is_some() {
                        text("showing previous result")
                            .font(theme::SANS)
                            .size(11.0)
                            .color(theme::WOOD_ASH)
                    } else {
                        text("").font(theme::SANS).size(11.0).color(theme::WOOD_ASH)
                    },
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([5, 16])
            .width(Fill)
            .style(theme::filter_bar_background),
        );
    }

    if let Some(error) = &state.error {
        section = section.push(
            container(
                column![
                    text("COULD NOT RUN QUERY")
                        .font(theme::MONO_MEDIUM)
                        .size(9.5)
                        .color(theme::TERRACOTTA),
                    text(error.as_str())
                        .font(theme::MONO)
                        .size(10.5)
                        .color(theme::SUMI_INK)
                        .width(Fill),
                    row![
                        Space::new().width(Length::Fill),
                        button(
                            text("DISMISS")
                                .font(theme::MONO_MEDIUM)
                                .size(8.5)
                                .color(theme::SUMI_INK),
                        )
                        .on_press(Message::Query(QueryMessage::DismissError))
                        .style(theme::outline_button)
                        .padding([4, 10]),
                    ]
                    .align_y(Alignment::Center)
                    .width(Fill),
                ]
                .spacing(8)
                .width(Fill),
            )
            .padding(12)
            .width(Fill)
            .style(theme::error_card),
        );
    }

    let main: Element<'_, Message> = match &state.result {
        Some(result) if result.columns.is_empty() => {
            let hint = state
                .status_message
                .as_deref()
                .unwrap_or("The statement completed with no result columns.");
            centered_note("QUERY OK", hint)
        }
        Some(result) if result.rows.is_empty() => {
            let hint = state
                .status_message
                .as_deref()
                .unwrap_or("0 rows returned.");
            centered_note("NO ROWS", hint)
        }
        Some(result) => {
            let mut inner = column![].width(Fill).height(Fill);
            if let Some(status) = &state.status_message {
                let mut strip = row![
                    text("●").size(8.0).color(theme::MOSS_GREEN),
                    text(status.as_str())
                        .font(theme::SANS_SEMIBOLD)
                        .size(12.0)
                        .color(theme::SUMI_INK),
                    Space::new().width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center);
                if state.selected_cell.is_some() {
                    strip = strip.push(
                        button(
                            text("COPY CELL")
                                .font(theme::MONO_MEDIUM)
                                .size(8.5)
                                .color(theme::SUMI_INK),
                        )
                        .on_press(Message::Query(QueryMessage::CopySelection))
                        .style(theme::outline_button)
                        .padding([4, 10]),
                    );
                }
                inner = inner.push(
                    container(strip)
                        .padding([6, 16])
                        .width(Fill)
                        .style(theme::app_background),
                );
            }
            let data_table = table::table(
                state.header_id.clone(),
                state.body_id.clone(),
                &state.columns,
                &result.rows,
                grid_sync,
            )
            .on_column_resize(grid_resize, Message::Query(QueryMessage::ResizeFinished))
            .min_column_width(MIN_COLUMN_WIDTH)
            .divider_width(0.5)
            .cell_padding([3, 4]);
            inner
                .push(container(data_table).width(Fill).height(Fill))
                .into()
        }
        None => {
            if state.running {
                centered_note("RUNNING…", "Executing query. Cancel to stop it.")
            } else if let Some(status) = &state.status_message {
                centered_note("CANCELLED", status)
            } else {
                centered_note("NO RESULT", "Run a query to see results.")
            }
        }
    };

    section.push(main).into()
}

fn centered_note<'a>(title: &'static str, hint: &'a str) -> Element<'a, Message> {
    container(
        column![
            text(title)
                .font(theme::MONO_MEDIUM)
                .size(10.0)
                .color(theme::WOOD_ASH),
            text(hint.to_string())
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

#[cfg(test)]
mod tests {
    use super::*;
    use grid_core::{ColumnMeta, QueryResult};
    use std::time::Duration;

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
            elapsed: Duration::from_millis(4),
        }
    }

    fn loaded() -> QueryTabState {
        let mut state = QueryTabState::new("shop");
        let plan = state
            .begin_run("SELECT id, name FROM orders".into())
            .unwrap();
        state.apply_result(plan.request_id, Ok(sample_result()));
        state
    }

    #[test]
    fn views_construct_for_all_query_states() {
        let history = vec![
            "SELECT *\nFROM orders".to_string(),
            "UPDATE orders SET name = 'x'".to_string(),
        ];

        let mut state = QueryTabState::new("");
        let _ = view(&state, &history);

        let plan = state.begin_run("SELECT SLEEP(30)".into()).unwrap();
        let _ = view(&state, &history);
        state.apply_result(plan.request_id, Err("Error 1146: no table".into()));
        let _ = view(&state, &history);

        let mut state = loaded();
        state.select_cell(0, 1);
        let _ = view(&state, &history);
        state.toggle_history();
        let _ = view(&state, &history);
        let _ = view(&state, &[]);

        let mut dml = QueryTabState::new("shop");
        let plan = dml.begin_run("DELETE FROM orders".into()).unwrap();
        let affected = QueryResult {
            affected_rows: 3,
            ..QueryResult::default()
        };
        dml.apply_result(plan.request_id, Ok(affected));
        let _ = view(&dml, &history);

        let mut empty_rows = QueryTabState::new("shop");
        let plan = empty_rows
            .begin_run("SELECT id FROM orders WHERE 0".into())
            .unwrap();
        let mut no_rows = sample_result();
        no_rows.rows.clear();
        empty_rows.apply_result(plan.request_id, Ok(no_rows));
        let _ = view(&empty_rows, &history);
    }
}
