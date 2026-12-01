use std::{fs, path::Path};

use ibis2ibstoml::parse_to_toml_lenient;

#[test]
fn check_example_outputs_against_existing_baselines() {
    let examples = [
        "74AC_pml.ibs",
        "cyclone2.ibs",
        "f103c8.ibs",
        "invchain_test_0614.ibs",
        "u26a_800.ibs",
        "virtex5.ibs",
    ];
    let output_directory = Path::new("tests/.example-conversion-check");

    for filename in examples {
        let input_path = Path::new("tests/examples").join(filename);
        let input = fs::read_to_string(&input_path).expect("read example input");
        let (output, report) = parse_to_toml_lenient(&input).expect("lenient conversion");
        let output_path = output_directory.join(format!("{filename}.toml"));
        fs::write(&output_path, &output).expect("write generated TOML");

        let baseline_path = Path::new("tests/examples").join(format!("{filename}.toml"));
        if baseline_path.exists() {
            let baseline = fs::read_to_string(&baseline_path).expect("read baseline output");
            assert_eq!(output, baseline, "output differs for {filename}");
            println!("{filename}: exact baseline match");
        } else {
            println!(
                "{filename}: no checked-in baseline; {} errors, {} warnings",
                report.errors.len(),
                report.warnings.len()
            );
        }

        for finding in report.errors.iter().chain(&report.warnings) {
            println!("  {finding}");
        }
    }
}
