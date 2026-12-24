// Import the judge - Purpose: Under test
use sensitive_column_coverage_gate::coverage::coverage_evaluate;
// Import the policy loader - Purpose: Build policies
use sensitive_column_coverage_gate::policy_map::policy_map_load;
// Import the population judge - Purpose: Under test
use sensitive_column_coverage_gate::population::{population_evaluate, population_rules_load};
// Import the readers - Purpose: Under test
use sensitive_column_coverage_gate::schema_reading::{schema_reading_read, SchemaFormat};
// Import the property tools - Purpose: Generated inputs
use proptest::prelude::*;

// Define the properties - Purpose: Statements that hold for all inputs
proptest! {
    // Mark the next function as a test - Purpose: No column is lost and none is missed
    #[test]
    // Define the property - Purpose: Exactly the undeclared columns are findings
    fn exactly_the_undeclared_columns_are_found(columns in proptest::collection::btree_map("c_[a-z]{1,8}", any::<bool>(), 1..30)) {
        // Build the table text - Purpose: Every column, half added later
        let names: Vec<&String> = columns.keys().collect();
        // Split the list - Purpose: Creation and alteration
        let (first, later) = names.split_at(names.len().div_ceil(2));
        // Write the creation - Purpose: First half
        let mut text = format!("create table t ({});", first.iter().map(|name| format!("{name} int")).collect::<Vec<_>>().join(", "));
        // Loop over the later half - Purpose: One alteration each
        for name in later {
            // Append the alteration - Purpose: Add a column
            text.push_str(&format!("alter table t add column {name} text;"));
        }
        // Declare the chosen ones - Purpose: Policy entries
        let declared: Vec<String> = columns.iter().filter(|(_, declared)| **declared).map(|(name, _)| format!("\"t.{name}\": {{\"class\": \"public\"}}")).collect();
        // Build the policy - Purpose: One public class
        let policy = format!("{{\"policy_map_version\":1,\"techniques\":{{}},\"classes\":{{\"public\":{{\"sensitive\":false}}}},\"columns\":{{{}}}}}", declared.join(","));
        // Read the columns - Purpose: Real reader
        let outcome = schema_reading_read(text.as_bytes(), SchemaFormat::Ddl).unwrap();
        // Require every column - Purpose: Nothing lost
        prop_assert_eq!(outcome.columns.len(), columns.len());
        // Judge - Purpose: Real judge
        let report = coverage_evaluate(&outcome.columns, &policy_map_load(policy.as_bytes(), false).unwrap());
        // Collect the found names - Purpose: Sorted for comparison
        let mut found: Vec<String> = report.findings.iter().map(|finding| finding.column.clone()).collect();
        // Sort them - Purpose: Schema order differs
        found.sort();
        // Compute the expected names - Purpose: The undeclared ones
        let expected: Vec<String> = columns.iter().filter(|(_, declared)| !**declared).map(|(name, _)| format!("t.{name}")).collect();
        // Compare - Purpose: Exact
        prop_assert_eq!(found, expected);
    }

    // Mark the next function as a test - Purpose: Hostile text never crashes
    #[test]
    // Define the property - Purpose: Readers return instead of panicking
    fn readers_never_panic(text in "(create |alter |table |add |struct|array|<|>|\\(|\\)|,|;|'|\"|`|\\[|\\]|\\$|/\\*|\\*/|--|#|\\.|:| |\n|a|key|drop |rename |to |[a-z]{1,3}|\\PC){0,40}") {
        // Loop over the formats - Purpose: All readers
        for format in [SchemaFormat::Ddl, SchemaFormat::JsonSchema, SchemaFormat::HeaderRow, SchemaFormat::NameList] {
            // Read and ignore the result - Purpose: Only a panic fails
            let _ = schema_reading_read(text.as_bytes(), format);
        }
    }

    // Mark the next function as a test - Purpose: Counting is complete
    #[test]
    // Define the property - Purpose: Group counts plus undeclared equal the total
    fn population_counts_add_up(values in proptest::collection::vec("[abc]?", 0..60)) {
        // Load the rules - Purpose: Two groups
        let rules = population_rules_load(br#"{"population_rules_version":1,"dimensions":[{"column":"g","groups":[{"name":"first","values":["a"],"minimum_count":0},{"name":"second","values":["b"],"minimum_count":0}]}]}"#, false).unwrap();
        // Build the data - Purpose: A second column keeps empty values as rows
        let data: String = std::iter::once("g,h".to_string()).chain(values.iter().map(|value| format!("{value},1"))).collect::<Vec<_>>().join("\n");
        // Judge - Purpose: Real judge
        let report = population_evaluate(data.as_bytes(), &rules).unwrap();
        // Compare the totals - Purpose: Every row is in exactly one place
        prop_assert_eq!(report.groups.iter().map(|group| group.count).sum::<u64>(), values.len() as u64);
        // Compare with the input - Purpose: The total is the row count
        prop_assert_eq!(report.total_rows, values.len() as u64);
    }
}
