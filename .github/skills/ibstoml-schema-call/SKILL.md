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
use ibstoml_schema::ibs_schema::{
    embedded_schema, IbisKeywordFormat, IbisKwHeadFormat, IbisKwParamFormat,
};

let schema = embedded_schema();
let keyword_format = schema.keyword_format("Component.Pin");
let header_format = schema.header_format("Component.Pin");
let parameter_format = schema.param_format("Component.Pin", "R_pin");

assert_eq!(keyword_format, Some(IbisKeywordFormat::Table));
assert_eq!(header_format, Some(IbisKwHeadFormat::TableHeader));
assert_eq!(parameter_format, Some(IbisKwParamFormat::Quantity));
```

The embedded schema is parsed once and cached. It is suitable when the application uses the repository's standard IBIS declarations.

For caller-provided schema text or files, construct an `ibis_schema` and query that value:

```rust
use ibstoml_schema::ibs_schema::ibis_schema;

let custom_schema_text = "[Foo.__schema__]\nformat = \"text\"\n";
let schema = ibis_schema::from_text(custom_schema_text).expect("valid schema TOML");
let format = schema.keyword_format("Foo");
assert_eq!(format, Some(ibstoml_schema::ibs_schema::IbisKeywordFormat::Text));
```

`ibis_schema::from_text` returns a TOML deserialization error. `ibis_schema::from_file` returns an I/O error, mapping invalid TOML to `InvalidData`.

Common structural queries:

- Raw declarations: `value(path)`, `keyword_table(path)`, `content()`.
- Strict path validation: `keyword(path)` returns the validated keyword path; `param(path)` returns the validated `__param__` TOML path.
- Separate candidate lookup: `keyword_candidates(candidate)`, `param_candidates(candidate)`, `keyword_param_candidates(keyword, param)`.
- Formats: `keyword_format(path)`, `header_format(path)`, `param_format(path, param)`.
- Constraints: `is_required(path)`, `is_multiple_keyword(path)`.
- Declaration order and hierarchy: `param_table(path)`, `param_names(path)`, `child_keywords(path)`, `keyword_level(path)`.

Unknown paths, absent declarations and unsupported format spellings generally return `None`; `keyword_level` returns the number of dotted path segments.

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

- Use a full dotted path, such as `Component.Pin`, rather than a bare keyword name; the same keyword may occur under different parents.
- Array segments select element `0` by default. Use an explicit index such as `Component[1]` to select another array element.
- Lookup first tries an exact key. Its fallback matching is case-insensitive and folds underscores and whitespace for separator matching.
- Keep declaration order when consuming parameter names or child keywords; TOML is configured to preserve order because callers can depend on it.
- A missing key, invalid array index or incompatible table/value shape returns `None` from lookups.

## Important Limitation

`ibstoml_parser::typed` consults `ibs_schema::embedded_schema()`. It always uses the crate's embedded schema, not a caller-provided `ibis_schema` instance. If a document is associated with a custom schema, query that custom instance with `param_format` and interpret the document value explicitly; do not use `typed` as though it accepted a custom schema.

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