// Declare the shared helpers - Purpose: Reuse the synthetic policy text
mod common;
// Import the runner - Purpose: Test it against a stand-in storage
use sensitive_column_coverage_gate::command_line::command_line_run;
// Import the error types - Purpose: The stand-in returns them
use sensitive_column_coverage_gate::error_model::{GateError, GateErrorKind};
// Import the storage trait - Purpose: The boundary being mocked
use sensitive_column_coverage_gate::storage::Storage;
// Import interior mutability - Purpose: Record calls
use std::cell::RefCell;

// Define the stand-in storage - Purpose: Remember every call and answer from memory
#[derive(Default)]
// Define its fields - Purpose: Files to serve, calls made, and a switch for failing writes
struct MockStorage {
    // Hold the files - Purpose: Location and bytes
    files: Vec<(String, Vec<u8>)>,
    // Record reads and writes - Purpose: Interaction checks
    calls: RefCell<Vec<String>>,
    // Hold written bytes - Purpose: Check the report
    written: RefCell<Vec<u8>>,
    // Make writes fail - Purpose: Test the error path
    fail_writes: bool,
}

// Implement the trait - Purpose: Stand in for the real world
impl Storage for MockStorage {
    // Define reading - Purpose: Record and answer
    fn storage_read(&self, location: &str, limit: u64) -> Result<Vec<u8>, GateError> {
        // Record the call - Purpose: Order and limit are part of the contract
        self.calls.borrow_mut().push(format!("read {location} {limit}"));
        // Find the file or fail - Purpose: Missing files are unreadable
        self.files.iter().find(|file| file.0 == location).map(|file| file.1.clone()).ok_or(GateError { kind: GateErrorKind::Unreadable, message: "not found".into() })
    }
    // Define writing - Purpose: Record and keep
    fn storage_write(&self, location: &str, bytes: &[u8]) -> Result<(), GateError> {
        // Record the call - Purpose: Interaction check
        self.calls.borrow_mut().push(format!("write {location}"));
        // Conditional block: fail when asked - Purpose: Simulate a refused write
        if self.fail_writes {
            // Return the failure - Purpose: Unreadable location
            return Err(GateError { kind: GateErrorKind::Unreadable, message: "refused".into() });
        }
        // Keep the bytes - Purpose: Check later
        *self.written.borrow_mut() = bytes.to_vec();
        // Report success - Purpose: Done
        Ok(())
    }
}

// Define a function called storage with a schema text - Purpose: A stand-in holding a schema and the shared policy
fn storage(schema: &str) -> MockStorage {
    // Build it - Purpose: Two files
    MockStorage { files: vec![("s3://bucket/schema.sql".into(), schema.into()), ("gs://bucket/policy.json".into(), common::POLICY.into())], ..Default::default() }
}

// Define a function called arguments with a text - Purpose: Split a command line on spaces
fn arguments(text: &str) -> Vec<String> {
    // Split - Purpose: Test arguments have no spaces
    text.split(' ').map(String::from).collect()
}

// Mark the next function as a test - Purpose: Cover the gate interaction
#[test]
// Define the test - Purpose: Reads both inputs, writes the report, exits one
fn check_reads_inputs_writes_report_and_fails() {
    // Build the stand-in - Purpose: One unclassified column
    let mock = storage("create table users (identifier int, phone_number text);");
    // Run the command - Purpose: Gate
    let outcome = command_line_run(&arguments("check --schema s3://bucket/schema.sql --policy gs://bucket/policy.json --report abfss://container/report.json"), &mock);
    // Check the code - Purpose: A finding
    assert_eq!(outcome.code, 1);
    // Check the text - Purpose: Names the column
    assert!(outcome.standard_output.contains("users.phone_number"));
    // Check the calls - Purpose: Limits are passed to the boundary
    assert_eq!(*mock.calls.borrow(), vec!["read s3://bucket/schema.sql 16777216", "read gs://bucket/policy.json 4194304", "write abfss://container/report.json"]);
    // Parse the report - Purpose: Valid JSON with the verdict
    let report: serde_json::Value = serde_json::from_slice(&mock.written.borrow()).unwrap();
    // Check the verdict - Purpose: Failed
    assert_eq!(report["verdict"], "failed");
    // Check the hash - Purpose: Stale schema detection
    assert_eq!(report["schema_sha256"].as_str().unwrap().len(), 64);
}

// Mark the next function as a test - Purpose: Table is a view
#[test]
// Define the test - Purpose: Table exits zero even with findings and writes nothing without a report option
fn table_exits_zero_and_writes_nothing() {
    // Build the stand-in - Purpose: One unclassified column
    let mock = storage("create table users (phone_number text);");
    // Run the command - Purpose: View
    let outcome = command_line_run(&arguments("table --schema s3://bucket/schema.sql --policy gs://bucket/policy.json"), &mock);
    // Check the code - Purpose: Not a gate
    assert_eq!(outcome.code, 0);
    // Check the calls - Purpose: Two reads only
    assert_eq!(mock.calls.borrow().len(), 2);
}

// Mark the next function as a test - Purpose: Failures carry their exit codes
#[test]
// Define the test - Purpose: Three for unreadable, two for bad arguments and schema
fn failures_have_exit_codes() {
    // Build a stand-in with failing writes - Purpose: Report cannot be stored
    let mut mock = storage("create table users (identifier int);");
    // Switch on failure - Purpose: Simulate
    mock.fail_writes = true;
    // Check the write failure - Purpose: Exit three
    assert_eq!(command_line_run(&arguments("check --schema s3://bucket/schema.sql --policy gs://bucket/policy.json --report x.json"), &mock).code, 3);
    // Check a missing input - Purpose: Exit three
    assert_eq!(command_line_run(&arguments("check --schema missing.sql --policy gs://bucket/policy.json"), &mock).code, 3);
    // Check an unknown file ending - Purpose: Exit two
    assert_eq!(command_line_run(&arguments("check --schema schema.bin --policy gs://bucket/policy.json"), &mock).code, 2);
    // Check a bad command - Purpose: Exit two
    assert_eq!(command_line_run(&arguments("frobnicate"), &mock).code, 2);
    // Check help - Purpose: Exit zero
    assert_eq!(command_line_run(&arguments("--help"), &mock).code, 0);
}
