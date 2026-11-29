<!-- cargo-rdme start -->

IBIS Parser — command-line front end for the `ibis2ibstoml` conversion pipeline.

Arguments are parsed with `clap` and progress is reported through a
`colored`-based [`Logger`](https://docs.rs/ibis_parser/latest/ibis_parser/ibis_parser/logger/struct.Logger.html). One IBIS input file can be exported to a TOML
intermediate representation (`--toml`, written to `<INPUT_STEM>.ibs.toml`)
and/or an ngspice Code Model C source (`--cm`, written to `<INPUT_STEM>.cm`)
by [`cli::run_pipeline`].

# Examples

Parse a command line without executing the pipeline:

```rust
use clap::Parser;
use ibis_parser::CliCmds;

let cli_cmds = CliCmds::try_parse_from([
    "ibis_parser",
    "--quiet",
    "chip.ibs",
    "--toml",
])
.expect("arguments should be valid");
assert!(cli_cmds.global.quiet);
assert!(cli_cmds.toml);
```

<!-- cargo-rdme end -->
