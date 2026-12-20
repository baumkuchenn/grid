//! UI-agnostic MySQL core for Grid.
//!
//! This crate must never depend on a UI toolkit. The Iced app (and any future
//! egui fallback) talks to MySQL only through these types.

pub mod connection;
pub mod error;
pub mod query;
pub mod value;

pub use connection::{ConnectionProfile, PoolManager};
pub use error::CoreError;
pub use query::{ColumnMeta, QueryResult};
pub use value::CellValue;
