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
//! `value` reads an exact TOML path. `keyword` and `param` guess canonical paths
//! from complete paths, partial paths, or final names:
//!
//! | Path | Resolves to |
//! |------|-------------|
//! | `"Component"` | top-level `[[Component]]` (array → element `0`) |
//! | `"Component.Pin"` | `["Component"][0]["Pin"]` |
//! | `"Component.Pin.__param__.R_pin"` | `["Component"][0]["Pin"]["__param__"]["R_pin"]` |
//! | `"Notes"` | top-level `[Notes]`; file header entries are plain top-level keys |
//!
//! A complete path that matches after case/separator normalization resolves uniquely.
//! Otherwise, guesses use matching path suffixes and then the final name; all matches
//! are ordered from most to least contextual, with declaration order breaking ties.
//! Multiple guesses are reported in [`PathGuessError::MultipleMatches`]. Matching
//! does not correct spelling errors. Array-of-tables declarations are addressable by
//! their keyword path without an array index (`"Component"`); reading that terminal
//! path returns the raw array, while walking through it selects element zero.
//!
//! # Examples
//!
//! ```rust
//! use ibstoml_schema::ibs_schema::embedded_schema;
//!
//! let settings = embedded_schema();
//! let keyword = settings.keyword("Component.Pin").expect("one matching keyword");
//! let format = settings
//!     .value(&format!("{keyword}.__schema__.format"))
//!     .and_then(toml::Value::as_str);
//! assert_eq!(format, Some("table"));
//!
//! let parameter = settings.param("Component.Pin.R_pin").expect("one matching parameter");
//! assert_eq!(
//!     settings.value(&parameter).and_then(toml::Value::as_str),
//!     Some("quantity")
//! );
//! ```
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::OnceLock;

use toml::{Table, Value};

////////////////////////////////////////////////////////////////////////////
// # The settings
//
////////////////////////////////////////////////////////////////////////////

/// The structural source embedded at compile time (byte-identical to `ibis_schema.toml`).
const SCHEMA_SOURCE: &str = include_str!("../ibis_schema.toml");

/// Why a schema path guess did not resolve to exactly one path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathGuessError {
    /// No declaration matched the supplied path.
    NotFound,
    /// More than one declaration matched. Candidates are ordered from most to least
    /// contextual, with schema declaration order breaking ties.
    MultipleMatches {
        /// Every matching canonical path, including the first suggested choice.
        candidates: Vec<String>,
    },
}

impl fmt::Display for PathGuessError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PathGuessError::NotFound => formatter.write_str("no matching schema path"),
            PathGuessError::MultipleMatches { candidates } => {
                write!(
                    formatter,
                    "multiple schema paths match: {}",
                    candidates.join(", ")
                )
            }
        }
    }
}

impl std::error::Error for PathGuessError {}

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

    /// Guesses a full keyword path from a complete, partial, or bare path.
    ///
    /// An exact normalized full path resolves directly. Otherwise, all guesses are
    /// ranked by how many trailing path segments match, with declaration order
    /// breaking ties. Multiple matches are returned in the error payload.
    pub fn keyword(&self, query_path: &str) -> Result<String, PathGuessError> {
        let query = normalize_path(query_path).ok_or(PathGuessError::NotFound)?;
        let mut guesses = Vec::new();
        collect_keyword_guesses(&self.content, "", &query, &mut guesses);
        resolve_path_guesses(guesses)
    }

    /// Guesses a full parameter TOML path from a complete, partial, or bare path.
    ///
    /// `Component.Pin.R_pin` and `Component.Pin.__param__.R_pin` both resolve to
    /// `Component.Pin.__param__.R_pin`.
    ///
    /// An exact normalized full path resolves directly. Otherwise, all guesses are
    /// ranked by how many trailing path segments match, with declaration order
    /// breaking ties. Multiple matches are returned in the error payload.
    pub fn param(&self, query_path: &str) -> Result<String, PathGuessError> {
        let query = normalize_param_path(query_path).ok_or(PathGuessError::NotFound)?;
        let mut guesses = Vec::new();
        collect_param_guesses(&self.content, "", &query, &mut guesses);
        resolve_path_guesses(guesses)
    }

    /// Returns direct child keyword paths in schema declaration order.
    ///
    /// `None` enumerates top-level keywords. `Some(parent_path)` guesses the parent
    /// path first, so an ambiguous parent is returned as
    /// [`PathGuessError::MultipleMatches`].
    pub fn keyword_children(
        &self,
        parent_path: Option<&str>,
    ) -> Result<Vec<String>, PathGuessError> {
        let (table, prefix) = match parent_path {
            Some(query_path) => {
                let path = self.keyword(query_path)?;
                let value = self.value(&path).ok_or(PathGuessError::NotFound)?;
                let table = keyword_table(value).ok_or(PathGuessError::NotFound)?;
                (table, path)
            }
            None => (&self.content, String::new()),
        };

        Ok(table
            .keys()
            .filter(|key| !key.starts_with("__"))
            .map(|key| {
                if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                }
            })
            .collect())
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
    if rest.is_empty() && explicit_index.is_none() {
        return Some(found);
    }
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

#[derive(Debug)]
struct RankedPath {
    path: String,
    matching_segments: usize,
    exact: bool,
}

fn resolve_path_guesses(mut guesses: Vec<RankedPath>) -> Result<String, PathGuessError> {
    let exact_matches: Vec<String> = guesses
        .iter()
        .filter(|guess| guess.exact)
        .map(|guess| guess.path.clone())
        .collect();
    if !exact_matches.is_empty() {
        return resolve_candidates(exact_matches);
    }

    guesses.sort_by_key(|guess| std::cmp::Reverse(guess.matching_segments));
    let candidates = guesses.into_iter().map(|guess| guess.path).collect();
    resolve_candidates(candidates)
}

fn resolve_candidates(candidates: Vec<String>) -> Result<String, PathGuessError> {
    match candidates.as_slice() {
        [] => Err(PathGuessError::NotFound),
        [candidate] => Ok(candidate.clone()),
        _ => Err(PathGuessError::MultipleMatches { candidates }),
    }
}

fn normalize_path(path: &str) -> Option<Vec<String>> {
    let trimmed_path = path.trim();
    if trimmed_path.is_empty() {
        return None;
    }
    let segments: Vec<String> = trimmed_path.split('.').map(normalize_key).collect();
    segments
        .iter()
        .all(|segment| !segment.is_empty())
        .then_some(segments)
}

fn normalize_param_path(path: &str) -> Option<Vec<String>> {
    let mut segments = normalize_path(path)?;
    if segments.len() >= 2 && segments[segments.len() - 2] == "__param__" {
        segments.remove(segments.len() - 2);
    }
    Some(segments)
}

fn keyword_table(value: &Value) -> Option<&Table> {
    match value {
        Value::Table(table) => Some(table),
        Value::Array(items) => items.first()?.as_table(),
        _ => None,
    }
}

fn matching_suffix_segments(query: &[String], candidate: &[String]) -> usize {
    let max_segments = query.len().min(candidate.len());
    (1..=max_segments)
        .rev()
        .find(|segment_count| {
            query[query.len() - segment_count..] == candidate[candidate.len() - segment_count..]
        })
        .unwrap_or(0)
}

fn collect_keyword_guesses(
    root: &Table,
    prefix: &str,
    query: &[String],
    out: &mut Vec<RankedPath>,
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
        let Some(normalized_path) = normalize_path(&path) else {
            continue;
        };
        let matching_segments = matching_suffix_segments(query, &normalized_path);
        if matching_segments > 0 {
            out.push(RankedPath {
                exact: normalized_path == query,
                path: path.clone(),
                matching_segments,
            });
        }
        collect_keyword_guesses(table, &path, query, out);
    }
}

fn collect_param_guesses(root: &Table, prefix: &str, query: &[String], out: &mut Vec<RankedPath>) {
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
                let logical_path = format!("{path}.{param}");
                let Some(normalized_path) = normalize_path(&logical_path) else {
                    continue;
                };
                let matching_segments = matching_suffix_segments(query, &normalized_path);
                if matching_segments > 0 {
                    out.push(RankedPath {
                        exact: normalized_path == query,
                        path: format!("{path}.__param__.{param}"),
                        matching_segments,
                    });
                }
            }
        }

        collect_param_guesses(table, &path, query, out);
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
        assert!(settings.content.contains_key("Component"));
        assert!(settings.content.contains_key("Notes"));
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
        assert!(settings.value("Component").is_some_and(Value::is_array));
        assert!(settings.value("Component[0]").is_some());
        assert!(settings.value("Component.Pin.Nope").is_none());
    }

    #[test]
    fn test_settings_of_component_pin() {
        let settings = embedded_schema();

        assert_eq!(
            settings
                .value("Component.Pin.__schema__.format")
                .and_then(Value::as_str),
            Some("table")
        );
        assert_eq!(
            settings
                .value("Component.Pin.__schema__.header")
                .and_then(Value::as_str),
            Some("table_header")
        );
        assert_eq!(
            settings
                .value("Component.Pin.__schema__.required")
                .and_then(Value::as_bool),
            Some(true)
        );
        assert!(settings.value("Component.Pin").is_some_and(Value::is_table));
        assert!(settings.value("Component").is_some_and(Value::is_array));

        let parameters = settings
            .value("Component.Pin.__param__")
            .and_then(Value::as_table)
            .expect("Component.Pin declares a parameter table");
        assert_eq!(
            parameters.keys().map(String::as_str).collect::<Vec<_>>(),
            [
                "col0",
                "signal_name",
                "model_name",
                "R_pin",
                "L_pin",
                "C_pin"
            ]
        );
        assert_eq!(
            settings
                .value("Component.Pin.__param__.R_pin")
                .and_then(Value::as_str),
            Some("quantity")
        );
        assert!(
            settings
                .value("Component.Pin")
                .and_then(Value::as_table)
                .is_some_and(|table| table.keys().all(|key| key.starts_with("__")))
        );
    }

    #[test]
    fn test_parameter_names_keep_their_symbols() {
        let settings = embedded_schema();
        assert_eq!(
            settings
                .value("Model.Ramp.__param__.dv/dt_r")
                .and_then(Value::as_str),
            Some("corner")
        );
        assert_eq!(
            settings
                .value("Model.Model_Spec.__param__.vinh+")
                .and_then(Value::as_str),
            Some("corner")
        );
    }

    #[test]
    fn test_schema_paths_are_not_case_folded_or_alias_matched() {
        let settings = embedded_schema();
        assert_eq!(
            settings
                .value("Component.Pin.__schema__.format")
                .and_then(Value::as_str),
            Some("table")
        );
        assert_eq!(settings.value("component.pin"), None);
        assert_eq!(settings.value("Component_Pin"), None);
        assert_eq!(settings.value("Pin"), None);
        assert_eq!(
            settings.keyword("component.pin").as_deref(),
            Ok("Component.Pin")
        );
    }

    #[test]
    fn test_keyword_and_param_guesses_are_composable() {
        let settings = embedded_schema();
        assert_eq!(
            settings.keyword("Component.Pin").as_deref(),
            Ok("Component.Pin")
        );
        assert_eq!(
            settings.keyword("component.pin").as_deref(),
            Ok("Component.Pin")
        );
        assert_eq!(
            settings.param("Component.Pin.R_pin"),
            Ok("Component.Pin.__param__.R_pin".to_string())
        );
        assert_eq!(
            settings.param("Component.Pin.__param__.R_pin"),
            Ok("Component.Pin.__param__.R_pin".to_string())
        );
        assert_eq!(
            settings
                .value(&settings.param("Component.Pin.R_pin").unwrap())
                .and_then(Value::as_str),
            Some("quantity")
        );
    }

    #[test]
    fn test_bare_keyword_and_parameter_guesses_report_all_matches() {
        let settings = embedded_schema();
        let Err(PathGuessError::MultipleMatches {
            candidates: pulldowns,
        }) = settings.keyword("Pulldown")
        else {
            panic!("bare `Pulldown` should produce multiple schema paths");
        };
        assert_eq!(
            pulldowns,
            vec![
                "Model.Pulldown".to_string(),
                "Submodel.Pulldown".to_string(),
                "Test_Load.Pulldown".to_string(),
            ]
        );
        assert_eq!(
            settings.param("R_pin"),
            Ok("Component.Pin.__param__.R_pin".to_string())
        );
    }

    #[test]
    fn test_guesses_report_no_match_and_rank_more_context_first() {
        let settings = ibis_schema::from_text(
            r#"
[Alpha]
[Alpha.Package]
__schema__ = { required = false, format = "text", header = "none" }
[Alpha.Package.__param__]
r_pkg = "quantity"

[Beta]
[Beta.Package]
__schema__ = { required = false, format = "text", header = "none" }
[Beta.Package.__param__]
r_pkg = "corner"
"#,
        )
        .expect("valid schema TOML");

        assert_eq!(
            settings.keyword("Alpha.Package").as_deref(),
            Ok("Alpha.Package")
        );
        assert_eq!(
            settings.param("Alpha.Package.R_pkg"),
            Ok("Alpha.Package.__param__.r_pkg".to_string())
        );
        assert_eq!(settings.keyword("missing"), Err(PathGuessError::NotFound));
        assert_eq!(
            settings.param("Package.missing"),
            Err(PathGuessError::NotFound)
        );

        assert_eq!(
            settings.keyword("Package"),
            Err(PathGuessError::MultipleMatches {
                candidates: vec!["Alpha.Package".to_string(), "Beta.Package".to_string()],
            })
        );
        assert_eq!(
            settings.param("Package.r_pkg"),
            Err(PathGuessError::MultipleMatches {
                candidates: vec![
                    "Alpha.Package.__param__.r_pkg".to_string(),
                    "Beta.Package.__param__.r_pkg".to_string(),
                ],
            })
        );
        assert_eq!(
            settings.keyword_children(Some("Package")),
            Err(PathGuessError::MultipleMatches {
                candidates: vec!["Alpha.Package".to_string(), "Beta.Package".to_string()],
            })
        );
    }

    #[test]
    fn test_keyword_children_enumerate_root_and_direct_children_in_order() {
        let settings = embedded_schema();
        let roots = settings
            .keyword_children(None)
            .expect("top-level declarations are enumerable");
        assert!(roots.contains(&"Component".to_string()));
        assert!(roots.contains(&"Notes".to_string()));

        let component_children = settings
            .keyword_children(Some("Component"))
            .expect("Component has a unique path");
        assert_eq!(
            &component_children[..3],
            [
                "Component.Manufacturer",
                "Component.Package",
                "Component.Pin"
            ]
        );
        assert_eq!(
            settings.keyword_children(Some("No such parent")),
            Err(PathGuessError::NotFound)
        );
    }

    #[test]
    fn test_header_is_under_schema_metadata() {
        let settings = embedded_schema();
        assert_eq!(
            settings
                .value("Component.Pin.__schema__.header")
                .and_then(Value::as_str),
            Some("table_header")
        );
        assert_eq!(settings.value("Component.Pin.__header__.format"), None);
    }

    #[test]
    fn test_bare_keyword_guess_reports_ambiguity() {
        let settings = embedded_schema();

        let Err(PathGuessError::MultipleMatches { candidates }) = settings.keyword("Pulldown")
        else {
            panic!("bare `Pulldown` should be ambiguous");
        };
        assert_eq!(
            candidates,
            vec![
                "Model.Pulldown".to_string(),
                "Submodel.Pulldown".to_string(),
                "Test_Load.Pulldown".to_string(),
            ]
        );
        assert_eq!(
            settings.keyword("Model.Pulldown").as_deref(),
            Ok("Model.Pulldown")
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
            let path = settings
                .keyword(keyword)
                .expect("one matching header keyword");
            assert_eq!(
                settings
                    .value(&format!("{path}.__schema__.format"))
                    .and_then(Value::as_str),
                Some("file_header")
            );
        }
        assert_eq!(
            settings
                .value("Component.__schema__.format")
                .and_then(Value::as_str),
            Some("text")
        );
    }

    #[test]
    fn test_every_section_declares_known_metadata() {
        let settings = embedded_schema();
        let mut sections: Vec<(String, &Table)> = Vec::new();
        collect_sections(&settings.content, "", &mut sections);
        assert!(sections.len() > 60, "the schema must expose every section");

        for (path, _) in &sections {
            assert!(
                settings
                    .value(&format!("{path}.__schema__.format"))
                    .and_then(Value::as_str)
                    .is_some(),
                "`{path}` has no known format"
            );
            assert!(
                settings
                    .value(&format!("{path}.__schema__.header"))
                    .and_then(Value::as_str)
                    .is_some(),
                "`{path}` has no known header format"
            );
            assert!(
                settings
                    .value(&format!("{path}.__schema__.required"))
                    .and_then(Value::as_bool)
                    .is_some(),
                "`{path}` has no required flag"
            );
        }
    }

    #[test]
    fn test_every_declared_param_format_is_known() {
        let settings = embedded_schema();
        let mut sections: Vec<(String, &Table)> = Vec::new();
        collect_sections(&settings.content, "", &mut sections);

        for (path, _) in &sections {
            let Some(parameters) = settings
                .value(&format!("{path}.__param__"))
                .and_then(Value::as_table)
            else {
                continue;
            };
            for (param, value) in parameters {
                assert!(
                    matches!(value.as_str(), Some("text" | "quantity" | "corner")),
                    "`{path}.{param}` has no known format"
                );
                assert!(
                    settings
                        .param(&format!("{path}.{param}"))
                        .is_ok_and(
                            |parameter_path| parameter_path == format!("{path}.__param__.{param}")
                        ),
                    "`{path}.{param}` does not resolve to its declaration"
                );
            }
        }
    }
}
