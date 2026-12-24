// Import process running - Purpose: Run the built program
use std::process::Command;

// Mark the next function as a test - Purpose: Byte exact behavior
#[test]
// Define the test - Purpose: Every case gives the recorded bytes and exit code
fn conformance_cases_match_byte_for_byte() {
    // Name the root - Purpose: Cases use paths relative to it
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance");
    // Count the cases - Purpose: An empty folder must not pass
    let mut count = 0;
    // Loop over case folders - Purpose: One run each
    for case in std::fs::read_dir(root.join("cases")).unwrap() {
        // Take the folder - Purpose: Its files
        let case = case.unwrap().path();
        // Define a reader for case files - Purpose: Missing files fail the test
        let read = |name: &str| std::fs::read_to_string(case.join(name)).unwrap();
        // Run the program - Purpose: From the conformance folder
        let output = Command::new(env!("CARGO_BIN_EXE_sensitive_column_coverage_gate")).args(read("arguments.txt").split_whitespace()).current_dir(&root).output().unwrap();
        // Compare the exit code - Purpose: Exact
        assert_eq!(output.status.code().unwrap().to_string(), read("expected_exit_code.txt").trim(), "{case:?}");
        // Compare the output - Purpose: Exact
        assert_eq!(String::from_utf8(output.stdout).unwrap(), read("expected_output.txt"), "{case:?}");
        // Compare the messages - Purpose: Exact
        assert_eq!(String::from_utf8(output.stderr).unwrap(), read("expected_error.txt"), "{case:?}");
        // Count it - Purpose: Check the total
        count += 1;
    }
    // Require the recorded number of cases - Purpose: None may vanish
    assert_eq!(count, 9);
}
