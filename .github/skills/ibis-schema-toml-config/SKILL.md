---
name: ibis-schema-toml-config
description: Use when interpreting the structure, metadata fields, and parser implications in crates/ibstoml_schema/src/ibis_schema.toml.
---

# Understanding `ibis_schema.toml`

Use this skill to understand the structural declarations in `crates/ibstoml_schema/src/ibis_schema.toml`. The TOML is embedded at compile time and is the structural source of truth; do not treat it as a concrete `.ibs.toml` document or duplicate its keyword and parameter declarations in parser constants or ad hoc matching.

For the crate's responsibilities and user-facing schema reference, consult [`docs/ibstoml_schema_guide.md`](../../../docs/ibstoml_schema_guide.md). For APIs that query the embedded settings or read concrete `.ibs.toml` values, use the [`ibstoml-schema-call` Skill](../ibstoml-schema-call/SKILL.md).

## What each declaration means

Every section describes one IBIS keyword in a particular parent scope. Use the full path to distinguish keywords with the same name under different parents.

| TOML declaration | Meaning | What changes downstream |
|------------------|---------|-------------------------|
| `[Keyword]` | Declares the keyword as single-occurrence within its parent. | The parsed node is marked single; the emitter normally writes a table, but still writes an array-of-tables if duplicate siblings occur in the input. |
| `[[Keyword]]` | Declares the keyword as repeatable within its parent. | The parsed node is marked multiple and emitted as an array-of-tables, even when the input contains only one occurrence. |
| `[Parent.Child]` / `[[Parent.Child]]` | A keyword nested under `Parent`; the table form also controls whether this child is single or repeated. | Scope-aware keyword resolution and required-child checks use this parent-child relationship. |
| `__schema__.required = true` | This child is required when the parent containing its declaration is present. | Missing required children produce a validation error. It does not force an absent top-level parent to appear. |
| `__schema__.required = false` | The keyword may be omitted. | Its absence does not produce a missing-required-child error. |
| `__schema__.format` | How the keyword body is organized. | Selects the body parser and is exposed by structural query APIs. |
| `__header__.format` | The expected shape of text immediately after the keyword on its header line. | Describes header interpretation separately from the body parser; it can also inform shape validation. |
| `__param__ = "none"` | No named parameters are declared. | Text not consumed as a keyword value remains available as unmatched content where applicable. |
| `__param__ = { name = "type", ... }` | An ordered, compact declaration of named parameters. | Declared names and order guide token consumption, field typing, and query results. |
| `[Keyword.__param__]` with `name = "type"` entries | The expanded form of the same named-parameter declaration. | Same meaning as an inline table; preserve entry order. |
| `text` parameter type | A name, enumeration, or other textual value. | Kept as source text; no numeric interpretation. |
| `quantity` parameter type | A physical quantity, commonly a number with a unit. | Typed as a quantity declaration but retained in its original text form; no scaling or normalization. |
| `corner` parameter type | A typical/minimum/maximum triple. | Parsed as three ordered values and exposed as a corner value. |
| `col0` | A synthetic name for an unnamed first data column. | Keeps the declared parameter list aligned with row data when the IBIS header omits that first column. It must precede the named columns. |

### Supported format values

`__schema__.format` accepts these exact, case-sensitive values:

| Value | Body meaning |
|-------|--------------|
| `file_header` | Declares a file-header entry. Keep it as a top-level schema entry; the conversion/legacy compatibility layer groups these entries under a virtual `File_Header` node, which is not a literal section in the source schema TOML. |
| `text` | A single record; a leading identifier may become the keyword's own value, with remaining tokens interpreted using `__param__`. |
| `textlines` | Free text spanning multiple lines; text is retained in order. |
| `table` | Row-oriented or list-shaped data. |
| `IV-table` | I-V curve table with fixed `Voltage`, `I(typ)`, `I(min)`, and `I(max)` columns. |
| `VT-table` | V-t waveform: fixture parameters followed by rows with fixed `Time`, `V(typ)`, `V(min)`, and `V(max)` columns. |

`__header__.format` accepts exactly:

| Value | Header meaning |
|-------|----------------|
| `none` | No text is expected after the keyword. |
| `text` | One text or identifier token. |
| `textlines` | Free text spanning multiple lines. |
| `table_header` | A row naming the table columns. |
| `corner` | A typical/minimum/maximum triple. |

Parameter types accept exactly `text`, `quantity`, and `corner`. An unknown spelling is a schema error; do not silently substitute a nearby value.

## How to read a declaration

1. Locate the full dotted path. The section name and its parent identify the keyword; repeated names in different scopes are separate declarations.
2. Read occurrence shape (`[X]` or `[[X]]`), `__schema__`, `__header__`, and `__param__` independently. They describe different axes: occurrence, body/requirement, header, and named parameter layout.
3. Check the exact accepted format and type spellings in this reference. These are closed vocabularies, not arbitrary labels.
4. For a table, compare the header format, ordered parameter names, and any `col0` entry with the IBIS row shape. For fixed IV/VT curves, the parser owns the fixed column names.
5. Treat the downstream effects in the tables as a guide to meaning, not a promise that every invalid input is rejected. Consult the corresponding implementation and tests for runtime edge cases.

## Important behavior boundaries

- `required` is a parent-relative validation rule, not a general assertion that every top-level declaration exists.
- TOML section shape declares single versus repeated occurrences; do not assume `[X]` by itself rejects duplicate input keywords.
- `__schema__.format` selects body parsing. `__header__.format` describes the header independently; it is not a substitute for the body format.
- `text` and `quantity` remain textual values; the schema types do not imply numeric conversion.
- The parameter list order is meaningful because it guides token and column mapping.
- File-header entries marked `file_header` stay top-level in the source schema TOML. The conversion/legacy compatibility layer groups them under a virtual `File_Header` node; do not add a literal wrapper section to the TOML.

## Where runtime behavior is implemented

- `crates/ibstoml_schema/src/ibs_schema/mod.rs` provides structural queries over the raw embedded TOML.
- `crates/ibstoml_schema/src/old/spec.rs` and `old/loader.rs` define and load the compatibility API's parsed schema model.
- `crates/ibis2ibstoml/src/backend/content_parse.rs` applies body formats and parameter declarations.
- `crates/ibis2ibstoml/src/backend/validation.rs` applies required-child and value-shape checks.

The same declaration can be exposed differently by the newer raw-schema query API and the compatibility/parser model. Use the relevant implementation when a question depends on a specific API.
