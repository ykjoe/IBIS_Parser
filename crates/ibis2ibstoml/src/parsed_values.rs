//! Parser-owned typed values produced from IBIS text.
//!
//! These types belong to the conversion crate: schema crates provide declarations,
//! while this module represents values parsed by the converter.

/// Key used for source lines not accounted for by a declared parameter.
pub const UNMATCHED_LINES_KEY: &str = "lines";

/// A corner triple in typical, minimum, maximum order.
#[derive(Debug, Clone, PartialEq)]
pub struct Corner(pub String, pub String, pub String);

/// A row-oriented table with source header and row text preserved.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedTable {
    pub header: Vec<String>,
    pub data: Vec<Vec<String>>,
}

/// The typed value carried by one parsed field.
#[derive(Debug, Clone, PartialEq)]
pub enum ParsedValue {
    Text(String),
    Corner(Corner),
    Table(ParsedTable),
    Lines(Vec<String>),
}

/// One parsed keyword field.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedField {
    pub key: String,
    pub value: ParsedValue,
}

impl ParsedField {
    pub fn self_value(key: &str, value: ParsedValue) -> ParsedField {
        ParsedField {
            key: key.to_string(),
            value,
        }
    }

    pub fn unmatched(lines: Vec<String>) -> ParsedField {
        ParsedField {
            key: UNMATCHED_LINES_KEY.to_string(),
            value: ParsedValue::Lines(lines),
        }
    }
}
