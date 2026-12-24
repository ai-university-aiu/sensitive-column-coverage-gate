// Run only when the cloud code is built - Purpose: The default build has none
#![cfg(feature = "cloud_storage")]
// Import the adapter - Purpose: Test it against an in-memory store
use sensitive_column_coverage_gate::cloud_storage::{cloud_storage_parse, CloudStorage};
// Import the error kinds - Purpose: Check failures
use sensitive_column_coverage_gate::error_model::GateErrorKind;
// Import the boundary - Purpose: Call it
use sensitive_column_coverage_gate::storage::Storage;
// Import the store types - Purpose: A stand-in store
use object_store::{memory::InMemory, ObjectStore};
// Import shared ownership - Purpose: One store for all calls
use std::sync::Arc;

// Mark the next function as a test - Purpose: Address parsing
#[test]
// Define the test - Purpose: Three schemes and the refusals
fn cloud_addresses_are_parsed_or_refused() {
    // Parse the Azure long form - Purpose: Account and container
    let azure = cloud_storage_parse("abfss://box@account.dfs.core.windows.net/a/b.sql").unwrap();
    // Compare the parts - Purpose: Exact
    assert_eq!((azure.scheme, azure.container.as_str(), azure.account.as_str(), azure.path.as_str()), ("abfss", "box", "account", "a/b.sql"));
    // Parse the short forms - Purpose: Buckets
    assert_eq!(cloud_storage_parse("s3://bucket/x").unwrap().container, "bucket");
    // Loop over bad addresses - Purpose: Each is refused
    for bad in ["http://host/x", "s3://bucket", "s3://bucket/", "gs:///x", "gs://bucket/a/../b", "gs://bucket/a//b", "abfss://box@other.example.com/x", "s3://user@bucket/x"] {
        // Demand refusal - Purpose: Unreadable location
        assert_eq!(cloud_storage_parse(bad).expect_err(bad).kind, GateErrorKind::Unreadable);
    }
}

// Mark the next function as a test - Purpose: Reading and writing through the boundary
#[test]
// Define the test - Purpose: Round trip, limit and missing object
fn cloud_storage_round_trips_and_enforces_limits() {
    // Make the store - Purpose: Stand-in
    let store: Arc<dyn ObjectStore> = Arc::new(InMemory::new());
    // Make the adapter - Purpose: Always hand out the stand-in
    let adapter = CloudStorage::cloud_storage_with_opener(Box::new(move |_| Ok(store.clone())));
    // Write - Purpose: Store bytes
    adapter.storage_write("s3://bucket/a/report.json", b"12345").unwrap();
    // Read back - Purpose: Same bytes
    assert_eq!(adapter.storage_read("s3://bucket/a/report.json", 5).unwrap(), b"12345");
    // Read with a smaller limit - Purpose: Refused
    assert_eq!(adapter.storage_read("s3://bucket/a/report.json", 4).unwrap_err().kind, GateErrorKind::Unreadable);
    // Read a missing object - Purpose: Refused
    assert_eq!(adapter.storage_read("s3://bucket/none", 4).unwrap_err().kind, GateErrorKind::Unreadable);
    // Read a local file through the same adapter - Purpose: Local paths still work
    assert!(!adapter.storage_read("Cargo.toml", 1_000_000).unwrap().is_empty());
}
