# ibis2ibstoml Architecture

This document describes the stable architecture of the `ibis2ibstoml` crate. The repository-level overview is in [`ARCHITECTURE.md`](../ARCHITECTURE.md). Public names and source code are authoritative when implementation details change.

## Responsibility

`ibis2ibstoml` converts IBIS text into a typed parsed representation and serialized TOML. It is an independent reusable crate used by the root `ibis_parser` package.

```mermaid
flowchart LR
    IBS[/IBIS text/] --> FRONTEND[Frontend]
    FRONTEND -->|AST| BACKEND[Backend]
    BACKEND -->|Typed IR| EMITTER[Emitter]
    EMITTER -->|TOML text| TOML[/ibs.toml document/]

    SCHEMA[ibstoml_schema crate] -. schema settings .-> FRONTEND
    SCHEMA -. schema settings .-> BACKEND

    subgraph ibis2ibstoml
        FRONTEND
        BACKEND
        EMITTER
    end

    style SCHEMA stroke-dasharray: 5 5
```

The pipeline has three ownership boundaries:

1. **Frontend** converts text into a structural AST.
2. **Backend** consumes the AST and produces a typed IR plus diagnostics.
3. **Emitter** consumes the typed IR and produces TOML text.

## Frontend

The frontend owns lexical reading, block grouping and AST construction.

```mermaid
flowchart LR
    TEXT[/IBIS text/] --> LEX[Lexical reading]
    LEX --> SYNTAX[Syntax grouping]
    SYNTAX --> AST[AST construction]
    AST --> TREE[/SectionNode tree/]
```

Responsibilities:

- Preserve source text and values for later stages.
- Recognize section headers and content lines.
- Build a nested `SectionNode` tree.
- Consult `ibstoml_schema` for keyword structure when required.
- Avoid type conversion and semantic validation.

The public entry point is `frontend::parse`.

## Backend

The backend owns semantic interpretation and validation.

```mermaid
flowchart LR
    AST[/SectionNode AST/] --> MARK[Pre-process]

    subgraph Backend
        MARK --> TYPE[Content parsing]
        TYPE --> VALIDATE[Validation]
    end

    VALIDATE -->|strict| ERROR[/Diagnostic error/]
    VALIDATE -->|lenient| REPORT[/Typed IR + ValidationReport/]

    SCHEMA[ibstoml_schema crate] -. settings .-> MARK
    SCHEMA -. settings .-> TYPE
    SCHEMA -. settings .-> VALIDATE

    style SCHEMA stroke-dasharray: 5 5
```

Responsibilities:

- Mark keywords and scopes using structural settings.
- Rebuild frontend AST nodes into the typed IR.
- Preserve original numeric spellings and units.
- Validate required structure and value shapes.
- Return the first error in strict mode or collect findings in lenient mode.

The backend consumes the frontend AST read-only. It does not serialize TOML.

## Emitter

The emitter owns TOML serialization.

Responsibilities:

- Consume only the typed IR.
- Serialize tables and arrays of tables.
- Preserve node and parameter ordering.
- Escape TOML keys and string values.
- Do not read IBIS text or inspect the structural schema.

The public entry point is `emitter::serialize_parsed_tree`.

## Public API

| Entry point | Input | Output | Mode |
|-------------|-------|--------|------|
| `parse_to_parsed` | IBIS text | Typed IR | Strict |
| `parse_to_parsed_lenient` | IBIS text | Typed IR plus report | Lenient |
| `parse_to_toml` | IBIS text | TOML text | Strict |
| `parse_to_toml_lenient` | IBIS text | TOML text plus report | Lenient |
| `ibs2ibstoml` | `.ibs` path | TOML text | Strict |

Pipeline-level entry points should compose frontend, backend and emitter. Callers requiring stage-specific behavior may use `frontend::parse`, `backend::semantic_parse`, `backend::semantic_parse_lenient`, or `emitter::serialize_parsed_tree`.

## Data and Error Contracts

- The AST is a structural representation; it is not semantically typed.
- The typed IR is the boundary between backend interpretation and TOML serialization.
- Text, quantity and unit spellings are preserved and are not normalized or scaled.
- Strict APIs stop at the first blocking diagnostic.
- Lenient APIs collect findings but keep conversion available where the report is non-blocking.
- Diagnostics belong to the backend and must not leak into frontend or emitter interfaces.

## Change Boundaries

- Keep text parsing in frontend modules.
- Keep schema-aware semantic interpretation in backend modules.
- Keep TOML layout and formatting in emitter modules.
- Obtain structural settings from `ibstoml_schema`, not from duplicate parser constants.
- Add focused tests beside the owning layer and cross-layer tests at the public entry points.

## Validation

For focused changes, run the narrowest relevant crate or module tests. For cross-crate changes, run:

```sh
cargo test --workspace
cargo fmt --all -- --check
```
