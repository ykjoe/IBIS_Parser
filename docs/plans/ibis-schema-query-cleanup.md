# Work Note: IBIS Schema Query and Old API Cleanup

## Goal

Make the embedded schema easier to query through strict, composable paths, then remove the conversion pipeline's internal dependency on `ibstoml_schema/old` without silently breaking existing callers.

## Main Changes

- Move each keyword's header declaration into `__schema__.header`, retaining the existing header values and body `format`.
- Define `value(path)` as an exact, complete schema-path lookup. Keep array-of-tables declarations addressable by their keyword path without requiring an array index; do not allow case folding, separator aliases, or partial keyword lookup.
- Define `keyword(path)` to validate a complete keyword path and return that path. Define `param(path)` to validate a logical parameter path such as `Component.Pin.R_pin` and return its TOML path, `Component.Pin.__param__.R_pin`.
- Keep keyword/parameter candidate searches separate from strict path lookup. Candidate searches return all matching full paths in declaration order; they never make `value`, `keyword`, or `param` fuzzy.
- Migrate converter internals from `SectionSpec` and other `old` implementation types to the maintained schema-query surface and converter-owned parse/value types. Preserve the current public compatibility API until its deprecation or breaking-change policy is decided.
- Update the schema guide, relevant skills, and focused tests to reflect the new TOML shape and path contract.

## Reasoning

- A single `value(path)` handles arbitrary schema values; `keyword(path)` and `param(path)` add validation and path construction without mixing different result types into one overloaded query.
- Parameter paths are logical to callers but nested under `__param__` in the TOML source, so `param` must return the actual TOML path for composition with `value`.
- Schema lookup must not change `.ibs.toml` document lookup behavior: `ibstoml_parser::at` shares path-reading code today, so strict schema matching must not inadvertently remove its existing compatibility matching.
- `old` currently supplies both lookup/schema structures and parsed-value types used by the converter. Its implementation can only be removed after those responsibilities have owners elsewhere. Removing its public exports is a separate compatibility decision.

## Validation

- Add focused schema tests for exact paths, rejected aliases/partial paths, keyword and parameter path validation, `__schema__.header` decoding, declaration-order candidate results, and parameterless keywords.
- Verify `.ibs.toml` document lookup retains its existing behavior and run the converter tests after migration.
- Run `cargo test -p ibstoml_schema`, relevant `ibis2ibstoml` tests, and `cargo fmt --all -- --check`; run `cargo test --workspace` for cross-crate changes. Use Clippy if shared APIs or lint risks warrant it.
