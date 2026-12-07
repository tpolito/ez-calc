//! ez-calc engine: Soulver-style notepad calculations on top of fend-core.
//!
//! This crate has no UI dependencies so it can back the desktop app, the CLI,
//! and (later) other front-ends.

pub mod currency;
pub mod format;
pub mod reference;
pub mod highlight;
pub mod rewrite;
pub mod sheet;

pub use currency::Rates;
pub use format::FormatOptions;
pub use highlight::{Token, TokenKind, highlight_line};
pub use sheet::{LineKind, LineOutput, Sheet};
