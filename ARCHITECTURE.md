# IBIS Parser Architecture

This is the repository-level architecture guide for contributors and coding agents. It describes the current workspace, crate boundaries, data flow and change ownership. Source code remains authoritative when implementation and documentation differ.

## Overall Structure

The repository contains one `ibis_parser` root package and two reusable library crates:

| Package | Role |
|---------|------|
| `ibis_parser` | The main executable package and public library entry point. It owns CLI parsing, logging, output selection and file orchestration. |
| `ibis2ibstoml` | A reusable conversion crate. It provides frontend, backend and emitter functionality for IBIS text and TOML output. |
| `ibstoml_schema` | A reusable schema crate. It owns the embedded structural schema and `.ibs.toml` document-reading APIs. |

Only `ibis2ibstoml` and `ibstoml_schema` are listed as workspace members. `ibis_parser` is the root package that composes the CLI and the reusable crates:

```mermaid
flowchart LR
    MAIN[main] --> RUN[ibis_parser::run]
    RUN --> PIPELINE[cli::run_pipeline]

    PIPELINE -->|IBIS text| C2T[ibis2ibstoml]
    C2T -->|schema settings| SCHEMA[ibstoml_schema]

    C2T -->|--toml| TOML_OUTPUT[/ibs.toml document/]
    C2T -->|--cm| CM_OUTPUT[/Code Model source/]

    subgraph ibis_parser root package
        MAIN
        RUN
        PIPELINE
    end

    subgraph workspace library crates
        C2T
        SCHEMA
    end

    style C2T stroke-dasharray: 5 5
    style SCHEMA stroke-dasharray: 5 5
```

The dependency direction is:

```mermaid
flowchart LR
    IBIS_PARSER[ibis_parser<br/>root package] --> IBIS2IBSTOML[ibis2ibstoml<br/>workspace crate]
    IBIS2IBSTOML --> IBSTOML_SCHEMA[ibstoml_schema<br/>workspace crate]

    style IBIS2IBSTOML stroke-dasharray: 5 5
    style IBSTOML_SCHEMA stroke-dasharray: 5 5
```

### CLI Orchestration

The root `ibis_parser` package provides command-line parsing and file orchestration:

| Argument | Responsibility | Output |
|----------|----------------|--------|
| `INPUT` | Select the source IBIS file. | Passed to the requested output handlers. |
| `--toml` | Run the `ibis2ibstoml` conversion pipeline. | `<INPUT_STEM>.ibs.toml` |
| `--cm` | Parse the frontend AST and render the Code Model placeholder. | `<INPUT_STEM>.cm` |
| `-v`, `-vv` | Increase logger verbosity. | Terminal status output. |
| `--quiet` | Suppress normal status output. | Errors only. |
| `--no-color` | Disable ANSI colors in logger output. | Terminal status output. |

At least one output flag must be selected. `--toml` and `--cm` may be used together; the input is read once and each selected output is rendered separately.

The TOML branch uses the complete `ibis2ibstoml` pipeline and emits `<INPUT_STEM>.ibs.toml`. The Code Model branch currently has a narrower implementation:

- It uses only the frontend AST.
- It does not run backend semantic parsing or emitter serialization.
- It emits metadata comments and an explicit placeholder TODO.
- A real Code Model implementation should become a separate renderer with its own input contract rather than changing the TOML emitter.

## `ibis2ibstoml` Reusable Crate

`ibis2ibstoml` is used by the root `ibis_parser` package but remains independently reusable.

### IBIS to TOML Pipeline

The core conversion pipeline is:

```text
IBIS text -> frontend -> backend -> IR -> emitter -> .ibs.toml
```

```mermaid
flowchart LR
    IBS[/IBIS text/] --> FRONTEND[Frontend]
    FRONTEND -->|AST| BACKEND[Backend]
    BACKEND -->|Typed IR| EMITTER[Emitter]
    EMITTER -->|TOML text| TOML[/ibs.toml document/]

    SCHEMA[ibstoml_schema crate] -. schema settings .-> BACKEND

    subgraph ibis2ibstoml crate
        FRONTEND
        BACKEND
        EMITTER
    end

    style SCHEMA stroke-dasharray: 5 5
```

The three pipeline modules are `Frontend`, `Backend` and `Emitter`. IBIS text and the TOML document are external input and output, while the AST and typed IR are data passed between modules.

### Frontend

The frontend is a three-stage pipeline. It performs text parsing and AST construction without backend semantic validation:

```mermaid
flowchart LR
    TEXT[/IBIS text/] --> LEX[lexical_analysis]
    LEX --> SYN[syntax_analysis]
    SYN --> AST[ast_builder]
    AST --> TREE[/SectionNode tree/]
```

- `lexical_analysis` reads raw lines and their basic text forms.
- `syntax_analysis` recognizes block boundaries and assigns keyword levels using schema metadata.
- `ast_builder` builds the nested `SectionNode` tree and does not type or validate field values.
- The result preserves source text and structure for the backend.

Public entry point: `frontend::parse`.

### Backend

The backend is the semantic transformation layer. It reads the frontend AST and builds a separate typed intermediate representation:

```mermaid
flowchart LR
    AST[/SectionNode AST/] --> MARK[pre_process]

    subgraph backend
        MARK --> TYPE[content_parse]
        TYPE --> VALIDATE[validation]
    end

    VALIDATE -->|strict| ERROR[/Diagnostic error/]
    VALIDATE -->|lenient| REPORT[/ParsedNode IR + ValidationReport/]

    SCHEMA[ibstoml_schema crate] -. settings .-> MARK
    SCHEMA -. settings .-> TYPE
    SCHEMA -. settings .-> VALIDATE

    style SCHEMA stroke-dasharray: 5 5
```

- `pre_process` marks keywords and resolves scopes using schema metadata.
- `content_parse` rebuilds AST nodes as typed `ParsedNode`, `ParsedField`, corner and table values.
- `validation` checks content and shape in strict or lenient mode.
- Strict parsing returns the first blocking diagnostic.
- Lenient parsing returns the IR plus a collected `ValidationReport`.

The backend consumes the AST read-only and never writes TOML.

### Emitter

The emitter converts the typed IR into TOML text:

- Owns TOML serialization and array-of-table layout.
- Uses IR tree order and schema parameter order from earlier stages.
- Does not read IBIS text, construct AST nodes or query the schema.
- Does not implement semantic validation.

Public entry point: `emitter::serialize_parsed_tree`.

## `ibstoml_schema` Reusable Crate

`ibstoml_schema` is a workspace member and is independent of `ibis_parser`. It is consumed by `ibis2ibstoml` for embedded schema metadata.

Its structural input is `crates/ibstoml_schema/src/ibis_schema.toml`, the source of truth for IBIS keyword, parameter and format metadata. Parser code must not duplicate those facts.

The schema crate exposes two reading surfaces:

| Reading surface | Responsibility | Main public functions |
|-----------------|----------------|-----------------------|
| `ibs_schema` | Read structural rules for keywords, parameters and formats from the embedded or a caller-provided schema. | `embedded_schema`, `from_text`, `from_file` |
| `ibstoml_parser` | Read a concrete `.ibs.toml` document and optionally interpret values using declared parameter types. | `from_text`, `from_file`, `at`, `typed` |

### `ibs_schema`: structural settings

This module answers questions about the IBIS schema itself:

- `value(path)` reads one exact TOML declaration value.
- `keyword(query_path)` and `param(query_path)` guess canonical paths, reporting no match or ambiguity.
- `keyword_children(parent_path)` enumerates root or direct child keyword paths in declaration order.

The converter adapts these declarations through a private, path-based module. It does not expose a recursive schema model or depend on the retired `old/` compatibility API. Its virtual `File_Header` node is built by filtering top-level declarations marked `file_header`.

### `ibstoml_parser`: document information

This module answers questions about a concrete `.ibs.toml` document:

- Parse TOML text or a file into a `toml::Table`.
- Access values by dot-separated paths.
- Return typed borrowed views where declarations are available.
- Keep document representation independent from the embedded structural schema.

The typed view may consult `ibs_schema::ty` for a declared type, but the document and structural-schema layers remain separate.

The structural rules stored in `ibis_schema.toml` cover:

- Keyword nesting and occurrence constraints.
- Required keywords and multiple-instance keywords.
- Keyword content formats such as header, text, table and curve tables.
- Header formats such as text, table header and corner.
- Parameter declarations and parameter formats such as text, quantity and corner.

The `ibstoml_parser::typed` function consults these declarations when a caller needs a schema-aware borrowed value. It does not convert or normalize the document text.

## Change Boundaries

### Root `ibis_parser`

- Own CLI argument parsing, logging, output selection and file orchestration.
- Keep output-target dispatch separate from parser implementation details.
- Preserve existing public library exports and CLI behavior.
- Add focused tests beside CLI modules or in root integration tests.

### `ibis2ibstoml` Crate

- Keep frontend, backend and emitter responsibilities separate.
- The frontend builds AST data and does not perform backend semantic validation.
- The backend consumes the frontend tree read-only and constructs the typed IR.
- The emitter consumes only the typed IR and does not parse source text or read the schema directly.
- Query structural metadata through `ibstoml_schema`; do not add schema facts to parser code.
- Preserve original numeric and unit spellings throughout parsing and TOML emission.
- Prefer focused tests beside the owning Rust module.

### `ibstoml_schema` Crate

- Keep structural metadata in `crates/ibstoml_schema/src/ibis_schema.toml`.
- Keep `ibs_schema` responsible for declaring and querying settings.
- Keep `ibstoml_parser` responsible for reading concrete `.ibs.toml` documents.
- Preserve TOML key spelling and declaration order.
- Do not normalize text or quantity values in document-reading functions.
- Pest is not part of the current parser; do not restore or wire in the archived grammar.

## Validation

From the repository root, run the focused crate or module tests when available, then:

```sh
cargo test --workspace
cargo fmt --all -- --check
```

Use `cargo clippy --workspace --all-targets -- -D warnings` when a change affects shared APIs or when lint validation is required.

## Further Reading

- `docs/ibis2ibstoml_architecture.md` — detailed frontend/backend/emitter design and data contracts.
- `docs/ibstoml_schema_guide.md` — schema rules and document-reading functions.
- `docs/coding_standards.md` — normative Rust naming, layout, documentation, error, and test conventions.
