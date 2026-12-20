//! Shared data-grid renderer used by the sample table tab and the query
//! result (spike slice of the Phase 4 table browser).

use std::cmp::Ordering;

use grid_core::{CellValue, ColumnMeta, QueryResult};
use iced::widget::{button, container, row, scrollable, text, Id};
use iced::{alignment, Alignment, Element, Fill, Theme};
use iced_table::table;

use crate::app::Message;
use crate::theme;

pub const MIN_COLUMN_WIDTH: f32 = 48.0;

#[derive(Debug, Clone)]
pub enum TableMessage {
    Synced(scrollable::AbsoluteOffset),
    Resized(usize, f32),
    ResizeFinished,
    Sort(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableTarget {
    Sample,
    Query,
}

impl TableTarget {
    fn release(self) -> Message {
        match self {
            TableTarget::Sample => Message::TableSample(TableMessage::ResizeFinished),
            TableTarget::Query => Message::TableQuery(TableMessage::ResizeFinished),
        }
    }

    fn sort(self, column: usize) -> Message {
        match self {
            TableTarget::Sample => Message::TableSample(TableMessage::Sort(column)),
            TableTarget::Query => Message::TableQuery(TableMessage::Sort(column)),
        }
    }

    fn sync_fn(self) -> fn(scrollable::AbsoluteOffset) -> Message {
        match self {
            TableTarget::Sample => |offset| Message::TableSample(TableMessage::Synced(offset)),
            TableTarget::Query => |offset| Message::TableQuery(TableMessage::Synced(offset)),
        }
    }

    fn resize_fn(self) -> fn(usize, f32) -> Message {
        match self {
            TableTarget::Sample => {
                |column, delta| Message::TableSample(TableMessage::Resized(column, delta))
            }
            TableTarget::Query => {
                |column, delta| Message::TableQuery(TableMessage::Resized(column, delta))
            }
        }
    }
}

/// Per-column state stored in the app so `iced_table` can borrow a stable
/// column slice across frames.
#[derive(Debug)]
pub struct ColumnModel {
    name: String,
    width: f32,
    resize_offset: Option<f32>,
    /// `Some(ascending)` when this column is the active sort.
    sorted: Option<bool>,
    target: TableTarget,
}

impl<'a> table::Column<'a, Message, Theme, iced::Renderer> for ColumnModel {
    type Row = Vec<CellValue>;

    fn header(&'a self, col_index: usize) -> Element<'a, Message> {
        let label_color = if self.sorted.is_some() {
            theme::MUJI_RED
        } else {
            theme::WOOD_ASH
        };

        let mut content = row![text(self.name.to_uppercase())
            .font(theme::MONO_MEDIUM)
            .size(10.0)
            .color(label_color)]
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

        button(content)
            .on_press(self.target.sort(col_index))
            .style(theme::table_header_button)
            .padding([2, 0])
            .width(Fill)
            .into()
    }

    fn cell(
        &'a self,
        col_index: usize,
        _row_index: usize,
        row: &'a Self::Row,
    ) -> Element<'a, Message> {
        let Some(cell) = row.get(col_index) else {
            return text("").into();
        };

        match cell {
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
                text(truncate(&cell.display(), 28))
                    .font(theme::MONO)
                    .size(11.0)
                    .color(theme::SUMI_INK),
            )
            .width(Fill)
            .align_x(alignment::Horizontal::Right)
            .into(),

            CellValue::Date(_) | CellValue::DateTime(_) | CellValue::Time(_) => container(
                text(cell.display())
                    .font(theme::MONO)
                    .size(10.5)
                    .color(theme::WOOD_ASH),
            )
            .width(Fill)
            .align_x(alignment::Horizontal::Left)
            .into(),

            _ => text(truncate(&cell.display(), 44))
                .font(theme::SANS)
                .size(12.0)
                .color(theme::SUMI_INK)
                .into(),
        }
    }

    fn width(&self) -> f32 {
        self.width
    }

    fn resize_offset(&self) -> Option<f32> {
        self.resize_offset
    }
}

fn truncate(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    let mut out: String = value.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[derive(Debug)]
pub struct TableState {
    pub header_id: Id,
    pub body_id: Id,
    target: TableTarget,
    columns: Vec<ColumnModel>,
    pub resizing: Option<(usize, f32)>,
    /// `(column index, ascending)`
    pub sort: Option<(usize, bool)>,
}

impl TableState {
    pub fn new(target: TableTarget, columns: &[ColumnMeta]) -> Self {
        Self {
            header_id: Id::unique(),
            body_id: Id::unique(),
            target,
            columns: columns
                .iter()
                .map(|meta| ColumnModel {
                    name: meta.name.clone(),
                    width: default_width(meta),
                    resize_offset: None,
                    sorted: None,
                    target,
                })
                .collect(),
            resizing: None,
            sort: None,
        }
    }

    /// Reuse column widths when the result keeps the same columns; otherwise
    /// rebuild the layout from the new metadata.
    pub fn resize_to(&mut self, columns: &[ColumnMeta]) {
        let same_columns = self.columns.len() == columns.len()
            && self
                .columns
                .iter()
                .zip(columns)
                .all(|(model, meta)| model.name == meta.name);

        if same_columns {
            return;
        }

        *self = TableState::new(self.target, columns);
    }

    /// Apply a resize drag, committing the previous drag delta to the column.
    pub fn drag_resize(&mut self, column: usize, delta: f32) {
        self.commit_resize();

        if column >= self.columns.len() {
            return;
        }
        self.resizing = Some((column, delta));
        self.columns[column].resize_offset = Some(delta);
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

    /// Toggle the sort on `column` and return the new direction when active.
    pub fn toggle_sort(&mut self, column: usize) -> Option<(usize, bool)> {
        if column >= self.columns.len() {
            return None;
        }
        let ascending = match self.sort {
            Some((current, ascending)) if current == column => !ascending,
            _ => true,
        };
        self.sort = Some((column, ascending));
        for (index, model) in self.columns.iter_mut().enumerate() {
            model.sorted = (index == column).then_some(ascending);
        }
        Some((column, ascending))
    }
}

pub fn default_width(meta: &ColumnMeta) -> f32 {
    match meta.name.as_str() {
        "id" => 64.0,
        "order_no" | "warehouse" => 116.0,
        "customer" => 168.0,
        "email" => 228.0,
        "status" => 96.0,
        "currency" => 88.0,
        "items" => 76.0,
        "subtotal" | "tax" | "total" => 112.0,
        "country" | "city" => 132.0,
        "created_at" | "updated_at" | "paid_at" => 164.0,
        "notes" => 240.0,
        "coupon" | "tracking_no" => 140.0,
        "priority" => 88.0,
        "payload" => 104.0,
        _ => {
            let numeric = matches!(
                meta.type_name.as_str(),
                "INT"
                    | "INT UNSIGNED"
                    | "BIGINT"
                    | "BIGINT UNSIGNED"
                    | "TINYINT"
                    | "TINYINT UNSIGNED"
                    | "SMALLINT"
                    | "SMALLINT UNSIGNED"
                    | "FLOAT"
                    | "DOUBLE"
                    | "DECIMAL"
                    | "NUMERIC"
            );
            if numeric {
                112.0
            } else {
                176.0
            }
        }
    }
}

pub fn view<'a>(result: &'a QueryResult, state: &'a TableState) -> Element<'a, Message> {
    table::table(
        state.header_id.clone(),
        state.body_id.clone(),
        &state.columns,
        &result.rows,
        state.target.sync_fn(),
    )
    .on_column_resize(state.target.resize_fn(), state.target.release())
    .min_column_width(MIN_COLUMN_WIDTH)
    .divider_width(1.0)
    .cell_padding([5, 8])
    .into()
}

/// Sort rows in place for the spike (Phase 4 moves sorting into `grid-core`
/// as a server-side ORDER BY). Nulls stay last in both directions.
pub fn sort_result(result: &mut QueryResult, column: usize, ascending: bool) {
    if column >= result.columns.len() {
        return;
    }
    result.rows.sort_by(|left, right| {
        let left_cell = &left[column];
        let right_cell = &right[column];
        match (left_cell.is_null(), right_cell.is_null()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                let ordering = compare_cells(left_cell, right_cell);
                if ascending {
                    ordering
                } else {
                    ordering.reverse()
                }
            }
        }
    });
}

fn compare_cells(left: &CellValue, right: &CellValue) -> Ordering {
    use CellValue::{Date, DateTime, Decimal, Float, Int, Json, Text, Time, UInt, Unknown};

    match (left, right) {
        (Int(a), Int(b)) => a.cmp(b),
        (UInt(a), UInt(b)) => a.cmp(b),
        (Int(a), UInt(b)) => i128::from(*a).cmp(&i128::from(*b)),
        (UInt(a), Int(b)) => i128::from(*a).cmp(&i128::from(*b)),
        (Int(a), Float(b)) => (*a as f64).total_cmp(b),
        (UInt(a), Float(b)) => (*a as f64).total_cmp(b),
        (Float(a), Int(b)) => a.total_cmp(&(*b as f64)),
        (Float(a), UInt(b)) => a.total_cmp(&(*b as f64)),
        (Float(a), Float(b)) => a.total_cmp(b),
        (Decimal(a), Decimal(b)) => compare_decimal(a, b),
        (Decimal(a), Int(b)) => compare_decimal(a, &b.to_string()),
        (Int(a), Decimal(b)) => compare_decimal(&a.to_string(), b),
        (Decimal(a), UInt(b)) => compare_decimal(a, &b.to_string()),
        (UInt(a), Decimal(b)) => compare_decimal(&a.to_string(), b),
        (Date(a), Date(b))
        | (DateTime(a), DateTime(b))
        | (Time(a), Time(b))
        | (Text(a), Text(b))
        | (Json(a), Json(b))
        | (Unknown(a), Unknown(b)) => a.to_lowercase().cmp(&b.to_lowercase()),
        _ => left
            .display()
            .to_lowercase()
            .cmp(&right.display().to_lowercase()),
    }
}

fn compare_decimal(left: &str, right: &str) -> Ordering {
    match (left.parse::<f64>(), right.parse::<f64>()) {
        (Ok(a), Ok(b)) => a.total_cmp(&b),
        _ => left.cmp(right),
    }
}
