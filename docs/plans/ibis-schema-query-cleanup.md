# Work Note: IBIS Schema Query and Old API Cleanup

## Goal

Make the embedded schema queryable through composable exact reads, ranked path guesses, and explicit child enumeration; remove the converter's dependency on `ibstoml_schema/old` and retire that duplicate compatibility API.

## Main Changes

- Move each keyword's header declaration into `__schema__.header`, retaining the existing header values and body `format`.
- Define `value(path)` as an exact, complete schema-path lookup. Keep array-of-tables declarations addressable by their keyword path without requiring an array index.
- Define `keyword(query_path)` and `param(query_path)` as path guessers, not complete-path validators. Accept complete paths, partial paths, or final names; return `Result<String, PathGuessError>`, succeeding only for a unique canonical path.
- Fold the existing keyword and parameter candidate-search behavior into `keyword` and `param`. Rank complete paths above matching path suffixes and suffixes above bare final names; preserve declaration order for ties. Normalize case and separators, but do not attempt typo correction.
- Keep ambiguity visible: `PathGuessError::MultipleMatches` carries every matching path in priority order; the first is the suggested default for callers that permit ambiguity. `PathGuessError::NotFound` carries no paths. Guessed paths can be used with `value`, which remains exact and does not search.
- Provide `keyword_children(parent_path)` for root and direct-child declaration enumeration, preserving declaration order and returning ambiguity for a guessed parent path.
- Migrate frontend and backend consumers from `SectionSpec` and other `old` implementation types to the maintained schema-query surface and converter-owned parse/value types. Keep the converter adapter private and path-based; do not rebuild a recursive schema tree.
- Remove `old/` and its crate-root compatibility exports after confirming no callers remain. This is an intentional breaking API removal.
- Update the schema guide, relevant skills, and focused tests to reflect the new TOML shape and path contract.

## Reasoning

- A single `value(path)` handles arbitrary schema values; `keyword` and `param` turn incomplete or non-canonical input into canonical paths while exposing uncertainty rather than silently selecting a match.
- Parameter paths are logical to callers but nested under `__param__` in the TOML source, so `param` guesses and returns the actual TOML path for composition with `value`.
- `Result<String, PathGuessError>` expresses the intended contract directly: `Ok` contains one unambiguous path, while `Err` carries a no-match or ambiguity code and any candidates. Callers that permit ambiguity can explicitly choose from the error's ordered paths; no implicit first-match behavior is needed.
- Schema lookup must not change `.ibs.toml` document lookup behavior: `ibstoml_parser::at` shares path-reading code, so strict schema matching must not inadvertently remove its existing document-path matching.
- The converter now owns its parsed values and virtual file-header node; `ibs_schema` owns declaration lookups. The retired `old` model no longer owns any active parser responsibility.

## Validation

- Add focused schema tests for exact `value` paths, ranked keyword and parameter guesses, ambiguity details, normalized aliases, declaration-order ties, `__schema__.header` decoding, and parameterless keywords.
- Verify `.ibs.toml` document lookup retains its existing behavior and run the converter tests after migration.
- Run `cargo test -p ibstoml_schema`, relevant `ibis2ibstoml` tests, and `cargo fmt --all -- --check`; run `cargo test --workspace` for cross-crate changes. Use Clippy if shared APIs or lint risks warrant it.
