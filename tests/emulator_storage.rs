// Run only when the cloud code is built - Purpose: The default build has none
#![cfg(feature = "cloud_storage")]
// Import base64 - Purpose: Sign the Azure container request
use base64::Engine;
// Import the store interface - Purpose: Read objects back directly
use object_store::{ObjectStore, ObjectStoreExt};
// Import the hash - Purpose: Sign the Azure container request
use sha2::{Digest, Sha256};
// Import process running - Purpose: Run the built program and curl
use std::process::Command;

// Set the public development key of Azurite - Purpose: Published in Microsoft documentation, never a real secret
const AZURE_KEY: &str = "Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==";

// Define a function called enabled - Purpose: A plain cargo test never touches the network
fn enabled() -> bool {
    // Read the switch - Purpose: Opt in
    let on = std::env::var("EMULATOR_TESTS").is_ok_and(|value| value == "1");
    // Conditional block: off - Purpose: Say so
    if !on {
        // Print the note - Purpose: A skip is never silent
        eprintln!("skipped: set EMULATOR_TESTS=1 to run emulator tests");
    }
    // Return the switch - Purpose: Callers return early
    on
}

// Define a function called curl with arguments - Purpose: Plain HTTP to a local emulator, returning status and body
fn curl(arguments: &[&str]) -> (u16, String) {
    // Run curl - Purpose: Append the status on its own line
    let output = Command::new("curl").args(["-s", "-w", "\n%{http_code}"]).args(arguments).output().unwrap();
    // Read the text - Purpose: Body and status
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    // Split them - Purpose: The status is last
    let (body, status) = text.rsplit_once('\n').unwrap();
    // Return both - Purpose: Done
    (status.parse().unwrap(), body.to_string())
}

// Define a function called keyed_hash with a key and a message - Purpose: Hash based message authentication code over SHA-256
fn keyed_hash(key: &[u8], message: &[u8]) -> Vec<u8> {
    // Build the padded key block - Purpose: Sixty four bytes
    let mut block = [0u8; 64];
    // Copy the key - Purpose: The development key is exactly one block
    block[..key.len()].copy_from_slice(key);
    // Hash the inner pad and message - Purpose: First pass
    let inner = Sha256::digest([block.map(|byte| byte ^ 0x36).as_slice(), message].concat());
    // Hash the outer pad and inner result - Purpose: Second pass
    Sha256::digest([block.map(|byte| byte ^ 0x5c).as_slice(), inner.as_slice()].concat()).to_vec()
}

// Define a function called azure_container with a method and a name - Purpose: Create or delete a container with a signed request
fn azure_container(method: &str, container: &str) -> u16 {
    // Get the date in the required form - Purpose: Part of the signature
    let date = String::from_utf8(Command::new("date").env("LC_ALL", "C").args(["-u", "+%a, %d %b %Y %H:%M:%S GMT"]).output().unwrap().stdout).unwrap().trim().to_string();
    // Build the text to sign - Purpose: The documented shared key form
    let text = format!("{method}\n\n\n\n\n\n\n\n\n\n\n\nx-ms-date:{date}\nx-ms-version:2021-08-06\n/devstoreaccount1/devstoreaccount1/{container}\nrestype:container");
    // Sign it - Purpose: With the public development key
    let engine = base64::engine::general_purpose::STANDARD;
    // Encode the signature - Purpose: Header text
    let signature = engine.encode(keyed_hash(&engine.decode(AZURE_KEY).unwrap(), text.as_bytes()));
    // Send the request - Purpose: Return the status
    curl(&["-X", method, "-H", &format!("x-ms-date: {date}"), "-H", "x-ms-version: 2021-08-06", "-H", "Content-Type:", "-H", "Content-Length: 0", "-H", &format!("Authorization: SharedKey devstoreaccount1:{signature}"), &format!("http://127.0.0.1:10000/devstoreaccount1/{container}?restype=container")]).0
}

// Define a function called unique with a platform - Purpose: A bucket name no other tool or run uses
fn unique(platform: &str) -> String {
    // Join name, platform and process - Purpose: Short and distinct
    format!("sensitive-column-gate-{platform}-{}", std::process::id())
}

// Define a function called gate with environment pairs and arguments - Purpose: Run the built program against an emulator
fn gate(environment: &[(&str, &str)], arguments: &[&str]) -> (i32, String, String) {
    // Run it - Purpose: With only the emulator settings added
    let output = Command::new(env!("CARGO_BIN_EXE_sensitive_column_coverage_gate")).args(arguments).envs(environment.iter().copied()).current_dir(env!("CARGO_MANIFEST_DIR")).output().unwrap();
    // Return the parts - Purpose: Code and texts
    (output.status.code().unwrap(), String::from_utf8(output.stdout).unwrap(), String::from_utf8(output.stderr).unwrap())
}

// Define a function called stored with a store and a path - Purpose: Read an object back without the adapter under test
fn stored(store: &dyn ObjectStore, path: &str) -> String {
    // Start a small runtime - Purpose: Wait for the request
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    // Fetch the bytes - Purpose: Direct read
    let bytes = runtime.block_on(async { store.get(&object_store::path::Path::from(path)).await.unwrap().bytes().await.unwrap() });
    // Return the text - Purpose: Reports are UTF-8
    String::from_utf8(bytes.to_vec()).unwrap()
}

// Define a function called round_trip with environment, a base address and a direct store - Purpose: Write a report and read inputs through the adapter
fn round_trip(environment: &[(&str, &str)], base: &str, store: &dyn ObjectStore) {
    // Run a gate that writes its report to the cloud - Purpose: Tests writing
    let (code, printed, errors) = gate(environment, &["check", "--schema", "conformance/inputs/users_new_column.sql", "--policy", "conformance/inputs/policy_map.json", "--output-format", "json", "--report", &format!("{base}/out/report.json")]);
    // Expect the finding - Purpose: The write did not fail
    assert_eq!(code, 1, "{errors}");
    // Compare the stored bytes - Purpose: Exactly what was printed
    assert_eq!(stored(store, "out/report.json"), printed);
    // Read that object back as the policy - Purpose: Tests reading; a report is not a policy, so the error names its first key
    let (code, _, errors) = gate(environment, &["check", "--schema", "conformance/inputs/users_covered.sql", "--policy", &format!("{base}/out/report.json")]);
    // Expect a configuration error naming report content - Purpose: The bytes were read
    assert!(code == 2 && errors.contains("report_version"), "{code} {errors}");
    // Read a missing object - Purpose: Exit three
    assert_eq!(gate(environment, &["check", "--schema", &format!("{base}/absent.sql"), "--policy", "conformance/inputs/policy_map.json"]).0, 3);
}

// Mark the next function as a test - Purpose: Amazon through moto
#[test]
// Define the test - Purpose: Write, read, missing
fn amazon_emulator_round_trip() {
    // Conditional block: not asked - Purpose: Skip
    if !enabled() {
        // Return early - Purpose: Nothing to do
        return;
    }
    // Name the bucket - Purpose: Unique
    let bucket = unique("amazon");
    // Create it - Purpose: The emulator accepts an unsigned request
    assert_eq!(curl(&["-X", "PUT", &format!("http://127.0.0.1:5001/{bucket}")]).0, 200);
    // Run the round trip - Purpose: Dummy credentials only
    round_trip(&[("AWS_ENDPOINT", "http://127.0.0.1:5001"), ("AWS_ALLOW_HTTP", "true"), ("AWS_REGION", "us-east-1"), ("AWS_ACCESS_KEY_ID", "dummy"), ("AWS_SECRET_ACCESS_KEY", "dummy")], &format!("s3://{bucket}"), &object_store::aws::AmazonS3Builder::new().with_endpoint("http://127.0.0.1:5001").with_allow_http(true).with_region("us-east-1").with_access_key_id("dummy").with_secret_access_key("dummy").with_bucket_name(&bucket).build().unwrap());
    // Delete the object with a signed request - Purpose: The stored object is private
    assert_eq!(curl(&["--aws-sigv4", "aws:amz:us-east-1:s3", "--user", "dummy:dummy", "-X", "DELETE", &format!("http://127.0.0.1:5001/{bucket}/out/report.json")]).0, 204);
    // Delete the bucket - Purpose: Clean up
    assert_eq!(curl(&["-X", "DELETE", &format!("http://127.0.0.1:5001/{bucket}")]).0, 204);
}

// Mark the next function as a test - Purpose: Azure through Azurite
#[test]
// Define the test - Purpose: Write, read, missing
fn azure_emulator_round_trip() {
    // Conditional block: not asked - Purpose: Skip
    if !enabled() {
        // Return early - Purpose: Nothing to do
        return;
    }
    // Name the container - Purpose: Unique
    let container = unique("azure");
    // Create it - Purpose: Signed request
    assert_eq!(azure_container("PUT", &container), 201);
    // Run the round trip - Purpose: The emulator setting supplies the development account
    round_trip(&[("AZURE_STORAGE_USE_EMULATOR", "true")], &format!("abfss://{container}"), &object_store::azure::MicrosoftAzureBuilder::new().with_use_emulator(true).with_container_name(&container).build().unwrap());
    // Delete the container and its objects - Purpose: Clean up
    azure_container("DELETE", &container);
}

// Mark the next function as a test - Purpose: Google through fake-gcs-server
#[test]
// Define the test - Purpose: Read works; this emulator refuses the upload
fn google_emulator_reads() {
    // Conditional block: not asked - Purpose: Skip
    if !enabled() {
        // Return early - Purpose: Nothing to do
        return;
    }
    // Name the bucket - Purpose: Unique
    let bucket = unique("google");
    // Create it - Purpose: JSON interface of the emulator
    assert_eq!(curl(&["-X", "POST", "-H", "content-type: application/json", "--data", &format!("{{\"name\":\"{bucket}\"}}"), "http://127.0.0.1:4443/storage/v1/b"]).0, 200);
    // Seed the schema - Purpose: Upload outside the adapter
    assert_eq!(curl(&["-X", "POST", "-H", "content-type: application/octet-stream", "--data-binary", "@conformance/inputs/users_new_column.sql", &format!("http://127.0.0.1:4443/upload/storage/v1/b/{bucket}/o?uploadType=media&name=schema.sql")]).0, 200);
    // Name the emulator - Purpose: Loopback only
    let environment = [("STORAGE_EMULATOR_HOST", "127.0.0.1:4443")];
    // Read the schema through the adapter - Purpose: The gate finds the column
    let (code, printed, errors) = gate(&environment, &["check", "--schema", &format!("gs://{bucket}/schema.sql"), "--policy", "conformance/inputs/policy_map.json"]);
    // Check the result - Purpose: Read worked
    assert!(code == 1 && printed.contains("users.phone_number"), "{code} {errors}");
    // Refuse a remote emulator address - Purpose: Unsigned requests stay on this computer
    assert_eq!(gate(&[("STORAGE_EMULATOR_HOST", "storage.example.com:443")], &["check", "--schema", &format!("gs://{bucket}/schema.sql"), "--policy", "conformance/inputs/policy_map.json"]).0, 3);
    // Delete the object - Purpose: Clean up
    curl(&["-X", "DELETE", &format!("http://127.0.0.1:4443/storage/v1/b/{bucket}/o/schema.sql")]);
    // Delete the bucket - Purpose: Clean up
    curl(&["-X", "DELETE", &format!("http://127.0.0.1:4443/storage/v1/b/{bucket}")]);
}
