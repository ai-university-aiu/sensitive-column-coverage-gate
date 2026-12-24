// Import the error type - Purpose: Every failure is an unreadable location
use crate::error_model::GateError;
// Import the local adapter and the boundary - Purpose: Local paths keep their behavior
use crate::storage::{LocalStorage, Storage};
// Import the platform builders - Purpose: One open source interface for three platforms
use object_store::{aws::AmazonS3Builder, azure::MicrosoftAzureBuilder, gcp::GoogleCloudStorageBuilder};
// Import the store interface - Purpose: Read and write objects
use object_store::{path::Path as ObjectPath, ObjectStore, ObjectStoreExt};
// Import the stream helper - Purpose: Read in pieces so the limit holds
use futures::StreamExt;
// Import shared ownership - Purpose: Stores are shared
use std::sync::Arc;

// Allow debugging output - Purpose: Tests print failures
#[derive(Debug)]
// Define a parsed cloud address - Purpose: Scheme, container, account and object path
pub struct CloudLocation {
    // Hold the scheme - Purpose: gs, s3 or abfss
    pub scheme: &'static str,
    // Hold the bucket or container - Purpose: Where the object lives
    pub container: String,
    // Hold the Azure account - Purpose: Empty unless the address names it
    pub account: String,
    // Hold the object path - Purpose: Inside the container
    pub path: String,
}

// Define the function type that opens a store - Purpose: The seam where tests put a stand-in
pub type CloudStoreOpener = Box<dyn Fn(&CloudLocation) -> Result<Arc<dyn ObjectStore>, GateError>>;

// Define a function called cloud_storage_parse with a location - Purpose: Split a cloud address and refuse odd ones
pub fn cloud_storage_parse(location: &str) -> Result<CloudLocation, GateError> {
    // Prepare the refusal - Purpose: One message
    let refuse = || GateError::error_model_unreadable(format!("the location {location:?} is not a usable gs://, s3:// or abfss:// object address"));
    // Split off the scheme - Purpose: Choose the platform
    let (scheme, rest) = location.split_once("://").ok_or_else(refuse)?;
    // Accept the three schemes - Purpose: Anything else is refused
    let scheme = ["gs", "s3", "abfss"].into_iter().find(|known| *known == scheme).ok_or_else(refuse)?;
    // Split container from path - Purpose: Both are needed
    let (authority, path) = rest.split_once('/').ok_or_else(refuse)?;
    // Conditional block: Azure may name the account - Purpose: container at account host
    let (container, account) = match authority.split_once('@') {
        // Arm for the long form - Purpose: Only the standard Azure host
        Some((container, host)) if scheme == "abfss" => (container, host.strip_suffix(".dfs.core.windows.net").filter(|account| !account.is_empty() && !account.contains('.')).ok_or_else(refuse)?),
        // Arm for a stray at sign - Purpose: Never treat it as a user name
        Some(_) => return Err(refuse()),
        // Arm for the short form - Purpose: No account
        None => (authority, ""),
    };
    // Conditional block: empty or dotted parts - Purpose: No path tricks
    if container.is_empty() || path.split('/').any(|part| part.is_empty() || part == "." || part == "..") {
        // Return the refusal - Purpose: Refuse
        return Err(refuse());
    }
    // Return the parts - Purpose: Done
    Ok(CloudLocation { scheme, container: container.to_string(), account: account.to_string(), path: path.to_string() })
}

// Define a function called cloud_storage_open with a location - Purpose: Open the real platform store using its standard credential search
fn cloud_storage_open(location: &CloudLocation) -> Result<Arc<dyn ObjectStore>, GateError> {
    // Prepare the failure - Purpose: Never copy the library text, which may hold addresses or tokens
    let fail = |_| GateError::error_model_unreadable(format!("the {} store could not be set up; check the standard credentials and settings", location.scheme));
    // Conditional block: choose by scheme - Purpose: One builder each
    match location.scheme {
        // Arm for Amazon - Purpose: Standard AWS variables
        "s3" => Ok(Arc::new(AmazonS3Builder::from_env().with_bucket_name(&location.container).build().map_err(fail)?)),
        // Arm for Azure - Purpose: Standard Azure variables
        "abfss" => {
            // Start from the environment - Purpose: Credentials come from there
            let mut builder = MicrosoftAzureBuilder::from_env().with_container_name(&location.container);
            // Conditional block: the address names the account - Purpose: Use it
            if !location.account.is_empty() {
                // Set the account - Purpose: From the address
                builder = builder.with_account(&location.account);
            }
            // Build - Purpose: Done
            Ok(Arc::new(builder.build().map_err(fail)?))
        }
        // Arm for Google - Purpose: Standard Google variables
        _ => {
            // Start from the environment - Purpose: Credentials come from there
            let mut builder = GoogleCloudStorageBuilder::from_env().with_bucket_name(&location.container);
            // Read the emulator variable - Purpose: The convention of other Google libraries
            let emulator = std::env::var("STORAGE_EMULATOR_HOST").unwrap_or_default();
            // Conditional block: an emulator is named - Purpose: It skips credentials, so only this computer is accepted
            if !emulator.trim().is_empty() {
                // Drop an optional scheme - Purpose: Compare the host
                let host = emulator.trim().trim_start_matches("http://");
                // Conditional block: not a loopback address - Purpose: Never send unsigned requests elsewhere
                if !["127.0.0.1:", "localhost:", "[::1]:"].iter().any(|local| host.strip_prefix(local).is_some_and(|port| !port.is_empty() && port.chars().all(|character| character.is_ascii_digit()))) {
                    // Return the refusal - Purpose: Say why
                    return Err(GateError::error_model_unreadable("STORAGE_EMULATOR_HOST must be a loopback address with a port"));
                }
                // Prepare a placeholder credential - Purpose: The look-alike ignores it
                let placeholder = Arc::new(object_store::StaticCredentialProvider::new(object_store::gcp::GcpCredential { bearer: "local-emulator-placeholder".to_string() }));
                // Point the builder at the look-alike - Purpose: Unsigned requests to this computer
                builder = builder.with_base_url(&format!("http://{host}")).with_skip_signature(true).with_credentials(placeholder).with_client_options(object_store::ClientOptions::new().with_allow_http(true));
            }
            // Build - Purpose: Done
            Ok(Arc::new(builder.build().map_err(fail)?))
        }
    }
}

// Define the cloud adapter - Purpose: Cloud addresses here, local paths passed on
pub struct CloudStorage {
    // Hold the opener - Purpose: Real or stand-in
    opener: CloudStoreOpener,
}

// Define the constructors and helpers - Purpose: Build and use the adapter
impl CloudStorage {
    // Define a function called cloud_storage_new - Purpose: The real adapter
    pub fn cloud_storage_new() -> CloudStorage {
        // Use the real platforms - Purpose: Standard credential search
        CloudStorage { opener: Box::new(cloud_storage_open) }
    }

    // Define a function called cloud_storage_with_opener with an opener - Purpose: Let tests supply a stand-in store
    pub fn cloud_storage_with_opener(opener: CloudStoreOpener) -> CloudStorage {
        // Keep the opener - Purpose: Done
        CloudStorage { opener }
    }

    // Define a function called cloud_storage_runtime - Purpose: A small runtime to wait for one request
    fn cloud_storage_runtime() -> Result<tokio::runtime::Runtime, GateError> {
        // Build a current thread runtime - Purpose: No extra threads
        tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_| GateError::error_model_unreadable("the runtime for cloud storage could not be started"))
    }
}

// Define a function called cloud_storage_fail with a verb, location and error - Purpose: Say what went wrong without copying library text
fn cloud_storage_fail(verb: &str, location: &str, error: &object_store::Error) -> GateError {
    // Choose a plain reason - Purpose: Three are enough
    let reason = match error {
        // Arm for missing objects - Purpose: The common case
        object_store::Error::NotFound { .. } => "the object was not found",
        // Arm for refused access - Purpose: Check credentials
        object_store::Error::PermissionDenied { .. } | object_store::Error::Unauthenticated { .. } => "access was denied or credentials are missing",
        // Arm for the rest - Purpose: General
        _ => "the storage request failed",
    };
    // Return the error - Purpose: Unreadable location
    GateError::error_model_unreadable(format!("cannot {verb} {location:?}: {reason}"))
}

// Implement the boundary - Purpose: Read and write objects
impl Storage for CloudStorage {
    // Define reading - Purpose: Bounded streaming
    fn storage_read(&self, location: &str, limit: u64) -> Result<Vec<u8>, GateError> {
        // Conditional block: a local path - Purpose: Pass it on
        if !location.contains("://") {
            // Return the local result - Purpose: Same behavior
            return LocalStorage.storage_read(location, limit);
        }
        // Parse the address - Purpose: Refuse odd ones
        let parsed = cloud_storage_parse(location)?;
        // Open the store - Purpose: For this container
        let store = (self.opener)(&parsed)?;
        // Build the object path - Purpose: Kept as written
        let path = ObjectPath::parse(&parsed.path).map_err(|_| GateError::error_model_unreadable(format!("the object path in {location:?} is not usable")))?;
        // Wait for the request - Purpose: Read the pieces
        CloudStorage::cloud_storage_runtime()?.block_on(async {
            // Ask for the object - Purpose: Starts the stream
            let mut stream = store.get(&path).await.map_err(|error| cloud_storage_fail("read", location, &error))?.into_stream();
            // Start the buffer - Purpose: Collect
            let mut bytes = Vec::new();
            // Loop over pieces - Purpose: Stop as soon as the limit is passed
            while let Some(piece) = stream.next().await {
                // Keep the piece - Purpose: Grow
                bytes.extend_from_slice(&piece.map_err(|error| cloud_storage_fail("read", location, &error))?);
                // Conditional block: too large - Purpose: Enforce the limit
                if bytes.len() as u64 > limit {
                    // Return the refusal - Purpose: Say the limit
                    return Err(GateError::error_model_unreadable(format!("cannot read {location:?}: larger than the limit of {limit} bytes")));
                }
            }
            // Return the bytes - Purpose: Done
            Ok(bytes)
        })
    }

    // Define writing - Purpose: One put request
    fn storage_write(&self, location: &str, bytes: &[u8]) -> Result<(), GateError> {
        // Conditional block: a local path - Purpose: Pass it on
        if !location.contains("://") {
            // Return the local result - Purpose: Same behavior
            return LocalStorage.storage_write(location, bytes);
        }
        // Parse the address - Purpose: Refuse odd ones
        let parsed = cloud_storage_parse(location)?;
        // Open the store - Purpose: For this container
        let store = (self.opener)(&parsed)?;
        // Build the object path - Purpose: Kept as written
        let path = ObjectPath::parse(&parsed.path).map_err(|_| GateError::error_model_unreadable(format!("the object path in {location:?} is not usable")))?;
        // Wait for the request - Purpose: Send the bytes
        CloudStorage::cloud_storage_runtime()?.block_on(store.put(&path, bytes.to_vec().into())).map(|_| ()).map_err(|error| cloud_storage_fail("write", location, &error))
    }
}
