// Declare the cloud adapter when built - Purpose: Optional feature
#[cfg(feature = "cloud_storage")]
// Declare the module - Purpose: gs, s3 and abfss addresses
pub mod cloud_storage;
// Declare the command line - Purpose: Run one command
pub mod command_line;
// Declare the column judge - Purpose: Core rules
pub mod coverage;
// Declare the definition language reader - Purpose: DDL input
pub mod definition_language;
// Declare the errors - Purpose: Exit codes
pub mod error_model;
// Declare the policy map - Purpose: The rules file
pub mod policy_map;
// Declare the population judge - Purpose: Group coverage
pub mod population;
// Declare the writers - Purpose: Output
pub mod report_writer;
// Declare the schema readers - Purpose: Inputs
pub mod schema_reading;
// Declare the storage boundary - Purpose: Input and output
pub mod storage;
// Declare the strict document reader - Purpose: JSON and YAML
pub mod strict_documents;

// Choose this version without the cloud feature - Purpose: Local files only by default
#[cfg(not(feature = "cloud_storage"))]
// Define a function called sensitive_column_coverage_gate_storage - Purpose: The default build has no network code
pub fn sensitive_column_coverage_gate_storage() -> Box<dyn storage::Storage> {
    // Return the local adapter - Purpose: Done
    Box::new(storage::LocalStorage)
}

// Choose this version with the cloud feature - Purpose: Local and cloud
#[cfg(feature = "cloud_storage")]
// Define a function called sensitive_column_coverage_gate_storage - Purpose: Cloud addresses go to the cloud adapter
pub fn sensitive_column_coverage_gate_storage() -> Box<dyn storage::Storage> {
    // Return the combined adapter - Purpose: Done
    Box::new(cloud_storage::CloudStorage::cloud_storage_new())
}
