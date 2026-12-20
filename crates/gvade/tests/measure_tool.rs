//! Runs `tools/test_measure.py`, so the project check covers the measuring tool (T16).

use std::path::PathBuf;
use std::process::Command;

#[test]
fn the_measure_tool_tests_pass() {
    let test = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/test_measure.py");
    let python = if cfg!(windows) { "python" } else { "python3" };
    let output = Command::new(python)
        .arg("-B")
        .arg(&test)
        .output()
        .unwrap_or_else(|e| panic!("{python}: {e}"));
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
