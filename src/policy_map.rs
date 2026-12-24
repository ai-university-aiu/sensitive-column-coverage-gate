// Import the error type - Purpose: Refusals
use crate::error_model::GateError;
// Import the strict reader - Purpose: Repeated keys are refused
use crate::strict_documents::strict_documents_parse;
// Import deserialization - Purpose: Turn the tree into typed values
use serde::Deserialize;
// Import the sorted map - Purpose: Stable order in warnings
use std::collections::BTreeMap;

// Allow debugging output and reading - Purpose: Tests and loading
#[derive(Debug, Deserialize)]
// Apply the unknown key rule - Purpose: A misspelled key must not be ignored
#[serde(deny_unknown_fields)]
// Define one technique - Purpose: Whether the original can be recovered
pub struct Technique {
    // Hold the flag - Purpose: Drives the reversal rule
    pub reversible: bool,
}

// Allow debugging output and reading - Purpose: Tests and loading
#[derive(Debug, Deserialize)]
// Apply the unknown key rule - Purpose: A misspelled key must not be ignored
#[serde(deny_unknown_fields)]
// Define one class of data - Purpose: Its rules
pub struct DataClass {
    // Hold the sensitive flag - Purpose: Only sensitive classes need protection
    pub sensitive: bool,
    // Hold the approved techniques - Purpose: Absent means none
    #[serde(default)]
    // Define the list - Purpose: Technique names
    pub approved_techniques: Vec<String>,
    // Hold the zones - Purpose: Absent means reversal nowhere
    #[serde(default)]
    // Define the list - Purpose: Zone names
    pub reversal_allowed_zones: Vec<String>,
}

// Allow debugging output and reading - Purpose: Tests and loading
#[derive(Debug, Deserialize)]
// Apply the unknown key rule - Purpose: A misspelled key must not be ignored
#[serde(deny_unknown_fields)]
// Define one column declaration - Purpose: What the owner says about a column
pub struct Declaration {
    // Hold the class name - Purpose: Required
    pub class: String,
    // Hold the technique - Purpose: Optional
    pub technique: Option<String>,
    // Hold the zone - Purpose: Where the data is used
    pub zone: Option<String>,
}

// Allow debugging output and reading - Purpose: Tests and loading
#[derive(Debug, Deserialize)]
// Apply the unknown key rule - Purpose: A misspelled key must not be ignored
#[serde(deny_unknown_fields)]
// Define the whole map - Purpose: Techniques, classes and columns
pub struct PolicyMap {
    // Hold the version - Purpose: Only version one exists
    pub policy_map_version: u64,
    // Hold the techniques - Purpose: By name
    pub techniques: BTreeMap<String, Technique>,
    // Hold the classes - Purpose: By name
    pub classes: BTreeMap<String, DataClass>,
    // Hold the default zone - Purpose: Used when a column names none
    pub default_zone: Option<String>,
    // Hold the declarations - Purpose: By full column path
    pub columns: BTreeMap<String, Declaration>,
}

// Define a function called policy_map_load with bytes and a flag - Purpose: Read and check a policy map
pub fn policy_map_load(bytes: &[u8], is_yaml: bool) -> Result<PolicyMap, GateError> {
    // Read the tree strictly - Purpose: Refuse repeats
    let value = strict_documents_parse(bytes, is_yaml)?;
    // Turn it into typed values - Purpose: Refuse unknown or missing keys
    let policy: PolicyMap = serde_json::from_value(value).map_err(|error| GateError::error_model_configuration(format!("invalid policy map: {error}")))?;
    // Conditional block: unknown version - Purpose: Do not guess
    if policy.policy_map_version != 1 {
        // Return the refusal - Purpose: Say which version is supported
        return Err(GateError::error_model_configuration("policy_map_version must be 1"));
    }
    // Loop over the classes - Purpose: Every technique must exist
    for (class_name, class) in &policy.classes {
        // Conditional block: an unknown technique - Purpose: A typing mistake must not pass
        if let Some(unknown) = class.approved_techniques.iter().find(|technique| !policy.techniques.contains_key(*technique)) {
            // Return the refusal - Purpose: Name both
            return Err(GateError::error_model_configuration(format!("class {class_name:?} approves the undefined technique {unknown:?}")));
        }
    }
    // Loop over the declarations - Purpose: Every name must exist
    for (column, declaration) in &policy.columns {
        // Conditional block: unknown class - Purpose: Fail closed
        if !policy.classes.contains_key(&declaration.class) {
            // Return the refusal - Purpose: Name the column
            return Err(GateError::error_model_configuration(format!("column {column:?} names an undefined class")));
        }
        // Conditional block: unknown technique - Purpose: Fail closed
        if declaration.technique.as_ref().is_some_and(|technique| !policy.techniques.contains_key(technique)) {
            // Return the refusal - Purpose: Name the column
            return Err(GateError::error_model_configuration(format!("column {column:?} names an undefined technique")));
        }
    }
    // Return the map - Purpose: Done
    Ok(policy)
}
