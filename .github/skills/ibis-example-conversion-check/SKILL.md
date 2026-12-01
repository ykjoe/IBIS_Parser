---
name: ibis-example-conversion-check
description: Use when converting or validating the root-level IBIS examples against checked-in .ibs.toml baselines.
---

# Checking Root IBIS Example Conversions

The root integration test [`tests/check_example_outputs.rs`](../../../tests/check_example_outputs.rs) converts the IBIS examples in `tests/examples` and compares generated TOML with any checked-in baselines.

Run it from the repository root:

```sh
mkdir -p tests/.example-conversion-check
cargo test --test check_example_outputs -- --nocapture
```

The test writes generated output to `tests/.example-conversion-check/<input filename>.toml`, for example `74AC_pml.ibs.toml`. These are scratch outputs, not checked-in baselines. The destination directory must exist before running the test.

The test compares output exactly with `tests/examples/<input filename>.toml` when that baseline exists. A mismatch fails the test. If a baseline does not exist, the test only prints the number of conversion errors and warnings; it does not assert that conversion was error-free. Diagnostics are printed with `--nocapture`.

The input list is explicit in the test. When adding an example, update that list deliberately. Do not overwrite or regenerate checked-in baselines as part of this check. Keep the integration test in the repository root `tests/` directory; it exercises the root package's converter against the examples, not a crate-local example harness.
