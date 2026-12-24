// Import process running - Purpose: Run the built program
use std::process::Command;
// Import the value type - Purpose: Read schemas and reports
use serde_json::Value;

// Define a function called manifest_path with a name - Purpose: Paths inside the repository
fn manifest_path(name: &str) -> std::path::PathBuf {
    // Join with the repository folder - Purpose: Tests run from anywhere
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(name)
}

// Define a function called run with arguments - Purpose: Run the program in the conformance folder
fn run(arguments: &[&str]) -> (i32, String, String) {
    // Run it - Purpose: Capture both streams
    let output = Command::new(env!("CARGO_BIN_EXE_sensitive_column_coverage_gate")).args(arguments).current_dir(manifest_path("conformance")).output().unwrap();
    // Return the parts - Purpose: Code and texts
    (output.status.code().unwrap(), String::from_utf8(output.stdout).unwrap(), String::from_utf8(output.stderr).unwrap())
}

// Define a function called validate with a schema name and a document - Purpose: Check a document against a published schema
fn validate(schema: &str, document: &Value) {
    // Read the schema - Purpose: The published file
    let schema: Value = serde_json::from_slice(&std::fs::read(manifest_path("schemas").join(schema)).unwrap()).unwrap();
    // Validate - Purpose: Fail with the reason
    jsonschema::validate(&schema, document).unwrap_or_else(|error| panic!("{error}"));
}

// Define a function called parsed with a path - Purpose: Read a JSON file of the conformance folder
fn parsed(path: &str) -> Value {
    // Read and parse - Purpose: Done
    serde_json::from_slice(&std::fs::read(manifest_path("conformance").join(path)).unwrap()).unwrap()
}

// Mark the next function as a test - Purpose: Published schemas match reality
#[test]
// Define the test - Purpose: Inputs and reports validate
fn inputs_and_reports_match_the_published_schemas() {
    // Check the policy map - Purpose: Example input
    validate("policy_map.schema.json", &parsed("inputs/policy_map.json"));
    // Check the rules - Purpose: Example input
    validate("population_rules.schema.json", &parsed("inputs/population_rules.json"));
    // Check a failed coverage report - Purpose: Includes an unclassified row
    validate("coverage_report.schema.json", &serde_json::from_str(&run(&["check", "--schema", "inputs/users_new_column.sql", "--policy", "inputs/policy_map.json", "--output-format", "json"]).1).unwrap());
    // Check a population report - Purpose: Includes a finding
    validate("population_report.schema.json", &serde_json::from_str(&run(&["population", "--data", "inputs/people.csv", "--rules", "inputs/population_rules.json", "--output-format", "json"]).1).unwrap());
}

// Mark the next function as a test - Purpose: Limits, repeats and encodings through the program
#[test]
// Define the test - Purpose: Exit two and three
fn hostile_inputs_end_with_the_right_codes() {
    // Make a scratch folder - Purpose: Unique per run
    let folder = std::env::temp_dir().join(format!("column_gate_inputs_{}", std::process::id()));
    // Create it - Purpose: For the files
    std::fs::create_dir_all(&folder).unwrap();
    // Define a writer - Purpose: Return the path text
    let write = |name: &str, bytes: &[u8]| { let path = folder.join(name); std::fs::write(&path, bytes).unwrap(); path.to_str().unwrap().to_string() };
    // Write an oversize schema - Purpose: One byte past the limit
    let large = write("large.sql", &vec![b' '; 16 * 1024 * 1024 + 1]);
    // Write a schema that is not text - Purpose: Unreadable
    let binary = write("binary.sql", &[0xff, 0xfe, 0x00]);
    // Write a repeated key policy - Purpose: Configuration error
    let repeated = write("repeated.json", br#"{"policy_map_version":1,"policy_map_version":1,"techniques":{},"classes":{},"columns":{}}"#);
    // Write a deeply nested policy - Purpose: No stack crash
    let deep = write("deep.json", "[".repeat(100_000).as_bytes());
    // Write a deeply nested YAML policy - Purpose: No stack crash
    let deep_yaml = write("deep.yaml", "[".repeat(100_000).as_bytes());
    // Expect three for oversize - Purpose: Size limit
    assert_eq!(run(&["check", "--schema", &large, "--policy", "inputs/policy_map.json"]).0, 3);
    // Expect three for bytes that are not text - Purpose: Unreadable
    assert_eq!(run(&["check", "--schema", &binary, "--policy", "inputs/policy_map.json"]).0, 3);
    // Loop over bad policies - Purpose: Configuration errors
    for policy in [&repeated, &deep, &deep_yaml] {
        // Expect two - Purpose: Refused without crashing
        assert_eq!(run(&["check", "--schema", "inputs/names.txt", "--policy", policy]).0, 2, "{policy}");
    }
    // Expect three for a directory - Purpose: Only files are read
    assert_eq!(run(&["check", "--schema", "inputs", "--policy", "inputs/policy_map.json", "--schema-format", "ddl"]).0, 3);
    // Check the version option - Purpose: Version 0.1.0
    assert!(run(&["--version"]).1.contains("0.1.0"));
    // Remove the scratch folder - Purpose: Clean up
    std::fs::remove_dir_all(&folder).unwrap();
}

// Mark the next function as a test - Purpose: Local reports are written whole
#[test]
// Define the test - Purpose: The file holds the same bytes as the JSON output
fn report_file_holds_the_printed_json() {
    // Name the file - Purpose: Unique per run
    let report = std::env::temp_dir().join(format!("column_gate_report_{}.json", std::process::id()));
    // Run with both - Purpose: File and screen
    let (code, printed, _) = run(&["check", "--schema", "inputs/users_covered.sql", "--policy", "inputs/policy_map.json", "--output-format", "json", "--report", report.to_str().unwrap()]);
    // Check success - Purpose: All covered
    assert_eq!(code, 0);
    // Compare the bytes - Purpose: Same document
    assert_eq!(std::fs::read_to_string(&report).unwrap(), printed);
    // Remove it - Purpose: Clean up
    std::fs::remove_file(&report).unwrap();
}
