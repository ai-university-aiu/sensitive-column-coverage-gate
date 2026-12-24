// Import the error type - Purpose: Refusals
use crate::error_model::GateError;
// Import the strict reader - Purpose: Repeated keys are refused
use crate::strict_documents::strict_documents_parse;
// Import serialization traits - Purpose: Rules are read and reports written
use serde::{Deserialize, Serialize};
// Import maps and sets - Purpose: Match values to groups
use std::collections::{BTreeMap, BTreeSet};

// Set how many parts make a whole - Purpose: Four decimal places of a percent become whole numbers
const POPULATION_PARTS: u128 = 1_000_000;

// Allow debugging output and reading - Purpose: Tests and loading
#[derive(Debug, Deserialize)]
// Apply the unknown key rule - Purpose: A misspelled key must not be ignored
#[serde(deny_unknown_fields)]
// Define one group - Purpose: Its values and minimums
pub struct Group {
    // Hold the name - Purpose: The only group text ever printed
    pub name: String,
    // Hold the matching values - Purpose: Never printed
    pub values: Vec<String>,
    // Hold the minimum count - Purpose: Optional
    pub minimum_count: Option<u64>,
    // Hold the minimum percent - Purpose: Optional
    pub minimum_percent: Option<serde_json::Number>,
}

// Allow debugging output and reading - Purpose: Tests and loading
#[derive(Debug, Deserialize)]
// Apply the unknown key rule - Purpose: A misspelled key must not be ignored
#[serde(deny_unknown_fields)]
// Define one dimension - Purpose: A data column and its groups
pub struct Dimension {
    // Hold the column name - Purpose: Where to look
    pub column: String,
    // Hold the groups - Purpose: What must be covered
    pub groups: Vec<Group>,
    // Hold the undeclared limit - Purpose: Optional
    pub maximum_undeclared_percent: Option<serde_json::Number>,
}

// Allow debugging output and reading - Purpose: Tests and loading
#[derive(Debug, Deserialize)]
// Apply the unknown key rule - Purpose: A misspelled key must not be ignored
#[serde(deny_unknown_fields)]
// Define the rules document - Purpose: Version and dimensions
pub struct PopulationRules {
    // Hold the version - Purpose: Only version one exists
    pub population_rules_version: u64,
    // Hold the dimensions - Purpose: Each is judged alone
    pub dimensions: Vec<Dimension>,
}

// Define how findings are written - Purpose: JSON output
#[derive(Debug, Serialize)]
// Define one finding - Purpose: Rule and place
pub struct PopulationFinding {
    // Hold the rule code - Purpose: Stable name
    pub code: &'static str,
    // Hold the dimension column - Purpose: From the rules
    pub dimension: String,
    // Hold the group name - Purpose: Empty when the finding is about the dimension
    pub group: String,
}

// Define how group rows are written - Purpose: JSON output
#[derive(Debug, Serialize)]
// Define one row - Purpose: A group and its count
pub struct PopulationRow {
    // Hold the dimension column - Purpose: From the rules
    pub dimension: String,
    // Hold the group name - Purpose: From the rules
    pub group: String,
    // Hold the count - Purpose: Rows matched
    pub count: u64,
    // Hold the share in percent as text - Purpose: Fixed four decimals, rounded down
    pub percent: String,
    // Hold the status - Purpose: passed or failed
    pub status: &'static str,
}

// Define how the report is written - Purpose: JSON output
#[derive(Debug, Serialize)]
// Define the report - Purpose: Totals, rows and findings
pub struct PopulationReport {
    // Hold the total rows - Purpose: The base of every share
    pub total_rows: u64,
    // Hold the rows - Purpose: Rules order, with the undeclared row last per dimension
    pub groups: Vec<PopulationRow>,
    // Hold the findings - Purpose: Failures
    pub findings: Vec<PopulationFinding>,
}

// Define a function called population_parts with a percent - Purpose: Turn a percent into whole parts per million
fn population_parts(number: &serde_json::Number) -> Result<u128, GateError> {
    // Refuse text that is out of range or too precise - Purpose: One message
    let refuse = || GateError::error_model_configuration("a percent must be between 0 and 100 with at most four decimal places");
    // Read the number - Purpose: Nearest binary value
    let value = number.as_f64().ok_or_else(refuse)?;
    // Scale to parts per million - Purpose: Four decimals become whole
    let scaled = value * 10_000.0;
    // Conditional block: out of range or too precise - Purpose: Refuse
    if !(0.0..=1_000_000.0).contains(&scaled) || (scaled - scaled.round()).abs() > 1e-6 {
        // Return the refusal - Purpose: Never round a rule silently
        return Err(refuse());
    }
    // Return the whole parts - Purpose: Exact from here on
    Ok(scaled.round() as u128)
}

// Define a function called population_rules_load with bytes and a flag - Purpose: Read and check the rules
pub fn population_rules_load(bytes: &[u8], is_yaml: bool) -> Result<PopulationRules, GateError> {
    // Read the tree strictly - Purpose: Refuse repeats
    let value = strict_documents_parse(bytes, is_yaml)?;
    // Turn it into typed values without echoing values - Purpose: Rules hold data values
    let rules: PopulationRules = serde_json::from_value(value).map_err(|_| GateError::error_model_configuration("invalid population rules: check the keys and their types against the published schema"))?;
    // Conditional block: unknown version or nothing to check - Purpose: An empty gate must not pass
    if rules.population_rules_version != 1 || rules.dimensions.is_empty() {
        // Return the refusal - Purpose: Say what is needed
        return Err(GateError::error_model_configuration("population_rules_version must be 1 and at least one dimension is needed"));
    }
    // Start the column set - Purpose: Find repeated dimensions
    let mut columns = BTreeSet::new();
    // Loop over dimensions - Purpose: Check each
    for dimension in &rules.dimensions {
        // Conditional block: repeated or empty - Purpose: Ambiguous rules are refused
        if !columns.insert(&dimension.column) || dimension.groups.is_empty() {
            // Return the refusal - Purpose: Name the column
            return Err(GateError::error_model_configuration(format!("dimension {:?} is repeated or has no groups", dimension.column)));
        }
        // Start the name and value sets - Purpose: Groups must not overlap
        let (mut names, mut values) = (BTreeSet::new(), BTreeSet::new());
        // Loop over groups - Purpose: Check each
        for group in &dimension.groups {
            // Conditional block: unnamed, repeated or without a minimum - Purpose: Every group must be able to fail
            if group.name.is_empty() || !names.insert(&group.name) || group.minimum_count.is_none() && group.minimum_percent.is_none() {
                // Return the refusal - Purpose: Name the group
                return Err(GateError::error_model_configuration(format!("group {:?} needs a unique name and a minimum", group.name)));
            }
            // Loop over values - Purpose: One value belongs to one group
            for value in &group.values {
                // Conditional block: blank or repeated value - Purpose: Refuse without printing it
                if value.trim().is_empty() || !values.insert(value.trim()) {
                    // Return the refusal - Purpose: Name the group only
                    return Err(GateError::error_model_configuration(format!("group {:?} holds a blank value or one already used", group.name)));
                }
            }
            // Check the percent - Purpose: Range and precision
            group.minimum_percent.as_ref().map(population_parts).transpose()?;
        }
        // Check the undeclared limit - Purpose: Range and precision
        dimension.maximum_undeclared_percent.as_ref().map(population_parts).transpose()?;
    }
    // Return the rules - Purpose: Done
    Ok(rules)
}

// Define a function called population_percent with a count and total - Purpose: Print a share with four decimals
fn population_percent(count: u64, total: u64) -> String {
    // Compute parts per million rounded down - Purpose: Whole number arithmetic only
    let parts = (u128::from(count) * POPULATION_PARTS).checked_div(u128::from(total)).unwrap_or(0);
    // Format as percent - Purpose: Four decimal places
    format!("{}.{:04}", parts / 10_000, parts % 10_000)
}

// Define a function called population_evaluate with data bytes and rules - Purpose: Count group coverage and judge it
pub fn population_evaluate(data: &[u8], rules: &PopulationRules) -> Result<PopulationReport, GateError> {
    // Create the reader - Purpose: Uneven rows are errors
    let mut reader = csv::ReaderBuilder::new().from_reader(data);
    // Read the header - Purpose: Never echo parser text, which can quote data
    let header = reader.headers().map_err(|_| GateError::error_model_unreadable("the data header cannot be read"))?.clone();
    // Start the positions - Purpose: One per dimension
    let mut positions = Vec::new();
    // Loop over dimensions - Purpose: Find each column
    for dimension in &rules.dimensions {
        // Find every matching position - Purpose: The first name may carry a byte order mark
        let found: Vec<usize> = header.iter().enumerate().filter(|(_, name)| name.trim_start_matches('\u{feff}').trim() == dimension.column).map(|(index, _)| index).collect();
        // Conditional block: not exactly one - Purpose: Missing or ambiguous columns are refused
        if found.len() != 1 {
            // Return the refusal - Purpose: Name the column from the rules
            return Err(GateError::error_model_configuration(format!("the data must have exactly one column named {:?}", dimension.column)));
        }
        // Keep the position - Purpose: Used for every row
        positions.push(found[0]);
    }
    // Build the lookup from value to group - Purpose: One map per dimension
    let lookups: Vec<BTreeMap<&str, usize>> = rules.dimensions.iter().map(|dimension| dimension.groups.iter().enumerate().flat_map(|(index, group)| group.values.iter().map(move |value| (value.trim(), index))).collect()).collect();
    // Build the counters with one extra for undeclared - Purpose: Zero at first
    let mut counts: Vec<Vec<u64>> = rules.dimensions.iter().map(|dimension| vec![0; dimension.groups.len() + 1]).collect();
    // Count the rows - Purpose: The base of every share
    let mut total = 0u64;
    // Loop over data rows - Purpose: Stream the records
    for record in reader.records() {
        // Read the record - Purpose: Report the row number only
        let record = record.map_err(|_| GateError::error_model_unreadable(format!("data row {} cannot be read", total + 1)))?;
        // Count it - Purpose: Every row counts
        total += 1;
        // Loop over dimensions - Purpose: Count each
        for (index, position) in positions.iter().enumerate() {
            // Look up the value - Purpose: Unknown values go to the undeclared slot
            let group = lookups[index].get(record.get(*position).unwrap_or("").trim()).copied().unwrap_or(rules.dimensions[index].groups.len());
            // Add one - Purpose: Count
            counts[index][group] += 1;
        }
    }
    // Start the report - Purpose: Empty lists
    let mut report = PopulationReport { total_rows: total, groups: Vec::new(), findings: Vec::new() };
    // Conditional block: no rows - Purpose: An empty file never passes
    if total == 0 {
        // Add the finding - Purpose: One for the whole file
        report.findings.push(PopulationFinding { code: "no_data_rows", dimension: String::new(), group: String::new() });
    }
    // Loop over dimensions - Purpose: Judge each
    for (dimension, counted) in rules.dimensions.iter().zip(&counts) {
        // Loop over groups - Purpose: Judge each
        for (group, &count) in dimension.groups.iter().zip(counted) {
            // Note the findings so far - Purpose: Decide the status
            let before = report.findings.len();
            // Prepare a finding builder - Purpose: Same place for both rules
            let finding = |code| PopulationFinding { code, dimension: dimension.column.clone(), group: group.name.clone() };
            // Conditional block: below the minimum count - Purpose: Count rule
            if group.minimum_count.is_some_and(|minimum| count < minimum) {
                // Add the finding - Purpose: Too few rows
                report.findings.push(finding("group_below_minimum_count"));
            }
            // Conditional block: a share rule exists - Purpose: Compare by whole numbers
            if let Some(minimum) = group.minimum_percent.as_ref().map(population_parts).transpose()? {
                // Conditional block: compare cross products - Purpose: No division, no rounding
                if u128::from(count) * POPULATION_PARTS < minimum * u128::from(total) {
                    // Add the finding - Purpose: Too small a share
                    report.findings.push(finding("group_below_minimum_percent"));
                }
            }
            // Choose the status - Purpose: Failed when a finding was added or nothing was counted
            let status = if report.findings.len() > before || total == 0 { "failed" } else { "passed" };
            // Keep the row - Purpose: Table output
            report.groups.push(PopulationRow { dimension: dimension.column.clone(), group: group.name.clone(), count, percent: population_percent(count, total), status });
        }
        // Take the undeclared count - Purpose: Missing and unlisted values together
        let undeclared = counted[dimension.groups.len()];
        // Read the limit - Purpose: Optional
        let limit = dimension.maximum_undeclared_percent.as_ref().map(population_parts).transpose()?;
        // Decide whether it is exceeded - Purpose: Cross products again
        let exceeded = limit.is_some_and(|maximum| u128::from(undeclared) * POPULATION_PARTS > maximum * u128::from(total));
        // Conditional block: exceeded - Purpose: Add the finding
        if exceeded {
            // Add the finding - Purpose: Too much is not in any group
            report.findings.push(PopulationFinding { code: "undeclared_share_above_maximum", dimension: dimension.column.clone(), group: String::new() });
        }
        // Keep the undeclared row - Purpose: A fixed label, never the values
        report.groups.push(PopulationRow { dimension: dimension.column.clone(), group: "(undeclared or missing)".to_string(), count: undeclared, percent: population_percent(undeclared, total), status: if exceeded { "failed" } else { "passed" } });
    }
    // Return the report - Purpose: Done
    Ok(report)
}
