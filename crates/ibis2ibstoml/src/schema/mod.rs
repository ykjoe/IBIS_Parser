//! Private adapter from schema TOML declarations to converter decisions.
//!
//! The adapter keeps canonical paths, not a second recursive schema model. Each
//! declaration is read from `ibstoml_schema` when a pipeline stage needs it.

pub(crate) use crate::backend::Occurrence;
pub(crate) use ibstoml_schema::ibs_schema::PathGuessError;
use ibstoml_schema::ibs_schema::embedded_schema;
use toml::Value;

pub(crate) const FILE_HEADER_CONTAINER: &str = "File_Header";
pub(crate) const TERMINATOR_KEYWORD: &str = "end";
pub(crate) const IV_COLUMN_NAMES: [&str; 4] = ["Voltage", "I(typ)", "I(min)", "I(max)"];
pub(crate) const VT_COLUMN_NAMES: [&str; 4] = ["Time", "V(typ)", "V(min)", "V(max)"];
pub(crate) const CORNER_NAMES: [&str; 3] = ["typ", "min", "max"];

pub(crate) mod keyword_level {
    pub(crate) const TERMINATOR: usize = 0;
    pub(crate) const ROOT: usize = 1;
    pub(crate) const SECOND_LEVEL: usize = 2;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SectionFormat {
    FileHeader,
    Text,
    TextLines,
    Table,
    IvTable,
    VtTable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeaderFormat {
    None,
    Text,
    TextLines,
    TableHeader,
    Corner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParamType {
    Text,
    Quantity,
    Corner,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParamSpec {
    pub(crate) key: String,
    pub(crate) param_type: ParamType,
}

/// One resolved declaration path, or the converter-owned virtual file-header node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum KeywordSpec {
    Declared { path: String },
    FileHeader,
}

impl KeywordSpec {
    pub(crate) fn declared(path: String) -> Self {
        Self::Declared { path }
    }

    pub(crate) fn file_header() -> Self {
        Self::FileHeader
    }

    pub(crate) fn path(&self) -> Option<&str> {
        match self {
            Self::Declared { path } => Some(path),
            Self::FileHeader => None,
        }
    }

    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Declared { path } => path.rsplit('.').next().unwrap_or(path),
            Self::FileHeader => FILE_HEADER_CONTAINER,
        }
    }

    pub(crate) fn occurrence(&self) -> Occurrence {
        match self {
            Self::Declared { path } => {
                if embedded_schema().value(path).is_some_and(Value::is_array) {
                    Occurrence::Multiple
                } else {
                    Occurrence::Once
                }
            }
            Self::FileHeader => Occurrence::Once,
        }
    }

    pub(crate) fn format(&self) -> SectionFormat {
        match self {
            Self::FileHeader => SectionFormat::FileHeader,
            Self::Declared { path } => {
                let raw = schema_string(&format!("{path}.__schema__.format"));
                match raw {
                    "file_header" => SectionFormat::FileHeader,
                    "text" => SectionFormat::Text,
                    "textlines" => SectionFormat::TextLines,
                    "table" => SectionFormat::Table,
                    "IV-table" => SectionFormat::IvTable,
                    "VT-table" => SectionFormat::VtTable,
                    _ => panic!("ibis_schema.toml: unknown format `{raw}` at `{path}`"),
                }
            }
        }
    }

    pub(crate) fn header_format(&self) -> HeaderFormat {
        match self {
            Self::FileHeader => HeaderFormat::None,
            Self::Declared { path } => {
                let raw = schema_string(&format!("{path}.__schema__.header"));
                match raw {
                    "none" => HeaderFormat::None,
                    "text" => HeaderFormat::Text,
                    "textlines" => HeaderFormat::TextLines,
                    "table_header" => HeaderFormat::TableHeader,
                    "corner" => HeaderFormat::Corner,
                    _ => panic!("ibis_schema.toml: unknown header format `{raw}` at `{path}`"),
                }
            }
        }
    }

    pub(crate) fn is_required(&self) -> bool {
        match self {
            Self::Declared { path } => embedded_schema()
                .value(&format!("{path}.__schema__.required"))
                .and_then(Value::as_bool)
                .unwrap_or_else(|| panic!("ibis_schema.toml: missing required flag at `{path}`")),
            Self::FileHeader => false,
        }
    }

    pub(crate) fn parameters(&self) -> Vec<ParamSpec> {
        let Some(path) = self.path() else {
            return Vec::new();
        };
        let Some(parameters) = embedded_schema()
            .value(&format!("{path}.__param__"))
            .and_then(Value::as_table)
        else {
            return Vec::new();
        };

        parameters
            .iter()
            .map(|(key, value)| ParamSpec {
                key: key.clone(),
                param_type: parse_param_type(value.as_str().unwrap_or(""), path, key),
            })
            .collect()
    }

    pub(crate) fn parameter(&self, query_name: &str) -> Option<ParamSpec> {
        let path = self.path()?;
        let parameter_path = embedded_schema()
            .param(&format!("{path}.{query_name}"))
            .ok()?;
        let key = parameter_path.rsplit('.').next()?.to_string();
        let raw_type = embedded_schema().value(&parameter_path)?.as_str()?;
        Some(ParamSpec {
            key: key.clone(),
            param_type: parse_param_type(raw_type, path, &key),
        })
    }

    pub(crate) fn children(&self) -> Vec<Self> {
        let schema = embedded_schema();
        let child_paths = match self {
            Self::Declared { path } => schema.keyword_children(Some(path)),
            Self::FileHeader => schema.keyword_children(None),
        }
        .unwrap_or_else(|error| panic!("ibis_schema.toml: cannot enumerate children: {error}"));

        child_paths
            .into_iter()
            .filter(|path| !matches!(self, Self::FileHeader) || is_file_header_path(path))
            .map(Self::declared)
            .collect()
    }
}

/// Resolves a keyword query without assuming a parent scope.
pub(crate) fn resolve_keyword(query_path: &str) -> Result<KeywordSpec, PathGuessError> {
    embedded_schema()
        .keyword(query_path)
        .map(KeywordSpec::declared)
}

/// Resolves a keyword query inside an AST parent scope, including flattened descendants.
pub(crate) fn resolve_keyword_in_scope(
    keyword: &str,
    parent: Option<&KeywordSpec>,
) -> Result<KeywordSpec, PathGuessError> {
    let query_path = match parent.and_then(KeywordSpec::path) {
        Some(parent_path) => format!("{parent_path}.{keyword}"),
        None => keyword.to_string(),
    };
    let candidates = match embedded_schema().keyword(&query_path) {
        Ok(path) => vec![path],
        Err(PathGuessError::NotFound) => return Err(PathGuessError::NotFound),
        Err(PathGuessError::MultipleMatches { candidates }) => candidates,
    };

    let candidates: Vec<String> = candidates
        .into_iter()
        .filter(|path| match parent {
            Some(KeywordSpec::Declared { path: parent_path }) => {
                path.starts_with(&format!("{parent_path}."))
            }
            Some(KeywordSpec::FileHeader) => is_file_header_path(path),
            None => true,
        })
        .collect();

    match candidates.as_slice() {
        [path] => Ok(KeywordSpec::declared(path.clone())),
        [] => Err(PathGuessError::NotFound),
        _ => Err(PathGuessError::MultipleMatches { candidates }),
    }
}

pub(crate) fn is_file_header_keyword(keyword: &str) -> bool {
    embedded_schema()
        .keyword_children(None)
        .unwrap_or_else(|error| panic!("ibis_schema.toml: cannot enumerate root keywords: {error}"))
        .iter()
        .any(|path| {
            is_file_header_path(path)
                && path
                    .rsplit('.')
                    .next()
                    .is_some_and(|name| normalize_keyword(name) == normalize_keyword(keyword))
        })
}

pub(crate) fn is_file_header_container(keyword: &str) -> bool {
    normalize_keyword(keyword) == normalize_keyword(FILE_HEADER_CONTAINER)
}

pub(crate) fn keyword_level(keyword: &str) -> Option<usize> {
    let candidates = match embedded_schema().keyword(keyword) {
        Ok(path) => vec![path],
        Err(PathGuessError::NotFound) => return None,
        Err(PathGuessError::MultipleMatches { candidates }) => candidates,
    };
    candidates
        .iter()
        .filter(|path| !is_file_header_path(path))
        .map(|path| path.split('.').count())
        .min()
}

pub(crate) fn normalize_keyword(keyword: &str) -> String {
    let lowered = keyword
        .trim()
        .chars()
        .map(|character| match character {
            '_' => ' ',
            other => other.to_ascii_lowercase(),
        })
        .collect::<String>();
    lowered.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn to_snake_key(name: &str) -> String {
    let mut key = String::with_capacity(name.len());
    let mut previous_is_separator = false;
    for character in name.trim().chars() {
        if character.is_ascii_alphanumeric() {
            key.push(character.to_ascii_lowercase());
            previous_is_separator = false;
        } else if character.is_ascii_whitespace() || character == '_' || character == '-' {
            if !key.is_empty() && !previous_is_separator {
                key.push('_');
                previous_is_separator = true;
            }
        } else {
            key.push(character);
            previous_is_separator = false;
        }
    }
    while key.ends_with('_') {
        key.pop();
    }
    key
}

fn schema_string(path: &str) -> &'static str {
    embedded_schema()
        .value(path)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("ibis_schema.toml: expected a string at `{path}`"))
}

fn is_file_header_path(path: &str) -> bool {
    embedded_schema()
        .value(&format!("{path}.__schema__.format"))
        .and_then(Value::as_str)
        == Some("file_header")
}

fn parse_param_type(raw: &str, path: &str, key: &str) -> ParamType {
    match raw {
        "text" => ParamType::Text,
        "quantity" => ParamType::Quantity,
        "corner" => ParamType::Corner,
        _ => panic!("ibis_schema.toml: unknown parameter type `{raw}` at `{path}.{key}`"),
    }
}
