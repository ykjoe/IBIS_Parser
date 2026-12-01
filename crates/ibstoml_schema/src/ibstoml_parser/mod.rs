//! Second kind of read — the **information**: what a concrete `.ibs.toml` contains.
//!
//! This module does one thing and stops: read the file into a [`toml::Table`]. Every
//! later question is answered by walking that table, so nothing is indexed, mirrored
//! or cached on disk.
//!
//! The only place where this module consults the settings is [`typed`], which asks
//! [`crate::ibs_schema`] for the declared type of a parameter and interprets the TOML
//! value accordingly. Everything else is plain TOML reading.
//!
//! # Examples
//!
//! ```rust
//! use ibstoml_schema::ibstoml_parser;
//!
//! let document = ibstoml_parser::from_text(r#"
//! [Component.Pin]
//! pin = { header = ["col0", "name"], data = [["1", "PA0"]] }
//! "#)
//! .expect("valid TOML");
//!
//! assert!(ibstoml_parser::at(&document, "Component.Pin.pin").is_some());
//! ```

use std::fs;
use std::io;
use std::path::Path;

use toml::{Table, Value};

/// Reads `.ibs.toml` text into a table.
pub fn from_text(text: &str) -> Result<Table, toml::de::Error> {
    toml::from_str(text)
}

/// Reads an `.ibs.toml` file into a table.
pub fn from_file<P: AsRef<Path>>(path: P) -> io::Result<Table> {
    let text = fs::read_to_string(path)?;
    from_text(&text).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// Reads any value of the document by TOML path (`"Component.Pin.pin"`).
///
/// The walk is the same one the settings use: array segments take element `0` unless
/// an index is written (`"Component[1]"`).
pub fn at<'a>(table: &'a Table, path: &str) -> Option<&'a Value> {
    let segments: Vec<&str> = path.split('.').collect();
    crate::ibs_schema::read_value_by_segments(table, &segments)
}

/// Reads one parameter according to the type the schema declares for it.
///
/// Takes the document `table`, the keyword `path` and the parameter `param`; returns
/// `None` when the schema does not declare that parameter or the value does not have
/// the declared shape.
pub fn typed<'a>(table: &'a Table, path: &str, param: &str) -> Option<ParamValue<'a>> {
    let schema = crate::ibs_schema::embedded_schema();
    let param_path = schema.param(&format!("{path}.{param}")).ok()?;
    let declared_format = schema.value(&param_path)?.as_str()?;
    let value = at(table, &format!("{path}.{param}"))?;

    match declared_format {
        "corner" => corner_view(value).map(ParamValue::Corner),
        "text" | "quantity" => value.as_str().map(ParamValue::Text),
        _ => None,
    }
}

/// A borrowed view of one parameter value.
///
/// It owns nothing and converts nothing: the text stays byte-identical
/// (`"1.65V"` is still `"1.65V"`) and a corner stays the three values the emitter
/// wrote.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParamValue<'a> {
    /// `text` and `quantity` parameters, as written.
    Text(&'a str),
    /// `corner` parameters: the three elements of `data`.
    Corner(Corner<'a>),
}

/// The three elements of a corner value, in IBIS order (typical, minimum, maximum).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner<'a> {
    pub typ: &'a Value,
    pub min: &'a Value,
    pub max: &'a Value,
}

impl Corner<'_> {
    /// The element names, in the order [`Corner`] stores them.
    pub const NAMES: [&'static str; 3] = ["typ", "min", "max"];

    /// Reads one element as text, without converting it.
    pub fn text(&self, index: usize) -> Option<&str> {
        match index {
            0 => self.typ.as_str(),
            1 => self.min.as_str(),
            2 => self.max.as_str(),
            _ => None,
        }
    }
}

/// Reads the emitter's corner layout: `{ header = [...], data = [typ, min, max] }`.
fn corner_view(value: &Value) -> Option<Corner<'_>> {
    let data = value.as_table()?.get("data")?.as_array()?;
    if data.len() < 3 {
        return None;
    }
    Some(Corner {
        typ: &data[0],
        min: &data[1],
        max: &data[2],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reference document produced by the emitter.
    const REFERENCE: &str = include_str!("../../../../tests/examples/f103c8.ibs.toml");

    fn reference() -> Table {
        from_text(REFERENCE).expect("the reference document is valid TOML")
    }

    #[test]
    fn test_reads_a_file_header_and_a_single_keyword() {
        let document = reference();
        assert_eq!(
            at(&document, "File_Header.ibis_ver").and_then(Value::as_str),
            Some("2.1")
        );
        assert_eq!(
            at(&document, "Component.component").and_then(Value::as_str),
            Some("STM32F103C8")
        );
    }

    #[test]
    fn test_array_of_tables_takes_the_first_element() {
        let document = reference();
        // An array segment is unwrapped: the path lands on element zero's table.
        assert!(at(&document, "Component").is_some_and(Value::is_table));
        assert_eq!(
            at(&document, "Component[0].Manufacturer.manufacturer").and_then(Value::as_str),
            Some("STMicroelectronics NV")
        );
        assert_eq!(
            at(&document, "Component.Manufacturer.manufacturer").and_then(Value::as_str),
            Some("STMicroelectronics NV")
        );
        assert!(at(&document, "Component[9]").is_none());
    }

    #[test]
    fn test_table_keyword_keeps_its_header_and_rows() {
        let document = reference();
        let pin = at(&document, "Component.Pin.pin").expect("`pin` is present");
        let table = pin.as_table().expect("`pin` is a table");
        let header = table
            .get("header")
            .and_then(Value::as_array)
            .expect("header");
        assert_eq!(header.len(), 6);
        assert_eq!(header[0].as_str(), Some("col0"));
        let data = table.get("data").and_then(Value::as_array).expect("data");
        assert!(!data.is_empty());
    }

    #[test]
    fn test_typed_reads_quantity_as_written() {
        let document = reference();
        assert_eq!(
            typed(&document, "Model", "vmeas"),
            Some(ParamValue::Text("1.65V"))
        );
    }

    #[test]
    fn test_typed_reads_a_corner_as_three_elements() {
        let document = reference();
        let value = typed(&document, "Model", "c_comp").expect("c_comp is a corner");
        let ParamValue::Corner(corner) = value else {
            panic!("c_comp must read as a corner");
        };
        assert_eq!(corner.text(0), Some("1.12p"));
        assert_eq!(corner.text(1), Some("0.79p"));
        assert_eq!(corner.text(2), Some("1.15p"));
    }

    #[test]
    fn test_typed_ignores_parameters_the_schema_does_not_declare() {
        let document = reference();
        // `pin` is the keyword's own table value, not a declared parameter.
        assert_eq!(typed(&document, "Component.Pin", "pin"), None);
    }

    #[test]
    fn test_missing_paths_answer_none() {
        let document = reference();
        assert!(at(&document, "Component.Nope").is_none());
        assert!(at(&document, "Nope").is_none());
    }

    #[test]
    fn test_from_file_reports_io_errors() {
        assert!(from_file("tests/examples/does_not_exist.ibs.toml").is_err());
    }
}
