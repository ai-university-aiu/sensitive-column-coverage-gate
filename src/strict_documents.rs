// Import the error type - Purpose: Every refusal is a configuration error
use crate::error_model::GateError;
// Import the deserialization traits - Purpose: Watch every JSON object as it is built
use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
// Import the value and map types - Purpose: Both document kinds become the same tree
use serde_json::{Map, Number, Value};
// Import the YAML event parser - Purpose: Build the tree ourselves so repeats and aliases are refused
use yaml_rust2::parser::{Event, Parser};
// Import the scalar style - Purpose: Quoted YAML scalars stay text
use yaml_rust2::scanner::TScalarStyle;

// Set the deepest nesting accepted - Purpose: Stop stack exhaustion from hostile documents
pub const STRICT_DOCUMENTS_DEPTH: usize = 64;

// Define the visitor state - Purpose: Carry the current depth while reading JSON
struct StrictSeed {
    // Hold the depth - Purpose: Compare with the limit
    depth: usize,
}

// Implement the seed trait - Purpose: Let each nested value be read with a deeper seed
impl<'de> DeserializeSeed<'de> for StrictSeed {
    // Name the produced type - Purpose: A JSON value
    type Value = Value;
    // Define deserialization - Purpose: Hand over to the visitor
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        // Visit whatever comes next - Purpose: Any JSON type is allowed
        deserializer.deserialize_any(self)
    }
}

// Implement the visitor - Purpose: Build values and refuse repeated keys
impl<'de> Visitor<'de> for StrictSeed {
    // Name the produced type - Purpose: A JSON value
    type Value = Value;
    // Define the expectation text - Purpose: Required by the trait
    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        // Write the text - Purpose: Plain description
        formatter.write_str("a JSON value")
    }
    // Define booleans - Purpose: Copy the value
    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        // Return it - Purpose: Unchanged
        Ok(Value::Bool(value))
    }
    // Define signed numbers - Purpose: Copy the value
    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        // Return it - Purpose: Unchanged
        Ok(Value::from(value))
    }
    // Define unsigned numbers - Purpose: Copy the value
    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        // Return it - Purpose: Unchanged
        Ok(Value::from(value))
    }
    // Define decimal numbers - Purpose: Copy the value
    fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
        // Return it, or null when not finite - Purpose: JSON has no infinity
        Ok(Number::from_f64(value).map(Value::Number).unwrap_or(Value::Null))
    }
    // Define text - Purpose: Copy the value
    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        // Return it - Purpose: Unchanged
        Ok(Value::String(value.to_string()))
    }
    // Define null - Purpose: Copy the value
    fn visit_unit<E>(self) -> Result<Value, E> {
        // Return null - Purpose: Unchanged
        Ok(Value::Null)
    }
    // Define arrays - Purpose: Read each item with a deeper seed
    fn visit_seq<A: SeqAccess<'de>>(self, mut access: A) -> Result<Value, A::Error> {
        // Conditional block: too deep - Purpose: Refuse hostile nesting
        if self.depth >= STRICT_DOCUMENTS_DEPTH {
            // Return the refusal - Purpose: Fail closed
            return Err(serde::de::Error::custom("the document is nested too deeply"));
        }
        // Start the list - Purpose: Collect items
        let mut items = Vec::new();
        // Loop over the items - Purpose: Read until the array ends
        while let Some(item) = access.next_element_seed(StrictSeed { depth: self.depth + 1 })? {
            // Keep the item - Purpose: Preserve order
            items.push(item);
        }
        // Return the array - Purpose: Done
        Ok(Value::Array(items))
    }
    // Define objects - Purpose: This is where repeated keys are caught
    fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Value, A::Error> {
        // Conditional block: too deep - Purpose: Refuse hostile nesting
        if self.depth >= STRICT_DOCUMENTS_DEPTH {
            // Return the refusal - Purpose: Fail closed
            return Err(serde::de::Error::custom("the document is nested too deeply"));
        }
        // Start the object - Purpose: Collect members in order
        let mut object = Map::new();
        // Loop over the members - Purpose: Read until the object ends
        while let Some(key) = access.next_key::<String>()? {
            // Read the value - Purpose: With a deeper seed
            let value = access.next_value_seed(StrictSeed { depth: self.depth + 1 })?;
            // Conditional block: the key was already there - Purpose: A later entry must not replace an earlier one
            if object.insert(key.clone(), value).is_some() {
                // Return the refusal - Purpose: Name the key
                return Err(serde::de::Error::custom(format!("repeated key {key:?}")));
            }
        }
        // Return the object - Purpose: Done
        Ok(Value::Object(object))
    }
}

// Define a function called strict_documents_parse with bytes and a flag - Purpose: Read JSON or YAML, refusing repeated keys
pub fn strict_documents_parse(bytes: &[u8], is_yaml: bool) -> Result<Value, GateError> {
    // Decode the text - Purpose: Both formats must be UTF-8
    let text = std::str::from_utf8(bytes).map_err(|_| GateError::error_model_unreadable("a document is not UTF-8 text"))?;
    // Drop a byte order mark - Purpose: Some editors add one
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // Conditional block: YAML - Purpose: Use the YAML reader
    if is_yaml {
        // Return the YAML tree - Purpose: Same shape as JSON
        return strict_documents_yaml(text);
    }
    // Create the JSON reader - Purpose: Read from the text
    let mut reader = serde_json::Deserializer::from_str(text);
    // Read the value strictly - Purpose: Messages carry only positions and key names
    let value = StrictSeed { depth: 0 }.deserialize(&mut reader).map_err(|error| GateError::error_model_configuration(format!("invalid JSON: {error}")))?;
    // Require the end of text - Purpose: Trailing content is an error
    reader.end().map_err(|error| GateError::error_model_configuration(format!("invalid JSON: {error}")))?;
    // Return the value - Purpose: Done
    Ok(value)
}

// Define a function called strict_documents_yaml with text - Purpose: Build a tree from YAML events
fn strict_documents_yaml(text: &str) -> Result<Value, GateError> {
    // Create the parser - Purpose: Pull one event at a time
    let mut parser = Parser::new_from_str(text);
    // Skip the stream start - Purpose: It carries nothing
    strict_documents_event(&mut parser)?;
    // Conditional block: an empty stream - Purpose: Refuse an empty document
    if strict_documents_event(&mut parser)? != Event::DocumentStart {
        // Return the refusal - Purpose: Nothing to read
        return Err(GateError::error_model_configuration("the YAML document is empty"));
    }
    // Read the first event of the content - Purpose: Start of the tree
    let first = strict_documents_event(&mut parser)?;
    // Build the tree - Purpose: Recursive descent
    let value = strict_documents_node(&mut parser, first, 0)?;
    // Skip the document end - Purpose: It carries nothing
    strict_documents_event(&mut parser)?;
    // Conditional block: more content follows - Purpose: Only one document is allowed
    if strict_documents_event(&mut parser)? != Event::StreamEnd {
        // Return the refusal - Purpose: A second document could be silently ignored
        return Err(GateError::error_model_configuration("only one YAML document is allowed"));
    }
    // Return the tree - Purpose: Done
    Ok(value)
}

// Define a function called strict_documents_event with a parser - Purpose: Pull the next event or report the line
fn strict_documents_event<T: Iterator<Item = char>>(parser: &mut Parser<T>) -> Result<Event, GateError> {
    // Read the event and keep only it - Purpose: Error text carries the position only
    parser.next_token().map(|(event, _)| event).map_err(|error| GateError::error_model_configuration(format!("invalid YAML at line {}", error.marker().line())))
}

// Define a function called strict_documents_node with a parser, the current event and depth - Purpose: Turn one YAML node into a value
fn strict_documents_node<T: Iterator<Item = char>>(parser: &mut Parser<T>, event: Event, depth: usize) -> Result<Value, GateError> {
    // Conditional block: too deep - Purpose: Refuse hostile nesting
    if depth >= STRICT_DOCUMENTS_DEPTH {
        // Return the refusal - Purpose: Fail closed
        return Err(GateError::error_model_configuration("the document is nested too deeply"));
    }
    // Conditional block: choose by event - Purpose: Scalars, lists and mappings
    match event {
        // Arm for a scalar - Purpose: Give plain scalars their YAML types
        Event::Scalar(text, style, _, _) => Ok(strict_documents_scalar(text, style)),
        // Arm for a sequence - Purpose: Read items until it ends
        Event::SequenceStart(..) => {
            // Start the list - Purpose: Collect items
            let mut items = Vec::new();
            // Loop over events - Purpose: Until the sequence ends
            loop {
                // Read the next event - Purpose: Item or end
                let next = strict_documents_event(parser)?;
                // Conditional block: the end - Purpose: Leave the loop
                if next == Event::SequenceEnd {
                    // Return the array - Purpose: Done
                    return Ok(Value::Array(items));
                }
                // Keep the item - Purpose: Recurse
                items.push(strict_documents_node(parser, next, depth + 1)?);
            }
        }
        // Arm for a mapping - Purpose: Read pairs and refuse repeated keys
        Event::MappingStart(..) => {
            // Start the object - Purpose: Collect members
            let mut object = Map::new();
            // Loop over pairs - Purpose: Until the mapping ends
            loop {
                // Read the key event - Purpose: Key or end
                let next = strict_documents_event(parser)?;
                // Conditional block: the end - Purpose: Leave the loop
                if next == Event::MappingEnd {
                    // Return the object - Purpose: Done
                    return Ok(Value::Object(object));
                }
                // Require a scalar key - Purpose: Complex keys are not used
                let Event::Scalar(key, ..) = next else {
                    // Return the refusal - Purpose: Fail closed
                    return Err(GateError::error_model_configuration("a YAML key must be plain text"));
                };
                // Read the value event - Purpose: Start of the value
                let first = strict_documents_event(parser)?;
                // Build the value - Purpose: Recurse
                let value = strict_documents_node(parser, first, depth + 1)?;
                // Conditional block: repeated key - Purpose: A later entry must not replace an earlier one
                if object.insert(key.clone(), value).is_some() {
                    // Return the refusal - Purpose: Name the key
                    return Err(GateError::error_model_configuration(format!("invalid YAML: repeated key {key:?}")));
                }
            }
        }
        // Arm for anything else - Purpose: Aliases can expand without limit, so they are refused
        _ => Err(GateError::error_model_configuration("YAML aliases are not accepted")),
    }
}

// Define a function called strict_documents_scalar with text and style - Purpose: Apply the simple YAML types
fn strict_documents_scalar(text: String, style: TScalarStyle) -> Value {
    // Conditional block: quoted or block text - Purpose: It is always text
    if style != TScalarStyle::Plain {
        // Return the text - Purpose: Unchanged
        return Value::String(text);
    }
    // Conditional block: match the plain forms - Purpose: Booleans, null and numbers
    match text.as_str() {
        // Arm for true - Purpose: Boolean
        "true" | "True" | "TRUE" => Value::Bool(true),
        // Arm for false - Purpose: Boolean
        "false" | "False" | "FALSE" => Value::Bool(false),
        // Arm for null - Purpose: Empty value
        "null" | "Null" | "NULL" | "~" | "" => Value::Null,
        // Arm for the rest - Purpose: Whole number, then decimal, then text
        _ => text.parse::<i64>().ok().map(Value::from).or_else(|| text.parse::<f64>().ok().and_then(Number::from_f64).map(Value::Number)).unwrap_or(Value::String(text)),
    }
}
