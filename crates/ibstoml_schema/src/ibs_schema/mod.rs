//! First kind of read — the **settings** of the IBIS structure.
//!
//! [`ibis_schema`] holds nothing but the parsed `ibis_schema.toml` document and
//! answers, one method per question, what a keyword or a parameter is *supposed* to
//! look like. The answers are read from [`ibis_schema::content`] on demand; nothing is
//! mirrored into other structures.
//!
//! The three vocabularies are plain enums with no `impl` on purpose: they are the
//! shared spelling of the answers, so any other file can `match` on them, while the
//! parsing of a spelling string lives in one place — the methods below.
//!
//! # Paths
//!
//! A path is the TOML path, dot separated, exactly as `ibis_schema.toml` spells it:
//!
//! | Path | Resolves to |
//! |------|-------------|
//! | `"Component"` | top-level `[[Component]]` (array → element `0`) |
//! | `"Component.Pin"` | `["Component"][0]["Pin"]` |
//! | `"Component.Pin.__param__.R_pin"` | `["Component"][0]["Pin"]["__param__"]["R_pin"]` |
//! | `"Notes"` | top-level `[Notes]`; file header entries are plain top-level keys |
//!
//! An array segment takes element `0` unless an index is written: `"Component[1]"`.
//! Segment matching is case-insensitive and treats `_` as a space, and a segment that
//! matches nothing is retried as several levels split on `_` — so `"Component_Pin"`
//! reaches `Component.Pin`. Every keyword is addressed by its **full path**: a bare
//! keyword name is never searched for, because several sections share one
//! (`Pin Mapping`, `Pulldown`) and a name alone does not identify a section.
//!
//! # Examples
//!
//! ```rust
//! use ibstoml_schema::ibs_schema::{
//!     embedded_schema, IbisKeywordFormat, IbisKwHeadFormat, IbisKwParamFormat,
//! };
//!
//! let settings = embedded_schema();
//!
//! assert_eq!(settings.keyword_format("Component.Pin"), Some(IbisKeywordFormat::Table));
//! assert_eq!(settings.header_format("Component.Pin"), Some(IbisKwHeadFormat::TableHeader));
//! assert_eq!(
//!     settings.param_format("Component.Pin", "R_pin"),
//!     Some(IbisKwParamFormat::Quantity)
//! );
//! assert_eq!(settings.keyword_level("Component.Pin"), 2);
//! assert_eq!(settings.is_required("Component.Pin"), Some(true));
//! ```

use std::fs;
use std::io;
use std::path::Path;
use std::sync::OnceLock;

use toml::{Table, Value};



////////////////////////////////////////////////////////////////////////////
// # Vocabularies
// 
////////////////////////////////////////////////////////////////////////////

/// `__schema__.format` — how the content below a keyword is organized.
///
/// Plain vocabulary: no `impl`. The spelling → variant mapping lives in
/// [`ibis_schema::keyword_format`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IbisKeywordFormat {
    /// A file header entry (`IBIS ver`, `File name`, `Notes`, …).
    FileHeader,
    /// A single record; the identifier may go to the header, the rest to params.
    Text,
    /// Free text spanning several lines.
    TextLines,
    /// Tabular or list-shaped data (row-oriented).
    Table,
    /// An I-V curve with the fixed `Voltage / I(typ) / I(min) / I(max)` columns.
    IvTable,
    /// A V-t waveform: fixture params followed by the fixed `Time / V(typ) / …` rows.
    VtTable,
}

/// `__header__.format` — how the text right after a keyword is organized.
///
/// Plain vocabulary: no `impl`. The spelling → variant mapping lives in
/// [`ibis_schema::header_format`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IbisKwHeadFormat {
    /// No text follows the keyword.
    None,
    /// A single text / identifier token.
    Text,
    /// Free text spanning several lines.
    TextLines,
    /// A header row naming the table columns.
    TableHeader,
    /// One corner triple (`typ min max`).
    Corner,
}

/// The declared value type of one `__param__` entry.
///
/// Plain vocabulary: no `impl`. The spelling → variant mapping lives in
/// [`ibis_schema::param_format`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IbisKwParamFormat {
    /// Text, enumeration or name.
    Text,
    /// A physical quantity carrying its unit (`1.65V`, `10mA`).
    Quantity,
    /// A corner triple (`typ min max`).
    Corner,
}


////////////////////////////////////////////////////////////////////////////
// # The settings
//
////////////////////////////////////////////////////////////////////////////

/// The structural source embedded at compile time (byte-identical to `ibis_schema.toml`).
pub const SCHEMA_SOURCE: &str = include_str!("../ibis_schema.toml");

/// The IBIS structure settings: nothing but the parsed schema document.
#[allow(non_camel_case_types)]
pub struct ibis_schema {
    /// The whole `ibis_schema.toml` content, read into memory.
    content: Table,
}

/// Process-wide cache of the embedded schema.
static EMBEDDED_SCHEMA: OnceLock<ibis_schema> = OnceLock::new();

/// Returns the settings embedded at compile time.
///
/// Parsing happens on the first call; a malformed embedded schema is a programming
/// error, so it panics rather than returning a result.
pub fn embedded_schema() -> &'static ibis_schema {
    EMBEDDED_SCHEMA.get_or_init(|| {
        ibis_schema::from_text(SCHEMA_SOURCE)
            .unwrap_or_else(|error| panic!("ibis_schema.toml is not valid TOML: {error}"))
    })
}

impl ibis_schema {
    /// Reads settings from schema TOML text.
    pub fn from_text(text: &str) -> Result<Self, toml::de::Error> {
        let content: Table = toml::from_str(text)?;
        Ok(Self { content })
    }

    /// Reads settings from a schema TOML file.
    pub fn from_file<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        let text = fs::read_to_string(path)?;
        Self::from_text(&text).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    /// Returns the whole document, for callers that need a raw view.
    pub fn content(&self) -> &Table {
        &self.content
    }



    //==========================================================================
    // # Read Helper Functions
    //  
    //==========================================================================

    /// Returns the raw TOML value at `path`.
    ///
    /// The path has to be complete: a bare keyword name is not searched for, since a
    /// name alone cannot identify a section (see the module documentation).
    pub fn value(&self, path: &str) -> Option<&Value> {
        read_value_by_segments(&self.content, &path.split('.').collect::<Vec<&str>>())
    }

    /// Returns a keyword's own table (metadata keys and child keywords included).
    pub fn keyword(&self, path: &str) -> Option<&Table> {
        self.value(path)?.as_table()
    }



    //==========================================================================
    //  # Keyword Schema settings
    //  a keyword include __header__ and __schema__ sub-tables, and may include
    //  __param__ sub-table
    //==========================================================================

    /// `__schema__.format` of a keyword.
    ///
    /// Unrecognized spellings answer `None`, so a schema typo never turns into a
    /// silently wrong variant.
    pub fn keyword_format(&self, path: &str) -> Option<IbisKeywordFormat> {
        match self.value(&format!("{path}.__schema__.format"))?.as_str()? {
            "file_header" => Some(IbisKeywordFormat::FileHeader),
            "text" => Some(IbisKeywordFormat::Text),
            "textlines" => Some(IbisKeywordFormat::TextLines),
            "table" => Some(IbisKeywordFormat::Table),
            "IV-table" => Some(IbisKeywordFormat::IvTable),
            "VT-table" => Some(IbisKeywordFormat::VtTable),
            _ => None,
        }
    }

    /// `__schema__.required` of a keyword.
    pub fn is_required(&self, path: &str) -> Option<bool> {
        self.value(&format!("{path}.__schema__.required"))?.as_bool()
    }

    /// `__header__.format` of a keyword.
    pub fn header_format(&self, path: &str) -> Option<IbisKwHeadFormat> {
        match self.value(&format!("{path}.__header__.format"))?.as_str()? {
            "none" => Some(IbisKwHeadFormat::None),
            "text" => Some(IbisKwHeadFormat::Text),
            "textlines" => Some(IbisKwHeadFormat::TextLines),
            "table_header" => Some(IbisKwHeadFormat::TableHeader),
            "corner" => Some(IbisKwHeadFormat::Corner),
            _ => None,
        }
    }

    /// Whether the keyword is `[[X]]` (multiple) rather than `[X]` (single).
    pub fn is_multiple_keyword(&self, path: &str) -> Option<bool> {
        let trimmed = path.trim();
        let (parent_path, keyword_name) = match trimmed.rsplit_once('.') {
            Some((parent, name)) => (parent, name),
            None if !trimmed.is_empty() => ("", trimmed),
            None => return None,
        };

        let value = if parent_path.is_empty() {
            read_table_key(&self.content, keyword_name)?
        } else {
            read_table_key(self.keyword(parent_path)?, keyword_name)?
        };
        Some(matches!(value, Value::Array(_)))
    }

    /// The child keywords of a keyword, in declaration order.
    pub fn child_keywords(&self, path: &str) -> Option<Vec<&str>> {
        Some(
            self.keyword(path)?
                .keys()
                .map(String::as_str)
                .filter(|key| !key.starts_with("__"))
                .collect(),
        )
    }

    /// The keyword depth: one segment per level (`"Component"` → 1, `"Component.Pin"` → 2).
    pub fn keyword_level(&self, path: &str) -> usize {
        path.split('.').count()
    }



    //==========================================================================
    // # Param settings
    //  
    //==========================================================================
    /// The `__param__` sub-table of a keyword, in declaration order.
    pub fn param_table(&self, path: &str) -> Option<&Table> {
        self.value(&format!("{path}.__param__"))?.as_table()
    }

    /// The declared parameter names, in declaration order (which is the column order).
    pub fn param_names(&self, path: &str) -> Option<Vec<&str>> {
        self.param_table(path).map(|table| table.keys().map(String::as_str).collect())
    }

    /// The declared type of one parameter.
    ///
    /// Unrecognized spellings answer `None`; a parameter the schema does not declare
    /// answers `None` too.
    pub fn param_format(&self, path: &str, param: &str) -> Option<IbisKwParamFormat> {
        match read_table_key(self.param_table(path)?, param)?.as_str()? {
            "text" => Some(IbisKwParamFormat::Text),
            "quantity" => Some(IbisKwParamFormat::Quantity),
            "corner" => Some(IbisKwParamFormat::Corner),
            _ => None,
        }
    }

}



////////////////////////////////////////////////////////////////////////////
// # Read Helper Functions
//  
////////////////////////////////////////////////////////////////////////////

/// Walks `segments` down from `root`, unwrapping array segments — shared with the
/// `.ibs.toml` reader, which resolves paths the same way.
///
/// A segment that matches no key is retried as several levels split on `_` or
/// whitespace, so `"Component_Pin"` still reaches `Component.Pin`. Exact matches are
/// tried first, which keeps parameter keys such as `signal_name` intact.
pub(crate) fn read_value_by_segments<'a>(root: &'a Table, segments: &[&str]) -> Option<&'a Value> {
    let (segment, rest) = segments.split_first()?;

    // An array element may be asked for explicitly: `"Component[1]"`.
    let mut name = segment.trim();
    let mut index = 0;
    if let Some(head) = name.strip_suffix(']')
        && let Some(opening) = head.rfind('[')
    {
        index = head[opening + 1..].parse::<usize>().unwrap_or(0);
        name = &head[..opening];
    }

    let Some(found) = read_table_key(root, name) else {
        let parts: Vec<&str> = segment
            .split(|character: char| character == '_' || character.is_ascii_whitespace())
            .filter(|part| !part.is_empty())
            .collect();
        if parts.len() < 2 {
            return None;
        }
        let mut widened: Vec<&str> = parts;
        widened.extend_from_slice(rest);
        return read_value_by_segments(root, &widened);
    };

    // `[[X]]` is an array of tables; a segment takes element `0` unless indexed.
    let value = match found {
        Value::Array(items) => items.get(index)?,
        other => other,
    };
    if rest.is_empty() {
        return Some(value);
    }
    read_value_by_segments(value.as_table()?, rest)
}

/// Looks up one key exactly, then case-insensitively with `_` folded into a space.
fn read_table_key<'a>(table: &'a Table, name: &str) -> Option<&'a Value> {
    if let Some(value) = table.get(name) {
        return Some(value);
    }
    let folded = normalize_key(name);
    table
        .iter()
        .find(|(key, _)| normalize_key(key) == folded)
        .map(|(_, value)| value)
}

/// Folds a key for comparison: lowercase, `_` and whitespace collapse to one space.
fn normalize_key(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for character in text.trim().chars() {
        if character == '_' || character.is_ascii_whitespace() {
            folded.push(' ');
        } else {
            folded.push(character.to_ascii_lowercase());
        }
    }
    folded.split_whitespace().collect::<Vec<&str>>().join(" ")
}



////////////////////////////////////////////////////////////////////////////
// # Tests
//
////////////////////////////////////////////////////////////////////////////
#[cfg(test)]
mod tests {
    use super::*;

    /// Collects `(path, section table)` for every registered section.
    fn collect_sections<'a>(root: &'a Table, prefix: &str, out: &mut Vec<(String, &'a Table)>) {
        for (key, value) in root {
            if key.starts_with("__") {
                continue;
            }
            let table = match value {
                Value::Table(table) => table,
                Value::Array(items) => match items.first().and_then(Value::as_table) {
                    Some(table) => table,
                    None => continue,
                },
                _ => continue,
            };
            let path = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
            out.push((path.clone(), table));
            collect_sections(table, &path, out);
        }
    }

    #[test]
    fn test_embedded_schema_is_a_plain_table() {
        let settings = embedded_schema();
        assert!(settings.content().contains_key("Component"));
        assert!(settings.content().contains_key("Notes"));
        assert!(ibis_schema::from_text(SCHEMA_SOURCE).is_ok());
    }

    #[test]
    fn test_path_walking_reaches_metadata_and_params() {
        let settings = embedded_schema();

        assert_eq!(
            settings.value("Component.Pin.__schema__.format").and_then(Value::as_str),
            Some("table")
        );
        assert_eq!(
            settings.value("Component.Pin.__param__.R_pin").and_then(Value::as_str),
            Some("quantity")
        );

        // A `[[X]]` segment takes element zero without an explicit index.
        assert!(settings.value("Component").is_some());
        assert!(settings.value("Component[0]").is_some());
        assert!(settings.value("Component.Pin.Nope").is_none());
    }

    #[test]
    fn test_settings_of_component_pin() {
        let settings = embedded_schema();

        assert_eq!(
            settings.keyword_format("Component.Pin"),
            Some(IbisKeywordFormat::Table)
        );
        assert_eq!(
            settings.header_format("Component.Pin"),
            Some(IbisKwHeadFormat::TableHeader)
        );
        assert_eq!(settings.is_required("Component.Pin"), Some(true));
        assert_eq!(settings.is_multiple_keyword("Component.Pin"), Some(false));
        assert_eq!(settings.is_multiple_keyword("Component"), Some(true));
        assert_eq!(settings.keyword_level("Component.Pin"), 2);

        assert_eq!(
            settings.param_names("Component.Pin"),
            Some(vec!["col0", "signal_name", "model_name", "R_pin", "L_pin", "C_pin"])
        );
        assert_eq!(settings.child_keywords("Component.Pin"), Some(Vec::new()));
        assert_eq!(
            settings.param_format("Component.Pin", "R_pin"),
            Some(IbisKwParamFormat::Quantity)
        );
        assert_eq!(settings.param_format("Component.Pin", "nope"), None);
    }

    #[test]
    fn test_parameter_names_keep_their_symbols() {
        let settings = embedded_schema();
        assert_eq!(
            settings.param_format("Model.Ramp", "dv/dt_r"),
            Some(IbisKwParamFormat::Corner)
        );
        assert_eq!(
            settings.param_format("Model.Model_Spec", "vinh+"),
            Some(IbisKwParamFormat::Corner)
        );
    }

    #[test]
    fn test_path_segments_are_matched_case_insensitively() {
        let settings = embedded_schema();
        assert_eq!(settings.keyword_format("component.pin"), Some(IbisKeywordFormat::Table));
        assert_eq!(settings.keyword_format("Component_Pin"), Some(IbisKeywordFormat::Table));
    }

    #[test]
    fn test_a_bare_keyword_name_is_not_searched() {
        let settings = embedded_schema();

        // Ambiguous names need their full path: a name alone identifies nothing.
        assert_eq!(settings.keyword_format("Pin"), None);
        assert_eq!(settings.keyword_format("Pin Mapping"), None);
        assert_eq!(settings.keyword_format("Pulldown"), None);

        // Full paths answer, and each scope keeps its own section.
        assert_eq!(
            settings.keyword_format("Component.Pin_Mapping"),
            Some(IbisKeywordFormat::Table)
        );
        assert_eq!(
            settings.keyword_format("Model.Pulldown"),
            Some(IbisKeywordFormat::IvTable)
        );
        assert_eq!(
            settings.keyword_format("Submodel.Pulldown"),
            Some(IbisKeywordFormat::IvTable)
        );
    }

    #[test]
    fn test_file_header_entries_are_plain_top_level_keywords() {
        let settings = embedded_schema();
        let expected = [
            "IBIS_Ver", "Comment_Char", "File_Name", "File_Rev", "Date", "Source", "Notes",
            "Disclaimer", "Copyright",
        ];
        for keyword in expected {
            assert_eq!(
                settings.keyword_format(keyword),
                Some(IbisKeywordFormat::FileHeader)
            );
            assert_eq!(settings.keyword_level(keyword), 1);
        }
        assert_eq!(settings.keyword_format("Component"), Some(IbisKeywordFormat::Text));
    }

    #[test]
    fn test_every_section_declares_known_metadata() {
        let settings = embedded_schema();
        let mut sections: Vec<(String, &Table)> = Vec::new();
        collect_sections(settings.content(), "", &mut sections);
        assert!(sections.len() > 60, "the schema must expose every section");

        for (path, _) in &sections {
            assert!(
                settings.keyword_format(path).is_some(),
                "`{path}` has no known format"
            );
            assert!(
                settings.header_format(path).is_some(),
                "`{path}` has no known header format"
            );
            assert!(settings.is_required(path).is_some(), "`{path}` has no required flag");
        }
    }

    #[test]
    fn test_every_declared_param_format_is_known() {
        let settings = embedded_schema();
        let mut sections: Vec<(String, &Table)> = Vec::new();
        collect_sections(settings.content(), "", &mut sections);

        for (path, _) in &sections {
            let Some(names) = settings.param_names(path) else { continue };
            for param in names {
                assert!(
                    settings.param_format(path, param).is_some(),
                    "`{path}.{param}` has no known format"
                );
            }
        }
    }

    #[test]
    fn test_unknown_spellings_answer_none() {
        let settings = ibis_schema::from_text(
            r#"
[Weird]
__schema__ = {required = false, format = "iv-table"}
__header__ = {format = "table"}
__param__  = {amount = "float"}
"#,
        )
        .expect("valid TOML");

        assert_eq!(settings.keyword_format("Weird"), None);
        assert_eq!(settings.header_format("Weird"), None);
        assert_eq!(settings.param_format("Weird", "amount"), None);
    }
}
