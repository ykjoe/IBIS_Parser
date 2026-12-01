---
name: ibstoml-schema-call
description: Use when reading or changing IBIS structural settings, loading .ibs.toml documents, querying schema paths or consuming ibstoml_schema from parser code.
---

# Using `ibstoml_schema`

Use this skill when code needs to read IBIS structural declarations or inspect a concrete `.ibs.toml` document. The crate provides two related but distinct reading surfaces; choose the one that matches the data being queried.

For the maintained overview and examples, consult [`docs/ibstoml_schema_guide.md`](../../../docs/ibstoml_schema_guide.md). Use this skill for the task workflow and decision points below.

When interpreting declarations in `crates/ibstoml_schema/src/ibis_schema.toml`, also consult the [ibis-schema-toml-config reference](../ibis-schema-toml-config/SKILL.md), which explains each declaration and its downstream meaning.

## Choose the Reading Surface

| Need | Use |
|------|-----|
| Ask what the IBIS structure declares: keyword format, nesting, required status, parameters or value format | `ibstoml_schema::ibs_schema` |
| Read values that are present in a `.ibs.toml` document | `ibstoml_schema::ibstoml_parser` |
| Read a document value according to the embedded schema's declared parameter type | `ibstoml_parser::typed` |

`crates/ibstoml_schema/src/ibis_schema.toml` is the structural source of truth. Do not copy its keyword, parameter or format declarations into parser constants or ad hoc string matching.

## Read Structural Settings

Use the embedded schema for normal parser consumers:

```rust
use ibstoml_schema::ibs_schema::embedded_schema;

let schema = embedded_schema();
let keyword_path = schema.keyword("Component.Pin").expect("unique keyword");
let format = schema
    .value(&format!("{keyword_path}.__schema__.format"))
    .and_then(toml::Value::as_str);
assert_eq!(format, Some("table"));

let parameter_path = schema.param("Component.Pin.R_pin").expect("unique parameter");
assert_eq!(
    schema.value(&parameter_path).and_then(toml::Value::as_str),
    Some("quantity")
);
```

The embedded schema is parsed once and cached. It is suitable when the application uses the repository's standard IBIS declarations.

For caller-provided schema text or files, construct an `ibis_schema` and query that value:

```rust
use ibstoml_schema::ibs_schema::ibis_schema;

let custom_schema_text = "[Foo.__schema__]\nformat = \"text\"\n";
let schema = ibis_schema::from_text(custom_schema_text).expect("valid schema TOML");
let keyword_path = schema.keyword("Foo").expect("unique keyword");
let format = schema
    .value(&format!("{keyword_path}.__schema__.format"))
    .and_then(toml::Value::as_str);
assert_eq!(format, Some("text"));
```

`ibis_schema::from_text` returns a TOML deserialization error. `ibis_schema::from_file` returns an I/O error, mapping invalid TOML to `InvalidData`.

Common structural queries:

- Exact raw declaration: `value(path)`.
- Path guessing: `keyword(query_path)` and `param(query_path)` return a canonical path only when the guess is unique. Both return `PathGuessError::NotFound` or `PathGuessError::MultipleMatches { candidates }` otherwise.
- Child enumeration: `keyword_children(None)` enumerates root keywords; `keyword_children(Some(parent_path))` enumerates direct children in declaration order. Parent-path ambiguity is returned, never silently resolved.

Compose queries by passing a guessed path to `value`, for example `schema.value(&format!("{keyword_path}.__schema__.header"))`. Matching is case-insensitive and folds underscores and whitespace; it does not correct spelling errors. For ambiguous guesses, callers choose a candidate explicitly.

## Read `.ibs.toml` Documents

Use `ibstoml_parser` to parse a document and inspect values without creating a second document model:

```rust
use ibstoml_schema::ibstoml_parser;

let document = ibstoml_parser::from_text(
    "[Component.Pin]\npin = { header = [\"name\"], data = [[\"PA0\"]] }\n",
)
.expect("valid TOML");

let pin = ibstoml_parser::at(&document, "Component.Pin.pin");
assert!(pin.is_some());
```

Document-reading functions:

- `from_text(text)` parses TOML text into a `toml::Table`.
- `from_file(path)` reads and parses a TOML file.
- `at(table, path)` returns a borrowed `toml::Value` at the requested path.
- `typed(table, path, param)` returns a schema-aware borrowed `ParamValue` when the declaration and value shape match.

`ParamValue::Text` is used for text and quantity values; `ParamValue::Corner` exposes the corner's `typ`, `min` and `max` entries. These are borrowed views: values are not converted, scaled or normalized.

## Paths and Ordering

- Use a full dotted path when context is known, such as `Component.Pin`; bare names may resolve ambiguously because the same keyword can occur under different parents.
- Array segments select element `0` by default. Use an explicit index such as `Component[1]` to select another array element.
- `value` requires an exact complete path. `keyword` and `param` guess canonical paths, normalizing case and separators.
- Keep declaration order when consuming parameter names or child keywords; TOML is configured to preserve order because callers can depend on it.
- A missing key, invalid array index or incompatible table/value shape returns `None` from lookups.

## Important Limitation

`ibstoml_parser::typed` consults `ibs_schema::embedded_schema()`. It always uses the crate's embedded schema, not a caller-provided `ibis_schema` instance. If a document is associated with a custom schema, query that custom instance with `param` and `value`, then interpret the document value explicitly; do not use `typed` as though it accepted a custom schema.

## Workflow

1. Read the relevant module source and confirm the declaration or document shape before changing a consumer.
2. Use `ibs_schema` for structural declarations and `ibstoml_parser` for concrete document values; avoid mixing their responsibilities.
3. Keep schema changes in `ibis_schema.toml` and update focused tests for the affected query or consumer behavior.
4. Preserve source text and declaration order; do not add duplicate fallback metadata in parser code.
5. Run the focused schema tests and, when a consumer changes, that consumer's tests. For cross-crate changes, run:

   ```sh
   cargo test --workspace
   cargo fmt --all -- --check
   ```