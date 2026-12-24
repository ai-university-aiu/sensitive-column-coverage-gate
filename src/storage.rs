// Import the error type - Purpose: Failures are unreadable locations
use crate::error_model::GateError;
// Import file reading and writing - Purpose: Bounded reads
use std::io::{Read, Write};

// Define the storage boundary - Purpose: The command line talks to the world only through this
pub trait Storage {
    // Declare reading with a size limit - Purpose: Larger inputs are refused
    fn storage_read(&self, location: &str, limit: u64) -> Result<Vec<u8>, GateError>;
    // Declare writing - Purpose: Store a report
    fn storage_write(&self, location: &str, bytes: &[u8]) -> Result<(), GateError>;
}

// Define the local file storage - Purpose: The default adapter
pub struct LocalStorage;

// Define a function called storage_refuse_cloud with a location - Purpose: Say plainly that this build or scheme cannot be used
fn storage_refuse_cloud(location: &str) -> Result<(), GateError> {
    // Conditional block: the location has a scheme - Purpose: Local paths have none
    if location.contains("://") {
        // Return the refusal - Purpose: Name the feature
        return Err(GateError::error_model_unreadable("only local paths work here; gs://, s3:// and abfss:// need a build with the cargo feature cloud_storage"));
    }
    // Report a local path - Purpose: Continue
    Ok(())
}

// Implement the boundary for local files - Purpose: No network
impl Storage for LocalStorage {
    // Define reading - Purpose: Regular files only, bounded
    fn storage_read(&self, location: &str, limit: u64) -> Result<Vec<u8>, GateError> {
        // Refuse cloud addresses - Purpose: This adapter is local
        storage_refuse_cloud(location)?;
        // Prepare the failure text - Purpose: Say which path failed
        let fail = |reason: &str| GateError::error_model_unreadable(format!("cannot read {location:?}: {reason}"));
        // Look at the path - Purpose: Devices and pipes could never end
        let metadata = std::fs::metadata(location).map_err(|_| fail("not found or no access"))?;
        // Conditional block: not a regular file - Purpose: Refuse
        if !metadata.is_file() {
            // Return the refusal - Purpose: Only files are read
            return Err(fail("not a regular file"));
        }
        // Start the buffer - Purpose: Collect the bytes
        let mut bytes = Vec::new();
        // Read at most one byte past the limit - Purpose: Detect oversize without reading all
        std::fs::File::open(location).and_then(|file| file.take(limit + 1).read_to_end(&mut bytes)).map_err(|_| fail("read failed"))?;
        // Conditional block: too large - Purpose: Enforce the limit
        if bytes.len() as u64 > limit {
            // Return the refusal - Purpose: Say the limit
            return Err(fail(&format!("larger than the limit of {limit} bytes")));
        }
        // Return the bytes - Purpose: Done
        Ok(bytes)
    }

    // Define writing - Purpose: Write beside the target, then rename, so readers never see half a file
    fn storage_write(&self, location: &str, bytes: &[u8]) -> Result<(), GateError> {
        // Refuse cloud addresses - Purpose: This adapter is local
        storage_refuse_cloud(location)?;
        // Prepare the failure text - Purpose: Say which path failed
        let fail = || GateError::error_model_unreadable(format!("cannot write {location:?}"));
        // Choose a temporary name - Purpose: Unique per process
        let temporary = format!("{location}.partial-{}", std::process::id());
        // Create the temporary file only when new - Purpose: Never follow a planted link
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temporary).map_err(|_| fail())?;
        // Write and rename - Purpose: Replace the target in one step
        let result = file.write_all(bytes).and_then(|_| std::fs::rename(&temporary, location));
        // Conditional block: it failed - Purpose: Leave no temporary file
        if result.is_err() {
            // Remove the temporary file - Purpose: Clean up
            let _ = std::fs::remove_file(&temporary);
        }
        // Report the outcome - Purpose: Unreadable location on failure
        result.map_err(|_| fail())
    }
}
