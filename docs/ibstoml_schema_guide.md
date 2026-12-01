# ibstoml_schema Guide

This guide explains the responsibilities, common reading functions, and schema-editing rules for `ibstoml_schema`. It is an orientation to the crate, not an exhaustive reference for every public item. Source code is authoritative when implementation details change.

## Responsibilities

`ibstoml_schema` has two reading surfaces:

| Surface | Purpose | Data source |
|---------|---------|-------------|
| `ibs_schema` | Read structural settings that describe IBIS keywords and parameters. | Embedded or caller-provided schema TOML. |
| `ibstoml_parser` | Read values from a concrete `.ibs.toml` document. | TOML text or file. |

Both surfaces use `toml::Table` directly and preserve key spelling and declaration order. The schema crate no longer exposes the former `old/` compatibility model; parser-specific decisions are made by a private, path-based adapter in `ibis2ibstoml`.

## Structural Rules

`crates/ibstoml_schema/src/ibis_schema.toml` is the source of truth for structural rules:

- Keyword nesting and hierarchy.
- Required and repeated keyword constraints.
- Keyword content formats.
- Header formats.
- Parameter names and formats.
- Declared value types.

Parser code should obtain these facts through `ibstoml_schema` instead of duplicating them in constants or branching code.

## Understanding `ibis_schema.toml`

`crates/ibstoml_schema/src/ibis_schema.toml` is embedded at compile time and is the shared source of structural declarations. Each section describes one keyword in its parent scope; its metadata describes occurrence, required status, body format, header format, and named parameters. Parameter order is consumed by the parser and preserved by TOML.

For a detailed explanation of each declaration and its parser implications, see the [ibis-schema-toml-config Skill](../.github/skills/ibis-schema-toml-config/SKILL.md). The declaration forms and their effects are:

| Declaration | Meaning and effect |
|-------------|--------------------|
| `[Keyword]` / `[[Keyword]]` | Defines a keyword and declares its occurrence cardinality. A regular table (`[X]`) marks it single; an array-of-tables (`[[X]]`) marks it repeatable. This occurrence is carried into parsed output and affects serialization. The declaration does not itself reject duplicate source keywords. |
| `[Parent.Child]` / `[[Parent.Child]]` | Defines a child in its parent's scope. The full dotted path identifies it; the same keyword name under another parent is a different declaration. This hierarchy drives keyword resolution and child validation. |
| `__schema__.required` | A boolean requirement on a child keyword: when its parent is present, a required child must also be present. It does not by itself require an absent top-level parent to appear. |
| `__schema__.format` | Selects the keyword body's interpretation. `file_header` marks a top-level file-header entry (the conversion/legacy layer groups these under a virtual `File_Header` node; do not add a wrapper section to this source TOML); `text` reads a single record; `textlines` retains free-text lines; `table` reads row-oriented data; `IV-table` reads I-V curve data with fixed columns; `VT-table` reads fixture parameters followed by V-t waveform rows with fixed columns. |
| `__schema__.header` | Describes the text immediately after the keyword: `none`, one `text` token, `textlines`, a `table_header` row, or a `corner` triple (`typ`, `min`, `max`). It is stored in `__schema__` beside the body `format`. |
| `__param__` | Declares named parameters and their types. Use `"none"` when there are no named parameters, an inline table for a short list, or `[Keyword.__param__]` for a longer list. The order of entries is significant: the parser uses it to consume and name columns/tokens. |
| Parameter type `text` | Treats a declared value as a name, enumeration, or other text. |
| Parameter type `quantity` | Identifies a physical quantity. Its original spelling and unit are retained; this does not convert or normalize a number. |
| Parameter type `corner` | Identifies a typical/minimum/maximum triple. Consumers can expose its three values as a corner; the source text is not numerically normalized. |
| `col0` parameter | Names a first data column that has no corresponding label in the IBIS header row. Keep it first so declared parameters align with row cells. Use the actual specification name when the first column is named. |

Supported `__schema__.format` spellings are exactly `file_header`, `text`, `textlines`, `table`, `IV-table`, and `VT-table`. Supported `__schema__.header` spellings are exactly `none`, `text`, `textlines`, `table_header`, and `corner`; parameter types are exactly `text`, `quantity`, and `corner`. Do not introduce a new spelling by editing TOML alone. A new format or parameter type also requires implementation support in the schema readers and parser, plus focused tests. Changing an existing declaration can alter parsing, required-child diagnostics, column naming, or output occurrence shape.

## Reading Structural Settings

The `ibs_schema` module reads structural declarations.

Loading functions:

- `embedded_schema()` returns the schema compiled into the crate.
- `ibis_schema::from_text(text)` loads schema text.
- `ibis_schema::from_file(path)` loads schema text from disk.

### Structural Query API

The target query surface is intentionally small and composable. The schema TOML remains the source of truth; callers do not need a parallel `SectionSpec` model. `value` is an exact reader, while `keyword` and `param` guess canonical paths from the input rather than validating that the input is already a complete path.

| Function | Input | Result and contract |
|----------|-------|---------------------|
| `embedded_schema()` | — | Returns the process-cached embedded schema. |
| `ibis_schema::from_text(text)` | Schema TOML text | Returns a caller-owned schema or a TOML deserialization error. |
| `ibis_schema::from_file(path)` | File path | Returns a caller-owned schema or an I/O error. |
| `value(path)` | Exact, complete TOML path | Returns `Option<&toml::Value>`. No case folding, separator aliases, partial paths, or implicit keyword search. |
| `keyword(query_path)` | A complete path, partial path, or keyword name, such as `Package` | Returns `Result<String, PathGuessError>`. A unique guess such as `Component.Package` is `Ok`; no match or multiple guesses is `Err`. |
| `param(query_path)` | A complete or partial parameter path, or a parameter name, such as `r_pkg` | Returns `Result<String, PathGuessError>`. A unique full parameter TOML path such as `Component.Package.__param__.r_pkg` is `Ok`; no match or multiple guesses is `Err`. |
| `keyword_children(parent_path)` | `None` for the root, or a keyword path to enumerate | Returns direct child keyword paths in TOML declaration order. An ambiguous parent path returns `MultipleMatches`. |

`keyword` and `param` absorb candidate discovery: separate `keyword_candidates`, `keyword_param_candidates`, and `param_candidates` functions are not part of the target API. Matching normalizes case and treats underscores and whitespace as equivalent. It ranks a complete path above a matching path suffix, and a path suffix above a bare final name; ties preserve schema declaration order. It does not perform typo correction.

The three outcomes are not found, found uniquely, and found multiple. `keyword` and `param` use `Result<String, PathGuessError>`: a unique match is `Ok(path)`; no match is `Err(NotFound)`; multiple matches are `Err(MultipleMatches { candidates })`. `NotFound` has no candidates. `MultipleMatches` carries every matching canonical path in priority order, with the first candidate as the suggested default. Callers may propagate the error when uniqueness is required, or explicitly choose a candidate when they permit multiple matches. The API does not silently turn multiple matches into success.

`value(path)` remains strict and exact. A guessed path can be passed to `value` to read its declaration, but guessing never makes `value` accept partial paths or aliases. Array-of-tables declarations are addressed by their keyword path without an index: `value("Component")` returns the raw array, while traversing through `Component.Pin` selects element zero to reach the nested declaration.

Example composition:

```rust
use ibstoml_schema::ibs_schema::embedded_schema;

let schema = embedded_schema();
let keyword = schema
    .keyword("Package")
    .expect("a unique keyword path guess");
let format = schema
    .value(&format!("{keyword}.__schema__.format"))
    .and_then(toml::Value::as_str);
assert_eq!(format, Some("text"));

let parameter = schema
    .param("Component.Package.r_pkg")
    .expect("a unique parameter path guess");
let parameter_type = schema.value(&parameter).and_then(toml::Value::as_str);
assert_eq!(parameter_type, Some("corner"));
```

## Parser Dependency Boundary

The converter needs schema facts, but it does not need the compatibility tree model:

| Information | Needed by conversion? | Intended owner / access |
|-------------|-----------------------|-------------------------|
| Keyword nesting and full paths | Yes: resolve a keyword in its parent scope and validate required children. | `ibis_schema.toml`, queried by a converter-internal schema adapter. |
| Single versus repeated occurrence | Yes: preserve output shape. | Query the declaration shape; represent the result with a converter-owned type. |
| Body format, header shape, parameter names/types/order | Yes: parse source content and columns correctly. | Query the schema path; convert values to parser-internal decisions. |
| Required child declarations | Yes: validate a present parent. | Enumerate with `keyword_children(Some(parent_path))` and read each child's `__schema__.required` value. |
| `SectionSpec` tree, `find_*` tree lookups, and cloned `FieldSpec` lists | No: these duplicated the TOML declaration model. | Removed with the `old/` compatibility API. |
| Parsed values, virtual `File_Header` node, output key conversion | Needed by conversion, but not schema declarations. | Own in `ibis2ibstoml`; `File_Header` is not a literal schema keyword. |

The frontend also consumes schema information: it recognizes file-header entries and derives keyword depth. The frontend and backend now use the same private path-based adapter; backend stages do not carry a recursive `SectionSpec` tree or call compatibility lookups. The virtual `File_Header` node is converter-owned and is derived by filtering root declarations whose `__schema__.format` is `file_header`.

The current fallback for flattened AST nodes can choose the first same-named keyword from the schema. Preserve full parent paths during migration, or handle `PathGuessError::MultipleMatches` explicitly; the converter must not silently treat one candidate as authoritative. Path guessing must not weaken exact `value` lookup.

The removed `old/` module and its crate-root compatibility exports are no longer part of the supported API. `ibis2ibstoml::schema` is private; only converter-owned output types and pipeline APIs are exposed.

The format vocabularies (`IbisKeywordFormat`, `IbisKwHeadFormat`, and `IbisKwParamFormat`) support the current typed convenience helpers; they are not required for the path-based public contract. Unknown paths or format spellings return `None`.

## Reading a Document

The `ibstoml_parser` module reads concrete `.ibs.toml` documents.

- `from_text(text)` parses TOML text into a `toml::Table`.
- `from_file(path)` reads and parses a TOML file.
- `at(table, path)` reads a borrowed document value by dotted path.
- `typed(table, path, param)` returns a schema-aware borrowed view of one parameter.

Example:

```rust
use ibstoml_schema::ibstoml_parser;

let document = ibstoml_parser::from_text(
    "[Component.Pin]\npin = { header = [\"name\"], data = [[\"PA0\"]] }\n",
)
.expect("valid TOML");

assert!(ibstoml_parser::at(&document, "Component.Pin.pin").is_some());
```

`typed` can return `ParamValue::Text` or `ParamValue::Corner`. Text and quantity values remain in their source representation. Corner values expose typ, min and max without numeric conversion.

`typed` uses the embedded schema. For a document associated with a caller-provided schema, query that schema instance directly; `typed` does not accept a custom schema argument.

## Path Behavior

- Paths are dotted paths over TOML keys.
- Array segments use element `0` unless an explicit index is present, such as `Component[1]`.
- Lookup tries an exact key first, then uses case-insensitive matching and folds underscores and whitespace for separator matching.
- A missing declaration or shape mismatch makes `typed` return `None`.

## Change Boundaries

- Structural declarations belong in `ibis_schema.toml`.
- Implementations for supported metadata formats and parameter types belong in the schema readers and parser; adding a TOML spelling alone does not add support.
- Structural-setting queries belong in `ibs_schema`.
- Concrete document reading belongs in `ibstoml_parser`.
- Document readers must preserve text and ordering.
- Typed views must not normalize or scale source values.
- Changes to public functions should have focused tests beside the owning module.

## Verification

Run the focused schema tests first. For crate-wide changes, use:

```sh
cargo test -p ibstoml_schema
cargo fmt --all -- --check
```

For AI-assisted schema queries, see the [ibstoml-schema-call Skill](../.github/skills/ibstoml-schema-call/SKILL.md); for interpreting `ibis_schema.toml`, see the [ibis-schema-toml-config Skill](../.github/skills/ibis-schema-toml-config/SKILL.md).