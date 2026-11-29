# Rust Coding Standards

This document provides general Rust guidance for code and tests in this repository. Prefer established Rust conventions and the standard library's idioms; these guidelines do not prescribe application architecture or domain-specific design. Public API documentation and source behavior remain authoritative when implementation details change.

## Scope

These guidelines apply to Rust source and tests. They do not dictate crate boundaries, module layout, or domain-specific data rules.

## Core Rules

- Prefer clear, idiomatic Rust over clever or surprising constructs.
- Make ownership, mutation, and error behavior apparent from the code.
- Use types to represent meaningful distinctions when doing so improves correctness or clarity.
- Keep functions and modules focused, without imposing a fixed architecture.
- Avoid unnecessary abstraction, duplication, and unrelated changes.

## Naming

Follow Rust's standard naming conventions:

- Types, enums and traits: `PascalCase`.
- Functions, variables and modules: `snake_case`.
- Constants: `SCREAMING_SNAKE_CASE`.
- Lifetimes: use short names when conventional (such as `'a`); use descriptive names when several lifetimes need distinguishing.

Names should describe the value's role. Avoid obscure abbreviations and single-letter names except where the scope is tiny and the meaning is conventional, such as a coordinate or iterator index.

Prefer:

```rust
let trimmed_line = line.trim();
let keyword_name = classify_keyword(trimmed_line);
```

Avoid:

```rust
let s = line.trim();
let kw = classify_keyword(s);
```

## Control Flow and Iteration

- Use early returns when they reduce nesting and clarify exceptional paths.
- Use `match` when handling multiple variants or when every case should be explicit.
- Prefer iterator methods for simple transformations; use loops when they make control flow clearer.
- Split expressions into named intermediate values when that improves readability or diagnostics.
- Avoid `unwrap` and `expect` in reusable library code when failure is possible for ordinary input. They are appropriate in tests and for documented invariants.

Example:

```rust
let Some(keyword_name) = keyword_name(trimmed_line) else {
    continue;
};

process_keyword(keyword_name);
```

## Types and API Design

- Use enums for a fixed set of alternatives and structs for values with named fields.
- Derive traits such as `Debug`, `Clone`, `PartialEq`, `Eq`, `Hash`, or `Default` when they fit the type's semantics and use cases.
- Treat public types, fields, variants, and function signatures as API surface.
- Prefer `Option` and `Result` for fallible operations.
- Prefer borrowing when ownership is not needed; take owned values when the function must retain or transform them.
- Avoid encoding state in loosely validated strings when an enum or newtype gives a useful invariant.

Example:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputFormat {
    Json,
    Yaml,
}

fn extension(format: OutputFormat) -> &'static str {
    match format {
        OutputFormat::Json => "json",
        OutputFormat::Yaml => "yaml",
    }
}
```

## Functions

- Give functions names that describe their behavior.
- Keep parameters limited to information the operation needs.
- Return a useful value or a meaningful error; avoid output parameters and hidden side effects when a direct return is clearer.
- Use `Result<T, E>` for recoverable failures and `Option<T>` for expected absence.
- Document public functions with rustdoc when their purpose or contracts are not self-evident.

Example:

```rust
use std::num::ParseIntError;

fn parse_port(text: &str) -> Result<u16, ParseIntError> {
    text.parse()
}
```

## Error Handling

- Use `?` to propagate errors when the current function can return a compatible error.
- Add context when it helps callers identify which operation failed.
- Do not discard errors or replace them with success values without an explicit recovery policy.
- Use `expect` only when the condition is an invariant, and explain why it must hold.

Example:

```rust
use std::fs;
use std::io;
use std::path::Path;

fn read_config(path: &Path) -> io::Result<String> {
    fs::read_to_string(path)
}
```

## Rust Documentation

### Modules and Crates

Use `//!` documentation at crate and module entry points when a module has meaningful public or internal behavior to explain. Describe:

- Responsibility.
- Input and output.
- Important relationships and invariants, when applicable.

Do not copy source code line-by-line into prose. Keep maintained documentation focused on stable behavior and contracts rather than change history.

### Public Items

Public types and functions should have concise rustdoc. For APIs with non-obvious behavior, include:

- A purpose summary.
- Parameters and return values when their meaning is not clear from the signature.
- Errors, panics, or side effects that callers should know about.
- A short example when it materially helps a caller use the API.

Enum variants and public fields that convey domain state should have rustdoc when their meaning is not obvious.

### Comments

Use comments to explain invariants or constraints that are not visible in the code. Avoid comments that only restate a function or variable name.

TODO and FIXME comments should include a tracking issue or owner when available, and briefly state what remains to be done.

## Modules

- Keep implementation details private unless callers need them.
- Avoid circular module dependencies.
- Group related functionality where it makes navigation easier; do not split code into modules solely to satisfy a fixed file layout.
- Use re-exports when they create a clear public API, not as an automatic pass-through layer.

## Testing

- Test observable behavior, including important success and failure cases.
- Use unit tests for small behavior and integration tests for public interactions between components.
- Include boundary cases when inputs can be empty, malformed, or unusually large.
- Avoid tests that only restate implementation details or duplicate existing coverage.
- Keep tests deterministic and independent of external services unless the test is explicitly an integration test.
- Update tests when behavior or a public contract changes.

A focused test should assert observable behavior. Test private helpers directly only when they represent a meaningful unit of responsibility that is difficult to cover through public behavior.

## Verification

Separate work-in-progress validation from commit preparation. A temporary edit does not need a full workspace formatting pass or standards audit after every small change. Run a focused test or other narrow check during implementation when it helps verify changed behavior.

Before preparing a commit, review the complete change against this document and run the mechanical checks that apply:

```sh
cargo fmt --all -- --check
cargo test -p <affected-package>
```

For cross-crate changes, run `cargo test --workspace`. Run `cargo clippy --workspace --all-targets -- -D warnings` when changing shared APIs or when lint risks warrant it. To verify documentation examples, run `cargo test --workspace --doc`.

If formatting fails, inspect the affected files and format only files changed for the task; do not reformat unrelated files to make the workspace pass. Automated checks do not determine whether an abstraction is appropriate or whether documentation explains the right contract. As part of commit preparation, also review:

- Does the change match the intended behavior and preserve relevant public contracts?
- Are errors propagated or handled deliberately?
- Are tests checking behavior rather than incidental implementation?
- Are public APIs and non-obvious invariants documented?
- Are unavailable checks and unrelated failures reported?
