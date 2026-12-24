// Import the policy types - Purpose: The rules to apply
use crate::policy_map::PolicyMap;
// Import the column type - Purpose: What is judged
use crate::schema_reading::SchemaColumn;
// Import serialization - Purpose: Reports are JSON
use serde::Serialize;
// Import the set type - Purpose: Find stale declarations
use std::collections::BTreeSet;

// Define how findings are written - Purpose: JSON output
#[derive(Debug, Serialize)]
// Define one finding - Purpose: Rule, column and reason
pub struct Finding {
    // Hold the rule code - Purpose: Stable name
    pub code: &'static str,
    // Hold the column path - Purpose: Which column
    pub column: String,
    // Hold the reason - Purpose: Plain words
    pub message: String,
}

// Define how rows are written - Purpose: JSON output
#[derive(Debug, Serialize)]
// Define one row of the coverage table - Purpose: What is known about a column
pub struct CoverageRow {
    // Hold the column path - Purpose: Which column
    pub column: String,
    // Hold the type - Purpose: From the schema
    pub type_name: String,
    // Hold the class - Purpose: Empty when unclassified
    pub class: String,
    // Hold the sensitive flag - Purpose: Absent when unclassified
    pub sensitive: Option<bool>,
    // Hold the technique - Purpose: Empty when none
    pub technique: String,
    // Hold the zone - Purpose: Empty when none
    pub zone: String,
    // Hold the status - Purpose: passed or failed
    pub status: &'static str,
}

// Define how the report is written - Purpose: JSON output
#[derive(Debug, Serialize)]
// Define the coverage report - Purpose: Table, findings and warnings
pub struct CoverageReport {
    // Hold the rows - Purpose: Schema order
    pub columns: Vec<CoverageRow>,
    // Hold the findings - Purpose: Schema order
    pub findings: Vec<Finding>,
    // Hold the warnings - Purpose: Notes that do not fail the gate
    pub warnings: Vec<String>,
}

// Define a function called coverage_evaluate with columns and a policy - Purpose: Judge every column against the rules
pub fn coverage_evaluate(columns: &[SchemaColumn], policy: &PolicyMap) -> CoverageReport {
    // Start the report - Purpose: Empty lists
    let mut report = CoverageReport { columns: Vec::new(), findings: Vec::new(), warnings: Vec::new() };
    // Loop over the columns - Purpose: Every one appears in the table
    for column in columns {
        // Note the findings so far - Purpose: Decide this row's status afterwards
        let before = report.findings.len();
        // Start the row - Purpose: Nothing known yet
        let mut row = CoverageRow { column: column.name.clone(), type_name: column.type_name.clone(), class: String::new(), sensitive: None, technique: String::new(), zone: String::new(), status: "passed" };
        // Prepare to add findings - Purpose: Same shape for each
        let mut add = |code: &'static str, message: &str| report.findings.push(Finding { code, column: column.name.clone(), message: message.to_string() });
        // Conditional block: declared or not - Purpose: Unknown names always fail
        if let Some(declaration) = policy.columns.get(&column.name) {
            // Take the class - Purpose: The loader proved it exists
            let class = &policy.classes[&declaration.class];
            // Fill the class - Purpose: Table output
            row.class = declaration.class.clone();
            // Fill the flag - Purpose: Table output
            row.sensitive = Some(class.sensitive);
            // Fill the technique - Purpose: Table output
            row.technique = declaration.technique.clone().unwrap_or_default();
            // Fill the zone - Purpose: Column zone, else the default
            row.zone = declaration.zone.clone().or_else(|| policy.default_zone.clone()).unwrap_or_default();
            // Conditional block: sensitive - Purpose: Only these need protection
            if class.sensitive {
                // Conditional block: the class approves nothing - Purpose: The policy itself has a hole
                if class.approved_techniques.is_empty() {
                    // Add the finding - Purpose: No technique can satisfy it
                    add("sensitive_class_has_no_approved_technique", "the class is sensitive but approves no technique");
                }
                // Conditional block: with or without a technique - Purpose: Each case has its rule
                match &declaration.technique {
                    // Arm for none - Purpose: Unprotected
                    None => add("sensitive_column_without_technique", "a sensitive column declares no technique"),
                    // Arm for one - Purpose: Check approval and reversal
                    Some(technique) => {
                        // Conditional block: not on the list - Purpose: Only approved techniques
                        if !class.approved_techniques.is_empty() && !class.approved_techniques.contains(technique) {
                            // Add the finding - Purpose: Say which rule
                            add("technique_not_approved", "the technique is not approved for this class");
                        }
                        // Conditional block: reversible outside an allowed zone - Purpose: The reversal rule
                        if policy.techniques[technique].reversible && !class.reversal_allowed_zones.contains(&row.zone) {
                            // Add the finding - Purpose: Say which rule
                            add("reversal_not_allowed_in_zone", "the technique is reversible and this zone does not allow reversal");
                        }
                    }
                }
            }
        // Otherwise the column is undeclared - Purpose: Unknown names always fail
        } else {
            // Add the finding - Purpose: The headline rule
            add("unclassified_column", "the column has no declared class");
        }
        // Conditional block: any finding was added - Purpose: Mark the row
        if report.findings.len() > before {
            // Set the status - Purpose: Failed
            row.status = "failed";
        }
        // Keep the row - Purpose: Done
        report.columns.push(row);
    }
    // Collect the schema names - Purpose: Fast lookup
    let present: BTreeSet<&str> = columns.iter().map(|column| column.name.as_str()).collect();
    // Loop over declarations that name nothing - Purpose: Likely renamed or misspelled
    for name in policy.columns.keys().filter(|name| !present.contains(name.as_str())) {
        // Add the warning - Purpose: It does not fail the gate
        report.warnings.push(format!("stale declaration: {name:?} is not a column of this schema"));
    }
    // Return the report - Purpose: Done
    report
}
