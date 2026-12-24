// Import the definition language reader - Purpose: DDL has its own module
use crate::definition_language::definition_language_read;
// Import the error type - Purpose: Refusals
use crate::error_model::GateError;
// Import the strict JSON reader - Purpose: Repeated keys would hide a column
use crate::strict_documents::strict_documents_parse;
// Import the value type - Purpose: Walk JSON Schema
use serde_json::Value;
// Import the set type - Purpose: Find repeats
use std::collections::BTreeSet;

// Set the most columns accepted - Purpose: Bound memory and time
pub const SCHEMA_READING_MAXIMUM_COLUMNS: usize = 100_000;
// Set the most schema nodes visited - Purpose: Stop reference expansion bombs
const SCHEMA_READING_MAXIMUM_VISITS: usize = 200_000;

// Define how the format is copied and compared - Purpose: Passed by value
#[derive(Debug, Clone, Copy, PartialEq)]
// Define the input formats - Purpose: One reader for each
pub enum SchemaFormat {
    // A JSON Schema document - Purpose: Properties are columns
    JsonSchema,
    // Data definition language text - Purpose: Tables and their columns
    Ddl,
    // The first row of a delimited file - Purpose: Column names only
    HeaderRow,
    // One name per line - Purpose: Simplest list
    NameList,
}

// Define how columns are copied and compared - Purpose: Tests and reports
#[derive(Debug, Clone, PartialEq)]
// Define one column - Purpose: Full path and type word
pub struct SchemaColumn {
    // Hold the full path - Purpose: The key used in the policy map
    pub name: String,
    // Hold the type - Purpose: Shown in the table, never holding values
    pub type_name: String,
}

// Define how the outcome is printed for debugging - Purpose: Tests
#[derive(Debug)]
// Define the reader outcome - Purpose: Columns plus notes
pub struct SchemaOutcome {
    // Hold the columns - Purpose: In document order
    pub columns: Vec<SchemaColumn>,
    // Hold the warnings - Purpose: Things skipped on purpose, said aloud
    pub warnings: Vec<String>,
}

// Define a function called schema_reading_format_for with a location - Purpose: Guess the format from the file ending
pub fn schema_reading_format_for(location: &str) -> Result<SchemaFormat, GateError> {
    // Lower the location - Purpose: Endings are not case sensitive
    let lower = location.to_ascii_lowercase();
    // Take the ending - Purpose: Text after the last dot
    let ending = lower.rsplit_once('.').map(|(_, ending)| ending).unwrap_or("");
    // Conditional block: choose by ending - Purpose: Unknown endings are refused
    match ending {
        // Arm for JSON - Purpose: JSON Schema
        "json" => Ok(SchemaFormat::JsonSchema),
        // Arm for definition files - Purpose: DDL
        "sql" | "ddl" => Ok(SchemaFormat::Ddl),
        // Arm for delimited files - Purpose: Header row
        "csv" | "tsv" => Ok(SchemaFormat::HeaderRow),
        // Arm for name lists - Purpose: One per line
        "txt" | "columns" => Ok(SchemaFormat::NameList),
        // Arm for the rest - Purpose: Ask the user to say
        _ => Err(GateError::error_model_configuration("the schema format cannot be told from the file name; use --schema-format")),
    }
}

// Define a function called schema_reading_read with bytes and a format - Purpose: List the columns of a schema
pub fn schema_reading_read(bytes: &[u8], format: SchemaFormat) -> Result<SchemaOutcome, GateError> {
    // Decode the text - Purpose: Every format is UTF-8
    let text = std::str::from_utf8(bytes).map_err(|_| GateError::error_model_unreadable("the schema is not UTF-8 text"))?;
    // Drop a byte order mark - Purpose: It would become part of the first name
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // Conditional block: choose the reader - Purpose: One for each format
    let outcome = match format {
        // Arm for JSON Schema - Purpose: Walk the tree
        SchemaFormat::JsonSchema => schema_reading_json(bytes)?,
        // Arm for DDL - Purpose: Parse statements
        SchemaFormat::Ddl => definition_language_read(text)?,
        // Arm for header rows - Purpose: First record
        SchemaFormat::HeaderRow => schema_reading_names(schema_reading_header(text)?)?,
        // Arm for name lists - Purpose: Lines
        SchemaFormat::NameList => schema_reading_names(text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).map(String::from).collect())?,
    };
    // Conditional block: nothing was found - Purpose: An empty result must never pass a gate
    if outcome.columns.is_empty() {
        // Return the refusal - Purpose: Fail closed
        return Err(GateError::error_model_configuration("no columns were found in the schema"));
    }
    // Conditional block: far too many - Purpose: Bound the report
    if outcome.columns.len() > SCHEMA_READING_MAXIMUM_COLUMNS {
        // Return the refusal - Purpose: Fail closed
        return Err(GateError::error_model_configuration("the schema has too many columns"));
    }
    // Return the outcome - Purpose: Done
    Ok(outcome)
}

// Define a function called schema_reading_header with text - Purpose: Read only the first record of a delimited file
fn schema_reading_header(text: &str) -> Result<Vec<String>, GateError> {
    // Pick the delimiter from the first line - Purpose: Tabs for tab separated files
    let delimiter = if text.lines().next().unwrap_or("").contains('\t') { b'\t' } else { b',' };
    // Create the reader - Purpose: Treat the first record as plain data
    let mut reader = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(delimiter).from_reader(text.as_bytes());
    // Take the first record - Purpose: Later records are never looked at
    let record = match reader.records().next() {
        // Arm for a record - Purpose: Use it
        Some(record) => record.map_err(|_| GateError::error_model_unreadable("the header row cannot be read"))?,
        // Arm for an empty file - Purpose: No columns
        None => return Ok(Vec::new()),
    };
    // Trim each field - Purpose: Spaces are not part of names
    let names: Vec<String> = record.iter().map(|field| field.trim().to_string()).collect();
    // Loop over the names - Purpose: Refuse rows that look like data
    for (position, name) in names.iter().enumerate() {
        // Conditional block: empty, numeric or holding an at sign - Purpose: Do not print what may be a personal value
        if name.is_empty() || name.contains('@') || name.chars().all(|character| character.is_ascii_digit() || " +-.()/".contains(character)) {
            // Return the refusal without the value - Purpose: Give the position only
            return Err(GateError::error_model_configuration(format!("header field {} is empty or looks like data; the first row must hold column names", position + 1)));
        }
    }
    // Return the names - Purpose: Done
    Ok(names)
}

// Define a function called schema_reading_names with names - Purpose: Turn a plain list into columns
fn schema_reading_names(names: Vec<String>) -> Result<SchemaOutcome, GateError> {
    // Start the seen set - Purpose: Find repeats
    let mut seen = BTreeSet::new();
    // Loop over names - Purpose: Each must be unique
    for name in &names {
        // Conditional block: repeated - Purpose: A repeat is ambiguous
        if !seen.insert(name.as_str()) {
            // Return the refusal - Purpose: Name the column
            return Err(GateError::error_model_configuration(format!("the column {name:?} is listed twice")));
        }
    }
    // Return the columns - Purpose: No types are known
    Ok(SchemaOutcome { columns: names.into_iter().map(|name| SchemaColumn { name, type_name: String::new() }).collect(), warnings: Vec::new() })
}

// Define the walking state - Purpose: Collect leaves while guarding against loops
struct SchemaWalker<'a> {
    // Hold the whole document - Purpose: Resolve local references
    root: &'a Value,
    // Hold the columns - Purpose: In document order
    columns: Vec<SchemaColumn>,
    // Hold the names seen - Purpose: Combinations repeat properties
    seen: BTreeSet<String>,
    // Hold the references being followed - Purpose: Detect circles
    open_references: Vec<String>,
    // Count the visits - Purpose: Stop expansion bombs
    visits: usize,
}

// Define a function called schema_reading_json with bytes - Purpose: Flatten a JSON Schema into columns
fn schema_reading_json(bytes: &[u8]) -> Result<SchemaOutcome, GateError> {
    // Parse strictly - Purpose: Repeated keys are refused
    let root = strict_documents_parse(bytes, false)?;
    // Create the walker - Purpose: Empty state
    let mut walker = SchemaWalker { root: &root, columns: Vec::new(), seen: BTreeSet::new(), open_references: Vec::new(), visits: 0 };
    // Walk from the top - Purpose: The top has no name
    walker.schema_reading_walk(&root, "", 0)?;
    // Return the outcome - Purpose: Done
    Ok(SchemaOutcome { columns: walker.columns, warnings: Vec::new() })
}

// Define the walking methods - Purpose: Recursive descent
impl<'a> SchemaWalker<'a> {
    // Define a function called schema_reading_walk with a node, its path and depth - Purpose: Find the members under a node and report whether any exist
    fn schema_reading_walk(&mut self, node: &'a Value, path: &str, depth: usize) -> Result<bool, GateError> {
        // Count the visit - Purpose: Bound total work
        self.visits += 1;
        // Conditional block: too much work or too deep - Purpose: Fail closed
        if self.visits > SCHEMA_READING_MAXIMUM_VISITS || depth > 64 {
            // Return the refusal - Purpose: Do not guess
            return Err(GateError::error_model_configuration("the schema expands too far"));
        }
        // Take the object - Purpose: A true or false schema has no members
        let Some(object) = node.as_object() else {
            // Report no members - Purpose: Leaf
            return Ok(false);
        };
        // Loop over keywords that open the set of columns - Purpose: They could hide columns
        for keyword in ["patternProperties", "prefixItems", "$dynamicRef", "$recursiveRef"] {
            // Conditional block: present - Purpose: Fail closed
            if object.contains_key(keyword) {
                // Return the refusal - Purpose: Name the keyword
                return Err(GateError::error_model_configuration(format!("the JSON Schema keyword {keyword} is not supported because it can hide columns")));
            }
        }
        // Loop over keywords that may hold a schema - Purpose: A schema there allows unlisted columns
        for keyword in ["additionalProperties", "unevaluatedProperties", "additionalItems", "unevaluatedItems", "contains"] {
            // Conditional block: it is an object schema - Purpose: Booleans are fine
            if object.get(keyword).is_some_and(Value::is_object) {
                // Return the refusal - Purpose: Fail closed
                return Err(GateError::error_model_configuration(format!("a schema under {keyword} is not supported because it can hide columns")));
            }
        }
        // Track whether members were found - Purpose: Decide whether the node is a leaf
        let mut found = false;
        // Conditional block: a reference - Purpose: Follow local ones only
        if let Some(reference) = object.get("$ref") {
            // Require text starting with the local marker - Purpose: Remote files are never fetched
            let Some(text) = reference.as_str().filter(|text| text.starts_with('#')) else {
                // Return the refusal - Purpose: Fail closed
                return Err(GateError::error_model_configuration("only local $ref values are supported"));
            };
            // Conditional block: a circle - Purpose: It would never end
            if self.open_references.iter().any(|open| open == text) {
                // Return the refusal - Purpose: Fail closed
                return Err(GateError::error_model_configuration("the schema refers to itself"));
            }
            // Find the target - Purpose: A JSON pointer into this document
            let target = self.root.pointer(&text[1..]).ok_or_else(|| GateError::error_model_configuration("a $ref points to nothing"))?;
            // Remember the reference - Purpose: For circle detection
            self.open_references.push(text.to_string());
            // Walk the target - Purpose: Its members belong here
            found |= self.schema_reading_walk(target, path, depth + 1)?;
            // Forget the reference - Purpose: Siblings may use it again
            self.open_references.pop();
        }
        // Conditional block: named properties - Purpose: Each is a column or a group
        if let Some(properties) = object.get("properties") {
            // Require an object - Purpose: Anything else is broken
            let properties = properties.as_object().ok_or_else(|| GateError::error_model_configuration("properties must be an object"))?;
            // Loop over the properties - Purpose: Document order
            for (name, child) in properties {
                // Conditional block: an ambiguous name - Purpose: Dots and brackets mark nesting
                if name.is_empty() || name.contains(['.', '[', ']']) {
                    // Return the refusal - Purpose: Two different columns must not share one path
                    return Err(GateError::error_model_configuration(format!("the property name {name:?} is empty or holds a dot or bracket")));
                }
                // Build the path - Purpose: Parent, dot, child
                let child_path = if path.is_empty() { name.clone() } else { format!("{path}.{name}") };
                // Visit the member - Purpose: Recurse or record a leaf
                self.schema_reading_member(child, &child_path, depth + 1)?;
                // Note that members exist - Purpose: This node is a group
                found = true;
            }
        }
        // Conditional block: array items - Purpose: Members of each element
        if let Some(items) = object.get("items") {
            // Conditional block: a list of schemas - Purpose: Position based items could hide columns
            if items.is_array() {
                // Return the refusal - Purpose: Fail closed
                return Err(GateError::error_model_configuration("a list under items is not supported"));
            }
            // Walk the elements with a marked path - Purpose: Members of an array carry brackets
            found |= self.schema_reading_walk(items, &format!("{path}[]"), depth + 1)?;
        }
        // Loop over combining keywords - Purpose: Union of all branches
        for keyword in ["allOf", "anyOf", "oneOf"] {
            // Loop over the branches - Purpose: Each may add members
            for branch in object.get(keyword).and_then(Value::as_array).into_iter().flatten() {
                // Walk the branch - Purpose: Same path
                found |= self.schema_reading_walk(branch, path, depth + 1)?;
            }
        }
        // Loop over conditional keywords - Purpose: They may add members
        for keyword in ["if", "then", "else"] {
            // Conditional block: present - Purpose: Walk it
            if let Some(branch) = object.get(keyword) {
                // Walk the branch - Purpose: Same path
                found |= self.schema_reading_walk(branch, path, depth + 1)?;
            }
        }
        // Loop over dependency keywords - Purpose: They may add members
        for keyword in ["dependentSchemas", "dependencies"] {
            // Loop over the dependent schemas - Purpose: Lists of names are ignored by the walk
            for (_, branch) in object.get(keyword).and_then(Value::as_object).into_iter().flatten() {
                // Walk the branch - Purpose: Same path
                found |= self.schema_reading_walk(branch, path, depth + 1)?;
            }
        }
        // Report whether members exist - Purpose: The caller records a leaf otherwise
        Ok(found)
    }

    // Define a function called schema_reading_member with a node, path and depth - Purpose: Record a property as a group or a leaf
    fn schema_reading_member(&mut self, node: &'a Value, path: &str, depth: usize) -> Result<(), GateError> {
        // Walk into the node - Purpose: Learn whether it has members
        if self.schema_reading_walk(node, path, depth)? {
            // Return early - Purpose: Its members are the columns
            return Ok(());
        }
        // Find the type word - Purpose: Only the type keyword is read, never values
        let type_name = schema_reading_type(node);
        // Choose the leaf path - Purpose: A list of plain values is marked
        let name = if node.get("items").is_some() { format!("{path}[]") } else { path.to_string() };
        // Conditional block: not yet listed - Purpose: Branches repeat names
        if self.seen.insert(name.clone()) {
            // Conditional block: too many - Purpose: Bound memory
            if self.columns.len() >= SCHEMA_READING_MAXIMUM_COLUMNS {
                // Return the refusal - Purpose: Fail closed
                return Err(GateError::error_model_configuration("the schema has too many columns"));
            }
            // Keep the column - Purpose: Done
            self.columns.push(SchemaColumn { name, type_name });
        }
        // Report success - Purpose: Done
        Ok(())
    }
}

// Define a function called schema_reading_type with a node - Purpose: Text of the type keyword
fn schema_reading_type(node: &Value) -> String {
    // Keep only the known JSON type words - Purpose: A hostile type text must not be echoed
    let known = |text: &str| ["string", "number", "integer", "boolean", "object", "array", "null"].contains(&text);
    // Conditional block: one word or a list - Purpose: Both forms are allowed
    match node.get("type") {
        // Arm for one word - Purpose: Use it when known
        Some(Value::String(text)) if known(text) => text.clone(),
        // Arm for a list - Purpose: Join the known words
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).filter(|text| known(text)).collect::<Vec<_>>().join("|"),
        // Arm for the rest - Purpose: Unknown type
        _ => String::new(),
    }
}
