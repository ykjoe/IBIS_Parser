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
//! Schema paths are exact and complete. Array-of-tables declarations are addressable
//! without an array index (`"Component"`); `"Component[1]"` is accepted only when an
//! explicit array element is present. Schema lookup performs no case folding,
//! separator aliasing, or partial-keyword search. Candidate searches are separate.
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

/// `__schema__.header` — how the text right after a keyword is organized.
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
        read_value_strict(&self.content, &path.split('.').collect::<Vec<&str>>())
    }

    /// Validates a complete keyword path and returns the declaration path unchanged.
    pub fn keyword<'a>(&self, path: &'a str) -> Option<&'a str> {
        self.keyword_table(path).map(|_| path)
    }

    /// Returns a keyword's own table (metadata keys and child keywords included).
    pub fn keyword_table(&self, path: &str) -> Option<&Table> {
        let value = strict_keyword_value(&self.content, path)?;
        let table = value.as_table()?;
        table.get("__schema__")?.as_table()?;
        Some(table)
    }

    /// Validates a logical parameter path and returns its actual TOML path.
    ///
    /// For example, `Component.Pin.R_pin` becomes
    /// `Component.Pin.__param__.R_pin`.
    pub fn param(&self, path: &str) -> Option<String> {
        let (keyword_path, param) = path.rsplit_once('.')?;
        self.keyword(keyword_path)?;
        let param_table = self.param_table(keyword_path)?;
        param_table.get(param)?;
        Some(format!("{keyword_path}.__param__.{param}"))
    }

    /// Returns every full keyword path whose final keyword name matches `candidate`.
    /// Candidate lookup folds case and separators; declaration order is preserved.
    pub fn keyword_candidates(&self, candidate: &str) -> Vec<String> {
        let normalized = normalize_candidate(candidate);
        let mut out = Vec::new();
        collect_keyword_candidates(&self.content, "", &normalized, &mut out);
        out
    }

    /// Returns every full parameter path matching `candidate`, in declaration order.
    pub fn param_candidates(&self, candidate: &str) -> Vec<String> {
        let normalized = normalize_candidate(candidate);
        let mut out = Vec::new();
        collect_param_candidates(&self.content, "", &normalized, &mut out);
        out
    }

    /// Returns parameter paths matching both a keyword candidate and a parameter
    /// candidate, in declaration order.
    ///
    /// A keyword candidate without a dot matches the final keyword segment; one
    /// containing a dot matches the complete keyword path.
    pub fn keyword_param_candidates(
        &self,
        keyword_candidate: &str,
        param_candidate: &str,
    ) -> Vec<String> {
        let normalized_keyword = normalize_candidate(keyword_candidate);
        let normalized_param = normalize_candidate(param_candidate);
        let mut out = Vec::new();
        collect_keyword_param_candidates(
            &self.content,
            "",
            &normalized_keyword,
            &normalized_param,
            &mut out,
        );
        out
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
        self.value(&format!("{path}.__schema__.required"))?
            .as_bool()
    }

    /// `__schema__.header` of a keyword.
    pub fn header_format(&self, path: &str) -> Option<IbisKwHeadFormat> {
        match self.value(&format!("{path}.__schema__.header"))?.as_str()? {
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
        if trimmed.is_empty() {
            return None;
        }
        let value = strict_raw_value(&self.content, &trimmed.split('.').collect::<Vec<&str>>())?;
        Some(matches!(value, Value::Array(_)))
    }

    /// The child keywords of a keyword, in declaration order.
    pub fn child_keywords(&self, path: &str) -> Option<Vec<&str>> {
        Some(
            self.keyword_table(path)?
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
        self.param_table(path)
            .map(|table| table.keys().map(String::as_str).collect())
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

/// Strict schema traversal: exact keys only, with array indices only for explicit
/// array-of-table selectors. It is intentionally separate from document lookup.
fn read_value_strict<'a>(root: &'a Table, segments: &[&str]) -> Option<&'a Value> {
    let (segment, rest) = segments.split_first()?;
    let (name, explicit_index) = if let Some(opening) = segment.find('[') {
        if !segment.ends_with(']') || segment[opening + 1..segment.len() - 1].is_empty() {
            return None;
        }
        let name = &segment[..opening];
        let index = segment[opening + 1..segment.len() - 1]
            .parse::<usize>()
            .ok()?;
        (name, Some(index))
    } else {
        (*segment, None)
    };
    if name.is_empty() {
        return None;
    }
    let found = root.get(name)?;
    let value = match found {
        Value::Array(items) => {
            let index = explicit_index.unwrap_or(0);
            items.get(index)?
        }
        other => {
            if explicit_index.is_some() {
                return None;
            }
            other
        }
    };
    if rest.is_empty() {
        Some(value)
    } else {
        read_value_strict(value.as_table()?, rest)
    }
}

fn strict_keyword_value<'a>(root: &'a Table, path: &str) -> Option<&'a Value> {
    read_value_strict(root, &path.split('.').collect::<Vec<&str>>())
}

fn strict_raw_value<'a>(root: &'a Table, segments: &[&str]) -> Option<&'a Value> {
    let (segment, rest) = segments.split_first()?;
    let found = root.get(*segment)?;
    if rest.is_empty() {
        Some(found)
    } else {
        match found {
            Value::Table(table) => strict_raw_value(table, rest),
            Value::Array(items) => strict_raw_value(items.first()?.as_table()?, rest),
            _ => None,
        }
    }
}

fn normalize_candidate(text: &str) -> String {
    normalize_key(text)
}

fn collect_keyword_candidates(root: &Table, prefix: &str, candidate: &str, out: &mut Vec<String>) {
    for (key, value) in root {
        if key.starts_with("__") {
            continue;
        }
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        let table = match value {
            Value::Table(table) => Some(table),
            Value::Array(items) => items.first().and_then(Value::as_table),
            _ => None,
        };
        let Some(table) = table else { continue };
        if normalize_candidate(key) == *candidate {
            out.push(path.clone());
        }
        collect_keyword_candidates(table, &path, candidate, out);
    }
}

fn collect_param_candidates(root: &Table, prefix: &str, candidate: &str, out: &mut Vec<String>) {
    collect_keyword_candidates_inner(root, prefix, candidate, out);
}

fn collect_keyword_param_candidates(
    root: &Table,
    prefix: &str,
    keyword_candidate: &str,
    param_candidate: &str,
    out: &mut Vec<String>,
) {
    for (key, value) in root {
        if key.starts_with("__") {
            continue;
        }
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        let table = match value {
            Value::Table(table) => Some(table),
            Value::Array(items) => items.first().and_then(Value::as_table),
            _ => None,
        };
        let Some(table) = table else { continue };

        let keyword_matches = if keyword_candidate.contains('.') {
            normalize_candidate(&path) == keyword_candidate
        } else {
            normalize_candidate(key) == keyword_candidate
        };
        if keyword_matches
            && let Some(param_table) = table.get("__param__").and_then(Value::as_table)
        {
            for param in param_table.keys() {
                if normalize_candidate(param) == param_candidate {
                    out.push(format!("{path}.__param__.{param}"));
                }
            }
        }

        collect_keyword_param_candidates(table, &path, keyword_candidate, param_candidate, out);
    }
}

fn collect_keyword_candidates_inner(
    root: &Table,
    prefix: &str,
    candidate: &str,
    out: &mut Vec<String>,
) {
    for (key, value) in root {
        if key.starts_with("__") {
            continue;
        }
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        let table = match value {
            Value::Table(table) => Some(table),
            Value::Array(items) => items.first().and_then(Value::as_table),
            _ => None,
        };
        let Some(table) = table else { continue };
        if let Some(param_table) = table.get("__param__").and_then(Value::as_table) {
            for param in param_table.keys() {
                if normalize_candidate(param) == *candidate {
                    out.push(format!("{path}.__param__.{param}"));
                }
            }
        }
        collect_keyword_candidates_inner(table, &path, candidate, out);
    }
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
            let path = if prefix.is_empty() {
                key.clone()
            } else {
                format!("{prefix}.{key}")
            };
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
            settings
                .value("Component.Pin.__schema__.format")
                .and_then(Value::as_str),
            Some("table")
        );
        assert_eq!(
            settings
                .value("Component.Pin.__param__.R_pin")
                .and_then(Value::as_str),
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
            Some(vec![
                "col0",
                "signal_name",
                "model_name",
                "R_pin",
                "L_pin",
                "C_pin"
            ])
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
    fn test_schema_paths_are_not_case_folded_or_alias_matched() {
        let settings = embedded_schema();
        assert_eq!(
            settings.keyword_format("Component.Pin"),
            Some(IbisKeywordFormat::Table)
        );
        assert_eq!(settings.value("component.pin"), None);
        assert_eq!(settings.value("Component_Pin"), None);
        assert_eq!(settings.value("Pin"), None);
    }

    #[test]
    fn test_keyword_and_param_validation_are_composable() {
        let settings = embedded_schema();
        assert_eq!(settings.keyword("Component.Pin"), Some("Component.Pin"));
        assert_eq!(settings.keyword("Pin"), None);
        assert_eq!(settings.keyword("Component.__schema__"), None);
        assert_eq!(
            settings.param("Component.Pin.R_pin"),
            Some("Component.Pin.__param__.R_pin".to_string())
        );
        assert_eq!(settings.param("Component.Pin.nope"), None);
        assert_eq!(
            settings
                .value(&settings.param("Component.Pin.R_pin").unwrap())
                .and_then(Value::as_str),
            Some("quantity")
        );
    }

    #[test]
    fn test_candidate_searches_are_separate_and_ordered() {
        let settings = embedded_schema();
        let pins = settings.keyword_candidates("Pin");
        assert!(!pins.is_empty());
        assert!(
            pins.iter()
                .all(|path| path.ends_with(".Pin") || path == "Pin")
        );
        assert_eq!(
            settings
                .param_candidates("R_pin")
                .first()
                .map(String::as_str),
            Some("Component.Pin.__param__.R_pin")
        );
        assert_eq!(
            settings.keyword_param_candidates("Package", "r_pkg"),
            vec!["Component.Package.__param__.r_pkg"]
        );
        assert_eq!(
            settings.keyword_param_candidates("Component.Package", "R_pkg"),
            vec!["Component.Package.__param__.r_pkg"]
        );
    }

    #[test]
    fn test_header_is_under_schema_metadata() {
        let settings = embedded_schema();
        assert_eq!(
            settings.header_format("Component.Pin"),
            Some(IbisKwHeadFormat::TableHeader)
        );
        assert_eq!(
            settings
                .value("Component.Pin.__schema__.header")
                .and_then(Value::as_str),
            Some("table_header")
        );
        assert_eq!(settings.value("Component.Pin.__header__.format"), None);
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
            "IBIS_Ver",
            "Comment_Char",
            "File_Name",
            "File_Rev",
            "Date",
            "Source",
            "Notes",
            "Disclaimer",
            "Copyright",
        ];
        for keyword in expected {
            assert_eq!(
                settings.keyword_format(keyword),
                Some(IbisKeywordFormat::FileHeader)
            );
            assert_eq!(settings.keyword_level(keyword), 1);
        }
        assert_eq!(
            settings.keyword_format("Component"),
            Some(IbisKeywordFormat::Text)
        );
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
            assert!(
                settings.is_required(path).is_some(),
                "`{path}` has no required flag"
            );
        }
    }

    #[test]
    fn test_every_declared_param_format_is_known() {
        let settings = embedded_schema();
        let mut sections: Vec<(String, &Table)> = Vec::new();
        collect_sections(settings.content(), "", &mut sections);

        for (path, _) in &sections {
            let Some(names) = settings.param_names(path) else {
                continue;
            };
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
