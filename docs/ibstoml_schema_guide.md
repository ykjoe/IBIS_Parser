# ibstoml_schema Guide

This guide explains the responsibilities, common reading functions, and schema-editing rules for `ibstoml_schema`. It is an orientation to the crate, not an exhaustive reference for every public item. Source code is authoritative when implementation details change.

## Responsibilities

`ibstoml_schema` has two reading surfaces:

| Surface | Purpose | Data source |
|---------|---------|-------------|
| `ibs_schema` | Read structural settings that describe IBIS keywords and parameters. | Embedded or caller-provided schema TOML. |
| `ibstoml_parser` | Read values from a concrete `.ibs.toml` document. | TOML text or file. |

Both surfaces use `toml::Table` directly. They preserve key spelling and declaration order; they do not maintain a duplicate object model.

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
- `ibis_schema::content()` returns the raw `toml::Table` view.

Common query functions:

- `value(path)` performs exact, complete schema-path lookup.
- `keyword(path)` validates a complete keyword path and returns the path; `keyword_table(path)` returns that keyword's raw table.
- `param(path)` validates a logical parameter path and returns its `__param__` TOML path.
- `keyword_candidates(candidate)`, `param_candidates(candidate)` and `keyword_param_candidates(keyword, param)` are explicit, ordered candidate searches; they do not affect strict lookup.
- `keyword_format(path)` returns the declared keyword content format.
- `header_format(path)` returns the declared header format.
- `param_format(path, param)` returns a parameter value format.
- `is_required(path)` reports whether a keyword is required.
- `is_multiple_keyword(path)` reports whether a keyword may occur more than once.
- `param_table(path)`, `param_names(path)` and `child_keywords(path)` expose declarations and order.
- `keyword_level(path)` returns the nesting level.

Paths use the full dotted TOML hierarchy. Identify a keyword by its complete parent path; a bare keyword name can be ambiguous when names occur under different parents.

The format vocabularies are `IbisKeywordFormat`, `IbisKwHeadFormat` and `IbisKwParamFormat`. Unknown paths or format spellings return `None`.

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