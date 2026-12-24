// Declare the shared helpers - Purpose: Reuse the synthetic policy text
mod common;
// Import the judge - Purpose: Test it with real collaborators
use sensitive_column_coverage_gate::coverage::coverage_evaluate;
// Import the error kinds - Purpose: Check which kind of failure happens
use sensitive_column_coverage_gate::error_model::GateErrorKind;
// Import the policy loader - Purpose: Build real policies
use sensitive_column_coverage_gate::policy_map::policy_map_load;
// Import the population judge - Purpose: Test group counting with real rules
use sensitive_column_coverage_gate::population::{population_evaluate, population_rules_load};
// Import the schema reader - Purpose: Test the readers with real text
use sensitive_column_coverage_gate::schema_reading::{schema_reading_read, SchemaColumn, SchemaFormat};

// Define a function called names with a schema text and format - Purpose: List the column names a reader finds
fn names(text: &str, format: SchemaFormat) -> Vec<String> {
    // Read and keep the names - Purpose: Fail the test if reading fails
    schema_reading_read(text.as_bytes(), format).expect("readable").columns.into_iter().map(|column| column.name).collect()
}

// Define a function called refused with a schema text and format - Purpose: Assert the reader fails closed
fn refused(text: &str, format: SchemaFormat) -> String {
    // Read and demand an error - Purpose: A silent skip would be the worst failure
    let error = schema_reading_read(text.as_bytes(), format).expect_err("must be refused");
    // Check the kind - Purpose: Schema errors exit with two
    assert_eq!(error.kind, GateErrorKind::Configuration);
    // Return the message - Purpose: Let callers check for leaks
    error.message
}

// Define a function called codes with column names - Purpose: Judge those columns against the shared policy
fn codes(columns: &[&str]) -> Vec<(String, String)> {
    // Load the policy - Purpose: Real loader, no stand-in
    let policy = policy_map_load(common::POLICY.as_bytes(), false).unwrap();
    // Build the columns - Purpose: Types do not matter to the judge
    let columns: Vec<SchemaColumn> = columns.iter().map(|name| SchemaColumn { name: name.to_string(), type_name: String::new() }).collect();
    // Judge and keep code and column - Purpose: Easy comparison
    coverage_evaluate(&columns, &policy).findings.into_iter().map(|finding| (finding.code.to_string(), finding.column)).collect()
}

// Mark the next function as a test - Purpose: Cover the headline failure
#[test]
// Define the test - Purpose: A new column is caught
fn unclassified_column_is_found() {
    // Compare the findings - Purpose: Only the new column fails
    assert_eq!(codes(&["users.identifier", "users.email", "users.phone_number"]), vec![("unclassified_column".to_string(), "users.phone_number".to_string())]);
}

// Mark the next function as a test - Purpose: Cover every sensitive rule
#[test]
// Define the test - Purpose: Each rule has its own code
fn sensitive_rules_are_found() {
    // Define a policy with broken declarations - Purpose: One column per rule
    let text = common::POLICY.replace(r#""users.identifier": {"class": "public"}"#, r#""a": {"class": "secret_class", "technique": "masking"}, "b": {"class": "direct_identifier"}, "c": {"class": "direct_identifier", "technique": "masking"}, "d": {"class": "direct_identifier", "technique": "tokenization"}"#);
    // Load it - Purpose: Real loader
    let policy = policy_map_load(text.as_bytes(), false).unwrap();
    // Build the columns - Purpose: One per rule
    let columns: Vec<SchemaColumn> = ["a", "b", "c", "d"].iter().map(|name| SchemaColumn { name: name.to_string(), type_name: String::new() }).collect();
    // Judge them - Purpose: Gather codes
    let report = coverage_evaluate(&columns, &policy);
    // Keep the codes - Purpose: Compare in column order
    let found: Vec<(&str, &str)> = report.findings.iter().map(|finding| (finding.column.as_str(), finding.code)).collect();
    // Compare - Purpose: Exact rule per column
    assert_eq!(found, vec![("a", "sensitive_class_has_no_approved_technique"), ("b", "sensitive_column_without_technique"), ("c", "technique_not_approved"), ("d", "reversal_not_allowed_in_zone")]);
    // Check the stale warnings - Purpose: The two other declarations name no column
    assert_eq!(report.warnings.len(), 2);
}

// Mark the next function as a test - Purpose: Policy mistakes are configuration errors
#[test]
// Define the test - Purpose: Undefined names, unknown keys and repeated keys are refused
fn broken_policies_are_refused() {
    // Loop over broken versions - Purpose: Each must exit with two
    for text in [
        // Break the policy by naming an undefined class - Purpose: It must be refused
        common::POLICY.replace(r#""class": "public""#, r#""class": "nothing""#),
        // Break the policy by naming an undefined technique - Purpose: It must be refused
        common::POLICY.replace(r#""technique": "redaction""#, r#""technique": "nothing""#),
        // Break the policy by approving an undefined technique - Purpose: It must be refused
        common::POLICY.replace(r#"["tokenization", "redaction"]"#, r#"["nothing"]"#),
        // Break the policy by misspelling a key - Purpose: It must be refused
        common::POLICY.replace(r#""default_zone""#, r#""default_zonee""#),
        // Break the policy by declaring a column twice - Purpose: It must be refused
        common::POLICY.replace(r#""users.identifier": {"class": "public"}"#, r#""users.email": {"class": "public"}"#),
        // Break the policy by using an unknown version - Purpose: It must be refused
        common::POLICY.replace(r#""policy_map_version": 1"#, r#""policy_map_version": 2"#),
    // End of the cases - Purpose: Run the check on each
    ] {
        // Load and demand failure - Purpose: No broken policy is accepted
        assert_eq!(policy_map_load(text.as_bytes(), false).expect_err("refused").kind, GateErrorKind::Configuration);
    }
}

// Mark the next function as a test - Purpose: YAML policies work and refuse repeats
#[test]
// Define the test - Purpose: Same rules for both document kinds
fn yaml_policy_loads_and_refuses_repeated_keys_and_aliases() {
    // Define a good document - Purpose: Smallest valid policy
    let good = "policy_map_version: 1\ntechniques: {}\nclasses:\n  public:\n    sensitive: false\ncolumns:\n  a:\n    class: public\n";
    // Load it - Purpose: Must succeed
    policy_map_load(good.as_bytes(), true).unwrap();
    // Loop over bad documents - Purpose: Repeats and aliases are refused
    for bad in [format!("{good}  a:\n    class: public\n"), good.replace("techniques: {}", "techniques: &x {}\ncopy: *x")] {
        // Demand failure - Purpose: Exit two
        assert_eq!(policy_map_load(bad.as_bytes(), true).expect_err("refused").kind, GateErrorKind::Configuration);
    }
}

// Mark the next function as a test - Purpose: Cover table creation text
#[test]
// Define the test - Purpose: Columns, constraints, comments, quoting and nesting
fn definition_language_lists_every_column() {
    // Define the text - Purpose: A mix of dialect habits
    let text = "-- people\nCREATE TABLE IF NOT EXISTS public.\"Users\" (\n  Identifier bigint PRIMARY KEY, /* note; */\n  `key` varchar(10) DEFAULT 'a;b),(c',\n  info STRUCT<city STRING, tags ARRAY<STRUCT<label STRING>>>,\n  [order] decimal(10,2),\n  CONSTRAINT c CHECK (identifier > 0),\n  KEY idx (identifier),\n  UNIQUE (identifier),\n  FOREIGN KEY (identifier) REFERENCES other(x)\n);\nCREATE INDEX i ON public.\"Users\"(identifier);\nINSERT INTO t VALUES ('CREATE TABLE z (a int)');";
    // Compare the names - Purpose: Nothing missed and nothing extra
    assert_eq!(names(text, SchemaFormat::Ddl), ["public.Users.identifier", "public.Users.key", "public.Users.info.city", "public.Users.info.tags[].label", "public.Users.order"]);
}

// Mark the next function as a test - Purpose: Migrations add and rename columns
#[test]
// Define the test - Purpose: Columns added later are listed
fn alter_table_changes_are_followed() {
    // Define the text - Purpose: Add, rename, drop and table rename
    let text = "create table users (a int, b int); alter table users add column phone_number text, drop column b; ALTER TABLE users ADD (x int, y int); alter table users rename column a to z; alter table users add constraint k unique (z); alter table users rename to people; alter table other add c int;";
    // Compare the names - Purpose: The final shape
    assert_eq!(names(text, SchemaFormat::Ddl), ["people.z", "people.phone_number", "people.x", "people.y", "other.c"]);
}

// Mark the next function as a test - Purpose: Anything that could hide columns stops the run
#[test]
// Define the test - Purpose: Fail closed
fn definition_language_fails_closed() {
    // Loop over hiding shapes - Purpose: Each must be refused
    for text in [
        // Case of a create from a query - Purpose: It must be refused
        "create table a as select * from b;",
        // Case of a copy of another table - Purpose: It must be refused
        "create table a (like b);",
        // Case of inherited columns - Purpose: It must be refused
        "create table a (x int) inherits (b);",
        // Case of a partition of another table - Purpose: It must be refused
        "create table a partition of b for values in (1);",
        // Case of a select into a new table - Purpose: It must be refused
        "select * into a from b;",
        // Case of two statements without a semicolon - Purpose: It must be refused
        "create table a (x int)\ncreate table b (y int)",
        // Case of a separator word in place of a semicolon - Purpose: It must be refused
        "create table a (x int)\nGO\ncreate table b (y int)\nGO",
        // Case of a statement hidden after a setting - Purpose: It must be refused
        "set x = 1\ncreate table b (y int);",
        // Case of an unknown alter action - Purpose: It must be refused
        "alter table a frobnicate b;",
        // Case of an unclosed bracket - Purpose: It must be refused
        "create table a (x int",
        // Case of an unclosed quote - Purpose: It must be refused
        "create table a (x int, 'oops)",
        // Case of an executable comment - Purpose: It must be refused
        "/*! create table hidden (x int) */ create table a (x int);",
        // Case of a file with no table - Purpose: It must be refused
        "insert into a values (1);",
        // Case of a dotted column name - Purpose: It must be refused
        "create table a (\"x.y\" int);",
    // End of the cases - Purpose: Run the check on each
    ] {
        // Demand refusal - Purpose: No silent skip
        refused(text, SchemaFormat::Ddl);
    }
}

// Mark the next function as a test - Purpose: Values never leak from type text
#[test]
// Define the test - Purpose: Enumerations and defaults are dropped
fn definition_language_types_carry_no_values() {
    // Read a table with values inside types - Purpose: Check the printed type
    let outcome = schema_reading_read(b"create table a (s enum('secret_value','other') default 'secret_value', n varchar(10) not null)", SchemaFormat::Ddl).unwrap();
    // Check the first type - Purpose: Arguments that are not numbers are removed
    assert_eq!(outcome.columns[0].type_name, "enum");
    // Check the second type - Purpose: Numeric sizes stay
    assert_eq!(outcome.columns[1].type_name, "varchar(10)");
}

// Mark the next function as a test - Purpose: Cover JSON Schema walking
#[test]
// Define the test - Purpose: Nesting, arrays, references and combinations
fn json_schema_is_flattened() {
    // Define the schema - Purpose: Synthetic record
    let text = r##"{"type":"object","properties":{"email":{"type":"string","default":"a@example.com"},"address":{"type":"object","properties":{"city":{"type":"string"}}},"tags":{"type":"array","items":{"type":"string"}},"visits":{"type":"array","items":{"$ref":"#/$defs/visit"}}},"allOf":[{"properties":{"phone_number":{"type":["string","null"]}}}],"$defs":{"visit":{"type":"object","properties":{"day":{"type":"string"}}}}}"##;
    // Compare the names - Purpose: Full paths in document order
    assert_eq!(names(text, SchemaFormat::JsonSchema), ["email", "address.city", "tags[]", "visits[].day", "phone_number"]);
}

// Mark the next function as a test - Purpose: JSON Schema fails closed too
#[test]
// Define the test - Purpose: Open column sets, remote and circular references are refused
fn json_schema_fails_closed() {
    // Loop over hiding shapes - Purpose: Each must be refused
    for text in [
        // Case of pattern based properties - Purpose: It must be refused
        r#"{"properties":{"a":{}},"patternProperties":{"x":{}}}"#,
        // Case of open additional properties - Purpose: It must be refused
        r#"{"properties":{"a":{}},"additionalProperties":{"type":"string"}}"#,
        // Case of a remote reference - Purpose: It must be refused
        r#"{"properties":{"a":{"$ref":"https://example.com/s.json"}}}"#,
        // Case of a circular reference - Purpose: It must be refused
        r##"{"properties":{"a":{"$ref":"#"}}}"##,
        // Case of a dotted property name - Purpose: It must be refused
        r#"{"properties":{"a.b":{}}}"#,
        // Case of a repeated key - Purpose: It must be refused
        r#"{"properties":{"a":{},"a":{}}}"#,
        // Case of a schema with no properties - Purpose: It must be refused
        r#"{"type":"string"}"#,
        // Case of position based items - Purpose: It must be refused
        r#"{"properties":{"a":{"type":"array","prefixItems":[{}]}}}"#,
        // Case of text that is not JSON - Purpose: It must be refused
        "not json",
    // End of the cases - Purpose: Run the check on each
    ] {
        // Demand refusal - Purpose: No silent skip
        refused(text, SchemaFormat::JsonSchema);
    }
}

// Mark the next function as a test - Purpose: Header lists and name lists
#[test]
// Define the test - Purpose: Data rows are not printed
fn header_lists_are_read_and_data_rows_refused() {
    // Read a header row - Purpose: Only the first record counts
    assert_eq!(names("a,\"b c\",d\n1,2,3\n", SchemaFormat::HeaderRow), ["a", "b c", "d"]);
    // Read a name list - Purpose: Comments and blanks are skipped
    assert_eq!(names("# list\na\n\n b \n", SchemaFormat::NameList), ["a", "b"]);
    // Refuse a data row used as a header - Purpose: The value must not appear in the message
    assert!(!refused("person@example.com,name\n", SchemaFormat::HeaderRow).contains("person"));
    // Refuse duplicates - Purpose: A repeated name is ambiguous
    refused("a,a\n", SchemaFormat::HeaderRow);
    // Refuse numeric headers - Purpose: Numbers look like data
    refused("a,5550100\n", SchemaFormat::HeaderRow);
}

// Define a synthetic rules document - Purpose: Shared by the population tests
const RULES: &str = r#"{"population_rules_version":1,"dimensions":[{"column":"age_band","groups":[{"name":"young","values":["18-29"],"minimum_count":2},{"name":"older","values":["60-99"],"minimum_percent":25}],"maximum_undeclared_percent":10}]}"#;

// Mark the next function as a test - Purpose: Group gates work
#[test]
// Define the test - Purpose: Counts, percentages and undeclared values
fn population_groups_are_judged() {
    // Load the rules - Purpose: Real loader
    let rules = population_rules_load(RULES.as_bytes(), false).unwrap();
    // Judge synthetic rows - Purpose: One young, one older, two undeclared
    let report = population_evaluate(b"identifier,age_band\n1,18-29\n2,60-99\n3,mystery\n4,\n", &rules).unwrap();
    // Check the total - Purpose: Every data row counts
    assert_eq!(report.total_rows, 4);
    // Keep codes and groups - Purpose: Compare
    let found: Vec<(&str, &str)> = report.findings.iter().map(|finding| (finding.code, finding.group.as_str())).collect();
    // Compare - Purpose: Older is exactly 25 percent and passes
    assert_eq!(found, vec![("group_below_minimum_count", "young"), ("undeclared_share_above_maximum", "")]);
}

// Mark the next function as a test - Purpose: Exact percentage edges
#[test]
// Define the test - Purpose: Ten percent of thirty is three and passes
fn population_percent_edges_are_exact() {
    // Load a ten percent rule - Purpose: Floating point would fail here
    let rules = population_rules_load(br#"{"population_rules_version":1,"dimensions":[{"column":"g","groups":[{"name":"a","values":["x"],"minimum_percent":10}]}]}"#, false).unwrap();
    // Build thirty rows with three matches - Purpose: Exactly the minimum
    let data = format!("g\n{}{}", "x\n".repeat(3), "y\n".repeat(27));
    // Expect no finding - Purpose: The edge passes
    assert!(population_evaluate(data.as_bytes(), &rules).unwrap().findings.is_empty());
    // Expect a finding for no rows - Purpose: An empty file never passes
    assert_eq!(population_evaluate(b"g\n", &rules).unwrap().findings[0].code, "no_data_rows");
}

// Mark the next function as a test - Purpose: Bad rules and data are refused without leaks
#[test]
// Define the test - Purpose: Exit two or three
fn population_errors_are_refused() {
    // Refuse broken rules - Purpose: Overlap, no minimum, too many decimals
    for bad in [RULES.replace("60-99", "18-29"), RULES.replace(r#","minimum_count":2"#, ""), RULES.replace(r#""minimum_percent":25"#, r#""minimum_percent":25.00001"#), RULES.replace(r#""minimum_percent":25"#, r#""minimum_percent":101"#)] {
        // Demand failure - Purpose: Configuration error
        assert_eq!(population_rules_load(bad.as_bytes(), false).expect_err("refused").kind, GateErrorKind::Configuration);
    }
    // Load the good rules - Purpose: Test the data errors
    let rules = population_rules_load(RULES.as_bytes(), false).unwrap();
    // Refuse a missing column - Purpose: Configuration error
    assert_eq!(population_evaluate(b"other\n1\n", &rules).err().unwrap().kind, GateErrorKind::Configuration);
    // Refuse a ragged row - Purpose: Unreadable data
    let error = population_evaluate(b"age_band,x\nsecret_value\n", &rules).err().unwrap();
    // Check the kind - Purpose: Exit three
    assert_eq!(error.kind, GateErrorKind::Unreadable);
    // Check no leak - Purpose: The value stays private
    assert!(!error.message.contains("secret_value"));
}

// Mark the next function as a test - Purpose: Cases found while reviewing the reader for silent skips
#[test]
// Define the test - Purpose: A column must never vanish
fn definition_language_never_loses_a_column() {
    // Check columns named like clause words - Purpose: They are columns
    assert_eq!(names("create table t (spatial geometry, fulltext text, exclude boolean)", SchemaFormat::Ddl), ["t.spatial", "t.fulltext", "t.exclude"]);
    // Check real index clauses - Purpose: They add nothing
    assert_eq!(names("create table t (a int, key k (a), fulltext key f (a), spatial index (a), exclude using gist (a with =)); alter table t add index i (a)", SchemaFormat::Ddl), ["t.a"]);
    // Check an angle bracket in a rule - Purpose: The column after it survives
    assert_eq!(names("create table t (map int check (map < 5), ssn text, y int check (y > 1))", SchemaFormat::Ddl), ["t.map", "t.ssn", "t.y"]);
    // Check harmless statements - Purpose: They are still skipped
    assert_eq!(names("create table t (a int); truncate table t; comment on table t is 'x'; alter table t add b int, algorithm=inplace, lock=none", SchemaFormat::Ddl), ["t.a", "t.b"]);
    // Loop over shapes that would hide a column - Purpose: Each must be refused
    for text in [
        // Case of an index word that may be a column - Purpose: It must be refused
        "create table t (key geometry(Point, 4326))",
        // Case of an operator that looks like a comment - Purpose: It must be refused
        "create table t (a int, check (a #>> '{x}' = 'y'), ssn text)",
        // Case of a replace statement - Purpose: It must be refused
        "create table t (a int); replace table u (b int)",
        // Case of a snapshot table - Purpose: It must be refused
        "create table t (a int); create snapshot table u clone t",
        // Case of a table rename statement - Purpose: It must be refused
        "create table t (a int); rename table t to u",
        // Case of a change inside a dollar quoted block - Purpose: It must be refused
        "create table t (a int); do $$ begin alter table t add column b text; end $$",
        // Case of a change inside a quoted block - Purpose: It must be refused
        "create table t (a int); do 'alter table t add column b text'",
        // Case of a backslash before a quote - Purpose: It must be refused
        "create table t (a int comment \"q\\\", b text)",
        // Case of two columns with one path - Purpose: It must be refused
        "create table a.b (c int); create table a (b struct<c int>)",
        // Case of an unpaired type bracket - Purpose: It must be refused
        "create table t (m map<string, int, ssn text)",
        // Case of a select into after a with clause - Purpose: It must be refused
        "create table t (a int); with x as (select 1) select * into u from x",
    // End of the cases - Purpose: Run the check on each
    ] {
        // Demand refusal - Purpose: No silent skip
        refused(text, SchemaFormat::Ddl);
    }
    // Check the conditional branch of JSON Schema - Purpose: Its properties are columns too
    assert_eq!(names(r#"{"properties":{"a":{}},"if":{"properties":{"b":{}}}}"#, SchemaFormat::JsonSchema), ["a", "b"]);
}

// Mark the next function as a test - Purpose: Hive adds columns in the partition clause
#[test]
// Define the test - Purpose: Partition columns are listed
fn partition_clause_columns_are_listed() {
    // Check typed partition columns - Purpose: They are new columns
    assert_eq!(names("create table t (a int) partitioned by (day string, region string comment 'x')", SchemaFormat::Ddl), ["t.a", "t.day", "t.region"]);
    // Check partitioning by existing columns - Purpose: Nothing new
    assert_eq!(names("create table t (a int, b date) partition by range (b); create table u (c int) partitioned by (c)", SchemaFormat::Ddl), ["t.a", "t.b", "u.c"]);
}

// Mark the next function as a test - Purpose: Hostile sizes are refused or handled quickly
#[test]
// Define the test - Purpose: No quadratic stall
fn definition_language_bounds_hostile_sizes() {
    // Note the start - Purpose: Measure the whole test
    let start = std::time::Instant::now();
    // Refuse one table with too many columns - Purpose: Bounded work
    refused(&format!("create table t ({})", (0..20_000).map(|index| format!("c{index} int")).collect::<Vec<_>>().join(",")), SchemaFormat::Ddl);
    // Refuse too many tables - Purpose: Bounded work
    refused(&(0..30_000).map(|index| format!("create table t{index} (a int);")).collect::<String>(), SchemaFormat::Ddl);
    // Read many dollar quoted bodies - Purpose: Each must cost only its own length
    assert_eq!(names(&format!("create table t (a int);{}", "select $$x$$;".repeat(40_000)), SchemaFormat::Ddl), ["t.a"]);
    // Require it to be quick - Purpose: A generous bound for a slow machine
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

// Mark the next function as a test - Purpose: Dynamic statements can change tables out of sight
#[test]
// Define the test - Purpose: Fail closed
fn definition_language_refuses_dynamic_statements() {
    // Refuse a rename procedure - Purpose: The new name would not be listed
    refused("create table t (a int); exec sp_rename 't.a', 'b', 'COLUMN'", SchemaFormat::Ddl);
    // Refuse text that is executed - Purpose: Its content is not read
    refused("create table t (a int); prepare s from 'alter table t add b int'", SchemaFormat::Ddl);
    // Refuse text executed directly - Purpose: Its content is not read
    refused("create table t (a int); execute immediate 'alter table t add b int'", SchemaFormat::Ddl);
}
