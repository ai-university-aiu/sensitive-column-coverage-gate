// Import the judge for columns - Purpose: check and table
use crate::coverage::coverage_evaluate;
// Import the error types - Purpose: Failures
use crate::error_model::{GateError, GateErrorKind};
// Import the policy loader - Purpose: check and table
use crate::policy_map::policy_map_load;
// Import the population judge - Purpose: population
use crate::population::{population_evaluate, population_rules_load};
// Import the writers - Purpose: Text output
use crate::report_writer::{report_writer_clean, report_writer_coverage_text, report_writer_population_text};
// Import the schema readers - Purpose: check and table
use crate::schema_reading::{schema_reading_format_for, schema_reading_read, SchemaFormat};
// Import the storage boundary - Purpose: All input and output
use crate::storage::Storage;
// Import the argument parser - Purpose: Declarative options
use clap::{Args, Parser, Subcommand, ValueEnum};
// Import serialization - Purpose: JSON output
use serde::Serialize;
// Import the hash - Purpose: Digests of inputs
use sha2::{Digest, Sha256};
// Import the sorted map - Purpose: Named digests in a stable order
use std::collections::BTreeMap;

// Set the schema size limit - Purpose: Sixteen mebibytes
const COMMAND_LINE_SCHEMA_LIMIT: u64 = 16 * 1024 * 1024;
// Set the policy and rules size limit - Purpose: Four mebibytes
const COMMAND_LINE_POLICY_LIMIT: u64 = 4 * 1024 * 1024;
// Set the data size limit - Purpose: Two hundred and fifty six mebibytes
const COMMAND_LINE_DATA_LIMIT: u64 = 256 * 1024 * 1024;

// Derive the parser - Purpose: Read the command line
#[derive(Parser)]
// Set the program details - Purpose: Help and version text
#[command(name = "sensitive_column_coverage_gate", version, about = "Fails a build when a column is unclassified or badly protected")]
// Define the top level - Purpose: One subcommand
struct CommandLine {
    // Mark the field as the subcommand - Purpose: check, table or population
    #[command(subcommand)]
    // Define the field - Purpose: The chosen command
    command: Command,
}

// Derive the subcommands - Purpose: One variant each
#[derive(Subcommand)]
// Define the commands - Purpose: Gate, view and population gate
enum Command {
    /// Fail when a column is unclassified or badly protected
    // Define the gate - Purpose: Exit one on findings
    Check(CoverageArguments),
    /// Print the coverage table without failing
    // Define the view - Purpose: Exit zero
    Table(CoverageArguments),
    /// Fail when a declared population group is covered too little
    // Define the population gate - Purpose: Exit one on findings
    Population {
        /// Comma separated data file with a header row
        // Mark the option - Purpose: Required
        #[arg(long)]
        // Define the field - Purpose: Data location
        data: String,
        /// Population rules in JSON or YAML
        // Mark the option - Purpose: Required
        #[arg(long)]
        // Define the field - Purpose: Rules location
        rules: String,
        // Include the shared options - Purpose: Same as the other commands
        #[command(flatten)]
        // Define the field - Purpose: Format and report
        output: OutputArguments,
    },
}

// Derive the shared coverage options - Purpose: check and table take the same ones
#[derive(Args)]
// Define them - Purpose: Inputs and output
struct CoverageArguments {
    /// Schema file: JSON Schema, DDL, header row or name list
    // Mark the option - Purpose: Required
    #[arg(long)]
    // Define the field - Purpose: Schema location
    schema: String,
    /// Policy map in JSON or YAML
    // Mark the option - Purpose: Required
    #[arg(long)]
    // Define the field - Purpose: Policy location
    policy: String,
    /// Schema format, when the file name does not say
    // Mark the option - Purpose: Optional override
    #[arg(long = "schema-format", value_enum)]
    // Define the field - Purpose: Chosen format
    schema_format: Option<FormatChoice>,
    // Include the shared options - Purpose: Same as population
    #[command(flatten)]
    // Define the field - Purpose: Format and report
    output: OutputArguments,
}

// Derive the output options - Purpose: Every command takes them
#[derive(Args)]
// Define them - Purpose: Format and report location
struct OutputArguments {
    /// What to print
    // Mark the option - Purpose: Text unless asked
    #[arg(long = "output-format", value_enum, default_value = "text")]
    // Define the field - Purpose: Chosen format
    output_format: OutputChoice,
    /// Also write the JSON report here
    // Mark the option - Purpose: Optional
    #[arg(long)]
    // Define the field - Purpose: Report location
    report: Option<String>,
}

// Derive the format choice - Purpose: Command line values
#[derive(Clone, Copy, ValueEnum)]
// Keep underscores in the value names - Purpose: Whole words in snake case
#[value(rename_all = "snake_case")]
// Define the schema formats - Purpose: One per reader
enum FormatChoice {
    // JSON Schema - Purpose: json_schema
    JsonSchema,
    // Definition language - Purpose: ddl
    Ddl,
    // Header row - Purpose: header_row
    HeaderRow,
    // Name list - Purpose: name_list
    NameList,
}

// Derive the output choice - Purpose: Command line values
#[derive(Clone, Copy, PartialEq, ValueEnum)]
// Define the output formats - Purpose: text or json
enum OutputChoice {
    // Plain text - Purpose: For people
    Text,
    // JSON - Purpose: For programs
    Json,
}

// Define what a run produced - Purpose: The program prints and exits with it
pub struct CommandOutcome {
    // Hold the exit code - Purpose: The documented numbers
    pub code: u8,
    // Hold normal output - Purpose: Reports
    pub standard_output: String,
    // Hold error output - Purpose: Messages
    pub standard_error: String,
}

// Derive serialization - Purpose: JSON output
#[derive(Serialize)]
// Define the JSON envelope - Purpose: Same top level shape for every command
struct Envelope<'a, T: Serialize> {
    // Hold the report version - Purpose: Version one
    report_version: u64,
    // Hold the command - Purpose: Which gate ran
    command: &'a str,
    // Hold the verdict - Purpose: passed or failed
    verdict: &'a str,
    // Flatten the digests - Purpose: Each command names its own inputs
    #[serde(flatten)]
    // Define the field - Purpose: Stale file detection
    digests: BTreeMap<&'a str, &'a str>,
    // Flatten the body - Purpose: Columns or groups, findings and warnings
    #[serde(flatten)]
    // Define the field - Purpose: Body
    body: &'a T,
}

// Define a function called command_line_digest with bytes - Purpose: SHA-256 in hexadecimal
pub fn command_line_digest(bytes: &[u8]) -> String {
    // Hash and print each byte as two characters - Purpose: Stable text
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

// Define a function called command_line_is_yaml with a location - Purpose: Choose the document reader by ending
fn command_line_is_yaml(location: &str) -> bool {
    // Lower the location - Purpose: Endings are not case sensitive
    let lower = location.to_ascii_lowercase();
    // Check both endings - Purpose: yaml and yml
    lower.ends_with(".yaml") || lower.ends_with(".yml")
}

// Define a function called command_line_emit with an envelope, text, options and storage - Purpose: Write the report and choose what to print
fn command_line_emit<T: Serialize>(envelope: &Envelope<T>, text: String, output: &OutputArguments, storage: &dyn Storage) -> Result<String, GateError> {
    // Render the JSON with a final newline - Purpose: Same bytes for file and screen
    let json = serde_json::to_string_pretty(envelope).map_err(|_| GateError { kind: GateErrorKind::Internal, message: "the report could not be written as JSON".into() })? + "\n";
    // Conditional block: a report location was given - Purpose: Store the JSON
    if let Some(location) = &output.report {
        // Write it - Purpose: Failure is an unreadable location
        storage.storage_write(location, json.as_bytes())?;
    }
    // Return the chosen form - Purpose: Screen output
    Ok(if output.output_format == OutputChoice::Json { json } else { text })
}

// Define a function called command_line_coverage with options, a name, a gate flag and storage - Purpose: Run check or table
fn command_line_coverage(arguments: &CoverageArguments, command: &str, is_gate: bool, storage: &dyn Storage) -> Result<(u8, String), GateError> {
    // Choose the schema format - Purpose: Stated or guessed, before any read
    let format = match arguments.schema_format {
        // Arm for JSON Schema - Purpose: Stated
        Some(FormatChoice::JsonSchema) => SchemaFormat::JsonSchema,
        // Arm for DDL - Purpose: Stated
        Some(FormatChoice::Ddl) => SchemaFormat::Ddl,
        // Arm for header row - Purpose: Stated
        Some(FormatChoice::HeaderRow) => SchemaFormat::HeaderRow,
        // Arm for name list - Purpose: Stated
        Some(FormatChoice::NameList) => SchemaFormat::NameList,
        // Arm for unstated - Purpose: Guess from the name
        None => schema_reading_format_for(&arguments.schema)?,
    };
    // Read the schema - Purpose: Bounded
    let schema_bytes = storage.storage_read(&arguments.schema, COMMAND_LINE_SCHEMA_LIMIT)?;
    // Read the policy - Purpose: Bounded
    let policy_bytes = storage.storage_read(&arguments.policy, COMMAND_LINE_POLICY_LIMIT)?;
    // Load the policy - Purpose: Configuration errors come first
    let policy = policy_map_load(&policy_bytes, command_line_is_yaml(&arguments.policy))?;
    // Read the columns - Purpose: Fail closed
    let outcome = schema_reading_read(&schema_bytes, format)?;
    // Judge them - Purpose: The core
    let mut report = coverage_evaluate(&outcome.columns, &policy);
    // Put reader warnings first - Purpose: Skipped views are visible
    report.warnings.splice(0..0, outcome.warnings);
    // Compute the digests - Purpose: Printed in both forms
    let (schema_digest, policy_digest) = (command_line_digest(&schema_bytes), command_line_digest(&policy_bytes));
    // Name the verdict - Purpose: Any finding fails
    let verdict = if report.findings.is_empty() { "passed" } else { "failed" };
    // Build the envelope - Purpose: JSON form
    let envelope = Envelope { report_version: 1, command, verdict, digests: BTreeMap::from([("schema_sha256", schema_digest.as_str()), ("policy_sha256", policy_digest.as_str())]), body: &report };
    // Build the text - Purpose: The table command shows every row
    let text = report_writer_coverage_text(&report, &schema_digest, &policy_digest, !is_gate);
    // Choose the exit code - Purpose: Only the gate fails
    let code = u8::from(is_gate && !report.findings.is_empty());
    // Emit and return - Purpose: Done
    Ok((code, command_line_emit(&envelope, text, &arguments.output, storage)?))
}

// Define a function called command_line_population with locations, options and storage - Purpose: Run the population gate
fn command_line_population(data: &str, rules: &str, output: &OutputArguments, storage: &dyn Storage) -> Result<(u8, String), GateError> {
    // Read the rules - Purpose: Bounded
    let rules_bytes = storage.storage_read(rules, COMMAND_LINE_POLICY_LIMIT)?;
    // Load the rules - Purpose: Configuration errors come before reading data
    let loaded = population_rules_load(&rules_bytes, command_line_is_yaml(rules))?;
    // Read the data - Purpose: Bounded
    let data_bytes = storage.storage_read(data, COMMAND_LINE_DATA_LIMIT)?;
    // Judge the data - Purpose: The core
    let report = population_evaluate(&data_bytes, &loaded)?;
    // Compute the digests - Purpose: Printed in both forms
    let (data_digest, rules_digest) = (command_line_digest(&data_bytes), command_line_digest(&rules_bytes));
    // Name the verdict - Purpose: Any finding fails
    let verdict = if report.findings.is_empty() { "passed" } else { "failed" };
    // Build the envelope - Purpose: JSON form
    let envelope = Envelope { report_version: 1, command: "population", verdict, digests: BTreeMap::from([("data_sha256", data_digest.as_str()), ("rules_sha256", rules_digest.as_str())]), body: &report };
    // Build the text - Purpose: For people
    let text = report_writer_population_text(&report, &data_digest, &rules_digest);
    // Choose the exit code - Purpose: One on findings
    let code = u8::from(!report.findings.is_empty());
    // Emit and return - Purpose: Done
    Ok((code, command_line_emit(&envelope, text, output, storage)?))
}

// Define a function called command_line_run with arguments and storage - Purpose: Parse, run and turn errors into exit codes
pub fn command_line_run(arguments: &[String], storage: &dyn Storage) -> CommandOutcome {
    // Parse with a program name in front - Purpose: The parser expects one
    let parsed = CommandLine::try_parse_from(std::iter::once("sensitive_column_coverage_gate".to_string()).chain(arguments.iter().cloned()));
    // Conditional block: parsing result - Purpose: Help and version are not errors
    let command = match parsed {
        // Arm for a command - Purpose: Run it
        Ok(parsed) => parsed.command,
        // Arm for a mistake - Purpose: Exit two and print to the error stream
        Err(error) if error.use_stderr() => return CommandOutcome { code: 2, standard_output: String::new(), standard_error: error.to_string() },
        // Arm for help or version - Purpose: Success
        Err(error) => return CommandOutcome { code: 0, standard_output: error.to_string(), standard_error: String::new() },
    };
    // Conditional block: choose the command - Purpose: One arm each
    let result = match command {
        // Arm for check - Purpose: The gate
        Command::Check(arguments) => command_line_coverage(&arguments, "check", true, storage),
        // Arm for table - Purpose: The view
        Command::Table(arguments) => command_line_coverage(&arguments, "table", false, storage),
        // Arm for population - Purpose: The population gate
        Command::Population { data, rules, output } => command_line_population(&data, &rules, &output, storage),
    };
    // Conditional block: map the result - Purpose: One exit code for each outcome
    match result {
        // Arm for success or finding - Purpose: Print the report
        Ok((code, standard_output)) => CommandOutcome { code, standard_output, standard_error: String::new() },
        // Arm for errors - Purpose: Print the cleaned message
        Err(error) => CommandOutcome { code: error.error_model_exit_code(), standard_output: String::new(), standard_error: format!("error: {}\n", report_writer_clean(&error.message)) },
    }
}
