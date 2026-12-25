//! Minimal bounded JSON parser and canonical string writer.

mod parse;
mod write;

pub(crate) use parse::parse;
pub(crate) use write::{write_json_string, write_u64};

/// Strictly parsed JSON value. Numbers can only be unsigned integers.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum JsonValue {
    Null,
    Bool(bool),
    UInt(u64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}
