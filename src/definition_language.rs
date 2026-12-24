// Import the error type - Purpose: Refusals
use crate::error_model::GateError;
// Import the column types - Purpose: Same output as the other readers
use crate::schema_reading::{SchemaColumn, SchemaOutcome, SCHEMA_READING_MAXIMUM_COLUMNS};

// Define how tokens are copied and compared - Purpose: Simple matching
#[derive(Debug, Clone, PartialEq)]
// Define the token kinds - Purpose: Enough to read table statements
enum Token {
    // A bare word or number - Purpose: Keyword or unquoted name
    Word(String),
    // A quoted identifier - Purpose: Case is kept
    Quoted(String),
    // A string literal - Purpose: Its content is dropped so it can never leak
    Text,
    // A single punctuation mark - Purpose: Brackets, commas and dots
    Mark(char),
}

// Define how placed tokens are copied - Purpose: Slicing
#[derive(Debug, Clone)]
// Define one token with its line - Purpose: Error messages give the line only
struct Placed {
    // Hold the token - Purpose: What was read
    token: Token,
    // Hold the line - Purpose: Where it was read
    line: usize,
}

// Set the most tables accepted - Purpose: Bound the work of finding tables
const DEFINITION_LANGUAGE_MAXIMUM_TABLES: usize = 20_000;
// Set the most columns in one table - Purpose: Real databases allow far fewer
const DEFINITION_LANGUAGE_MAXIMUM_TABLE_COLUMNS: usize = 10_000;

// Define one table being built - Purpose: Tables keep their columns in order
struct Table {
    // Hold the table name - Purpose: Prefix of each column
    name: String,
    // Hold the columns as name and type - Purpose: Path inside the table
    columns: Vec<(String, String)>,
}

// Define a function called definition_language_fail with a line and reason - Purpose: One shape for every refusal
fn definition_language_fail(line: usize, reason: &str) -> GateError {
    // Return the error - Purpose: No statement text is copied
    GateError::error_model_configuration(format!("DDL line {line}: {reason}"))
}

// Define a function called definition_language_tokens with text - Purpose: Split the text, dropping comments and string contents
fn definition_language_tokens(text: &str) -> Result<Vec<Placed>, GateError> {
    // Collect the characters - Purpose: Index freely
    let characters: Vec<char> = text.chars().collect();
    // Start the token list - Purpose: Output
    let mut tokens: Vec<Placed> = Vec::new();
    // Start the position and line - Purpose: Walk the text
    let (mut position, mut line) = (0usize, 1usize);
    // Loop over the text - Purpose: One token or comment at a time
    while position < characters.len() {
        // Read the current character - Purpose: Decide what starts here
        let current = characters[position];
        // Peek at the following character - Purpose: Two character openers
        let next = characters.get(position + 1).copied().unwrap_or('\0');
        // Conditional block: blank space - Purpose: Skip and count lines
        if current.is_whitespace() {
            // Count a new line - Purpose: For messages
            line += usize::from(current == '\n');
            // Move on - Purpose: Next character
            position += 1;
        // Otherwise a number sign after other text - Purpose: It may be an operator
        } else if current == '#' && !characters[..position].iter().rev().take_while(|&&character| character != '\n').all(|character| character.is_whitespace()) {
            // Return the refusal - Purpose: In some dialects this mark is an operator, so guessing could hide a column
            return Err(definition_language_fail(line, "a number sign is only accepted as a comment at the start of a line"));
        // Otherwise a comment to the end of the line - Purpose: Dashes or a leading number sign
        } else if current == '-' && next == '-' || current == '#' {
            // Loop to the end of the line - Purpose: Line comment
            while position < characters.len() && characters[position] != '\n' {
                // Move on - Purpose: Skip comment text
                position += 1;
            }
        // Otherwise a block comment - Purpose: Skip it safely
        } else if current == '/' && next == '*' {
            // Remember the start - Purpose: Inspect executable comments
            let start = position;
            // Move past the opener - Purpose: Find the closer
            position += 2;
            // Loop to the closer - Purpose: Block comment
            while position < characters.len() && !(characters[position] == '*' && characters.get(position + 1) == Some(&'/')) {
                // Count a new line - Purpose: For messages
                line += usize::from(characters[position] == '\n');
                // Move on - Purpose: Skip comment text
                position += 1;
            }
            // Conditional block: never closed - Purpose: The rest of the file would be hidden
            if position >= characters.len() {
                // Return the refusal - Purpose: Fail closed
                return Err(definition_language_fail(line, "a comment is never closed"));
            }
            // Conditional block: an executable comment naming a table - Purpose: A database would run it
            if characters.get(start + 2) == Some(&'!') && characters[start..position].iter().collect::<String>().to_ascii_lowercase().contains("table") {
                // Return the refusal - Purpose: Fail closed
                return Err(definition_language_fail(line, "an executable comment about a table is not supported"));
            }
            // Move past the closer - Purpose: Continue
            position += 2;
        // Otherwise a quoted string or name - Purpose: Read to the closing mark
        } else if current == '\'' || current == '"' || current == '`' || current == '[' && definition_language_bracket_name(&tokens, next) {
            // Choose the closing mark - Purpose: Square brackets differ
            let close = if current == '[' { ']' } else { current };
            // Start the content - Purpose: Collect characters
            let mut content = String::new();
            // Move past the opener - Purpose: Read the content
            position += 1;
            // Loop to the closing mark - Purpose: A doubled mark stands for itself
            loop {
                // Conditional block: the file ended - Purpose: The rest would be hidden
                let Some(&character) = characters.get(position) else {
                    // Return the refusal - Purpose: Fail closed
                    return Err(definition_language_fail(line, "a quote is never closed"));
                };
                // Count a new line - Purpose: For messages
                line += usize::from(character == '\n');
                // Conditional block: a backslash pair in a string - Purpose: Keep the pair together
                if current == '\'' && character == '\\' && characters.get(position + 1) == Some(&'\\') {
                    // Move past both - Purpose: The second backslash escapes nothing
                    position += 2;
                    // Continue reading - Purpose: Next character
                    continue;
                }
                // Conditional block: a backslash before a quote - Purpose: Dialects disagree, so it is refused
                if (current == '\'' || current == '"') && character == '\\' && characters.get(position + 1) == Some(&close) {
                    // Return the refusal - Purpose: Guessing could hide a column
                    return Err(definition_language_fail(line, "a backslash before a quote is ambiguous; write the quote twice"));
                }
                // Conditional block: the closing mark - Purpose: Doubled or final
                if character == close {
                    // Conditional block: doubled - Purpose: It is content
                    if characters.get(position + 1) == Some(&close) {
                        // Move past both - Purpose: Keep one
                        position += 2;
                        // Keep the mark - Purpose: Content
                        content.push(close);
                        // Continue reading - Purpose: Next character
                        continue;
                    }
                    // Move past the closer - Purpose: Done
                    position += 1;
                    // Leave the loop - Purpose: Done
                    break;
                }
                // Keep the character - Purpose: Content
                content.push(character);
                // Move on - Purpose: Next character
                position += 1;
            }
            // Keep the token - Purpose: Strings lose their content here
            tokens.push(Placed { token: if current == '\'' { Token::Text } else { Token::Quoted(content) }, line });
        // Otherwise a possible dollar quote - Purpose: Bodies may hold any text
        } else if current == '$' && (next == '$' || next.is_alphabetic() || next == '_') {
            // Find the tag end - Purpose: Dollar quoted bodies
            let end = (position + 1..characters.len()).find(|&index| !(characters[index].is_alphanumeric() || characters[index] == '_'));
            // Conditional block: it is a tag - Purpose: Skip the body
            if let Some(end) = end.filter(|&index| characters[index] == '$') {
                // Take the tag - Purpose: The closer is the same text
                let tag = &characters[position..=end];
                // Find the closer without copying the rest - Purpose: A missing one would hide the rest
                let found = characters[end + 1..].windows(tag.len()).position(|window| window == tag).ok_or_else(|| definition_language_fail(line, "a dollar quote is never closed"))?;
                // Copy only the body - Purpose: Inspect what it mentions
                let body: String = characters[end + 1..end + 1 + found].iter().collect();
                // Conditional block: the body names a table - Purpose: Dynamic statements inside it cannot be followed
                if definition_language_names_table(&body) {
                    // Return the refusal - Purpose: Fail closed
                    return Err(definition_language_fail(line, "a dollar quoted body mentions a table change, which cannot be followed"));
                }
                // Count the lines inside - Purpose: For messages
                line += body.matches('\n').count();
                // Keep a string token - Purpose: Content is dropped
                tokens.push(Placed { token: Token::Text, line });
                // Move past the body - Purpose: Continue
                position = end + 1 + found + tag.len();
            // Otherwise a lone dollar sign - Purpose: Keep it as punctuation
            } else {
                // Keep the mark - Purpose: A lone dollar sign
                tokens.push(Placed { token: Token::Mark(current), line });
                // Move on - Purpose: Next character
                position += 1;
            }
        // Otherwise a word - Purpose: Keyword, name or number
        } else if current.is_alphanumeric() || current == '_' {
            // Remember the start - Purpose: Cut the word
            let start = position;
            // Loop over word characters - Purpose: Letters, digits and name marks
            while position < characters.len() && (characters[position].is_alphanumeric() || "_$@".contains(characters[position])) {
                // Move on - Purpose: Grow the word
                position += 1;
            }
            // Keep the word - Purpose: Keyword or name
            tokens.push(Placed { token: Token::Word(characters[start..position].iter().collect()), line });
        // Otherwise punctuation - Purpose: One mark per token
        } else {
            // Keep the mark - Purpose: Punctuation
            tokens.push(Placed { token: Token::Mark(current), line });
            // Move on - Purpose: Next character
            position += 1;
        }
    }
    // Return the tokens - Purpose: Done
    Ok(tokens)
}

// Define a function called definition_language_bracket_name with tokens and the next character - Purpose: Tell a bracketed name from an array mark
fn definition_language_bracket_name(tokens: &[Placed], next: char) -> bool {
    // Array sizes and empty brackets are not names - Purpose: int[] and int[3]
    !next.is_ascii_digit() && next != ']' && !definition_language_is(tokens.last(), "array")
}

// Define a function called definition_language_split with tokens, a separator and an angle flag - Purpose: Cut a list at separators outside brackets, or nothing when type brackets do not pair up
fn definition_language_split(tokens: &[Placed], separator: char, angles: bool) -> Option<Vec<&[Placed]>> {
    // Start the parts - Purpose: Output
    let mut parts = Vec::new();
    // Track depths and start - Purpose: Only separators outside every bracket cut
    let (mut depth, mut angle, mut start) = (0i64, 0i64, 0usize);
    // Loop over tokens - Purpose: Find the cuts
    for (index, placed) in tokens.iter().enumerate() {
        // Conditional block: look at punctuation - Purpose: Brackets change depth
        match placed.token {
            // Arm for openers - Purpose: Go deeper
            Token::Mark('(') => depth += 1,
            // Arm for closers - Purpose: Come back
            Token::Mark(')') => depth -= 1,
            // Arm for angle openers - Purpose: Only type brackets outside round brackets
            Token::Mark('<') if angles && depth == 0 && (angle > 0 || definition_language_opens_angle(tokens, index)) => angle += 1,
            // Arm for angle closers - Purpose: Only when an angle is open
            Token::Mark('>') if depth == 0 && angle > 0 => angle -= 1,
            // Arm for the separator - Purpose: Cut here
            Token::Mark(mark) if mark == separator && depth == 0 && angle == 0 => {
                // Keep the part - Purpose: Without the separator
                parts.push(&tokens[start..index]);
                // Start the next part - Purpose: After the separator
                start = index + 1;
            }
            // Arm for the rest - Purpose: Nothing to do
            _ => {}
        }
    }
    // Conditional block: an unpaired type bracket - Purpose: It would swallow later columns
    if angle != 0 {
        // Report the failure - Purpose: The caller refuses the file
        return None;
    }
    // Keep the last part - Purpose: Text after the final separator
    parts.push(&tokens[start..]);
    // Return the parts without empty ones - Purpose: Trailing separators are harmless
    Some(parts.into_iter().filter(|part| !part.is_empty()).collect())
}

// Define a function called definition_language_list with tokens - Purpose: Cut a column list at commas or refuse it
fn definition_language_list(tokens: &[Placed]) -> Result<Vec<&[Placed]>, GateError> {
    // Cut the list - Purpose: Unpaired type brackets are refused
    definition_language_split(tokens, ',', true).ok_or_else(|| definition_language_fail(tokens.first().map(|placed| placed.line).unwrap_or(1), "type brackets do not pair up"))
}

// Define a function called definition_language_names_table with text - Purpose: Spot a table change written inside quoted text
fn definition_language_names_table(text: &str) -> bool {
    // Collapse the spacing - Purpose: Line breaks do not matter
    let flat = text.to_ascii_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    // Look for the statement openings - Purpose: Creation or change of a table
    flat.contains("create table") || flat.contains("alter table")
}

// Define a function called definition_language_opens_angle with tokens and a position - Purpose: Tell a type bracket from a less than sign
fn definition_language_opens_angle(tokens: &[Placed], index: usize) -> bool {
    // Check the word before - Purpose: Only container types take angle brackets
    index > 0 && ["struct", "array", "map"].iter().any(|word| definition_language_is(tokens.get(index - 1), word))
}

// Define a function called definition_language_is with a token and a word - Purpose: Compare a keyword without case
fn definition_language_is(placed: Option<&Placed>, word: &str) -> bool {
    // Check the word - Purpose: Quoted names are never keywords
    matches!(placed, Some(Placed { token: Token::Word(text), .. }) if text.eq_ignore_ascii_case(word))
}

// Define a function called definition_language_any with a token and words - Purpose: Compare against several keywords
fn definition_language_any(placed: Option<&Placed>, words: &[&str]) -> bool {
    // Check each word - Purpose: One match is enough
    words.iter().any(|word| definition_language_is(placed, word))
}

// Define a function called definition_language_mark with a token and a mark - Purpose: Compare punctuation
fn definition_language_mark(placed: Option<&Placed>, mark: char) -> bool {
    // Check the mark - Purpose: Exact match
    matches!(placed, Some(Placed { token: Token::Mark(found), .. }) if *found == mark)
}

// Define a function called definition_language_skip with tokens, a position and words - Purpose: Step over an optional phrase
fn definition_language_skip(tokens: &[Placed], position: &mut usize, words: &[&str]) -> bool {
    // Check every word of the phrase - Purpose: All must follow in order
    let matched = words.iter().enumerate().all(|(offset, word)| definition_language_is(tokens.get(*position + offset), word));
    // Conditional block: matched - Purpose: Move past the phrase
    if matched {
        // Move on - Purpose: Past the words
        *position += words.len();
    }
    // Report the result - Purpose: Callers branch on it
    matched
}

// Define a function called definition_language_identifier with a token - Purpose: Read one name part
fn definition_language_identifier(placed: Option<&Placed>) -> Option<String> {
    // Conditional block: choose by token - Purpose: Unquoted names are lowered, quoted names keep case
    match placed.map(|placed| &placed.token) {
        // Arm for bare words - Purpose: Fold case as databases do
        Some(Token::Word(text)) => Some(text.to_lowercase()),
        // Arm for quoted names - Purpose: Keep as written
        Some(Token::Quoted(text)) => Some(text.clone()),
        // Arm for the rest - Purpose: Not a name
        _ => None,
    }
}

// Define a function called definition_language_name with tokens and a position - Purpose: Read a possibly dotted table or column name
fn definition_language_name(tokens: &[Placed], position: &mut usize, line: usize) -> Result<String, GateError> {
    // Start the parts - Purpose: Schema, table and so on
    let mut parts = Vec::new();
    // Loop over dotted parts - Purpose: Read until no dot follows
    loop {
        // Read one part - Purpose: A name is required
        let part = definition_language_identifier(tokens.get(*position)).ok_or_else(|| definition_language_fail(line, "a name was expected"))?;
        // Conditional block: an ambiguous name - Purpose: Brackets mark arrays
        if part.is_empty() || part.contains(['[', ']']) {
            // Return the refusal - Purpose: Fail closed
            return Err(definition_language_fail(line, "a name is empty or holds a bracket"));
        }
        // Keep the part - Purpose: Grow the name
        parts.push(part);
        // Move on - Purpose: Past the part
        *position += 1;
        // Conditional block: no dot follows - Purpose: The name is complete
        if !definition_language_mark(tokens.get(*position), '.') {
            // Return the joined name - Purpose: Done
            return Ok(parts.join("."));
        }
        // Move past the dot - Purpose: Read the next part
        *position += 1;
    }
}

// Define a function called definition_language_type with tokens - Purpose: Print a type without any value
fn definition_language_type(tokens: &[Placed]) -> String {
    // Take the type word - Purpose: The first word names the type
    let Some(Placed { token: Token::Word(word), .. }) = tokens.first() else {
        // Return nothing - Purpose: A column may have no type
        return String::new();
    };
    // Start the printed type - Purpose: Lowercase
    let mut printed = word.to_lowercase();
    // Conditional block: a size follows - Purpose: Keep it only when every argument is a number
    if definition_language_mark(tokens.get(1), '(') {
        // Find the closing bracket - Purpose: Bound the arguments
        if let Some(close) = tokens.iter().position(|placed| placed.token == Token::Mark(')')) {
            // Collect the arguments - Purpose: Numbers and commas only
            let arguments: Option<String> = tokens[2..close].iter().map(|placed| match &placed.token {
                // Arm for short numbers - Purpose: Sizes are safe
                Token::Word(text) if text.len() <= 6 && text.chars().all(|character| character.is_ascii_digit()) => Some(text.clone()),
                // Arm for commas - Purpose: Separators are safe
                Token::Mark(',') => Some(",".to_string()),
                // Arm for the rest - Purpose: Anything else may be a value
                _ => None,
            // Gather the parts into one text, or nothing - Purpose: Any unsafe argument drops the size
            }).collect();
            // Conditional block: all safe - Purpose: Add them
            if let Some(arguments) = arguments {
                // Append the size - Purpose: Such as varchar(10)
                printed.push_str(&format!("({arguments})"));
            }
        }
    }
    // Return the type - Purpose: Done
    printed
}

// Define a function called definition_language_column with tokens, a prefix, depth and output - Purpose: Read one column, flattening nested fields
fn definition_language_column(tokens: &[Placed], prefix: &str, depth: usize, output: &mut Vec<(String, String)>) -> Result<(), GateError> {
    // Note the line - Purpose: For messages
    let line = tokens.first().map(|placed| placed.line).unwrap_or(1);
    // Read the column name - Purpose: It comes first
    let name = definition_language_identifier(tokens.first()).ok_or_else(|| definition_language_fail(line, "a column name was expected"))?;
    // Conditional block: an ambiguous name or too deep - Purpose: Two columns must not share one path
    if name.is_empty() || name.contains(['.', '[', ']']) || depth > 32 {
        // Return the refusal - Purpose: Fail closed
        return Err(definition_language_fail(line, "a column name is empty, holds a dot or bracket, or nests too deeply"));
    }
    // Build the path - Purpose: Parent, dot, child
    let path = format!("{prefix}{name}");
    // Skip a colon after the name - Purpose: Spark writes name colon type
    let start = if definition_language_mark(tokens.get(1), ':') { 2 } else { 1 };
    // Take the type tokens - Purpose: Everything after the name
    let rest = tokens.get(start..).unwrap_or(&[]);
    // Track array wrappers - Purpose: ARRAY of STRUCT is listed with []
    let (mut inner, mut marks) = (rest, String::new());
    // Loop over array openers - Purpose: Unwrap arrays
    while definition_language_is(inner.first(), "array") && definition_language_mark(inner.get(1), '<') {
        // Step inside - Purpose: Past the opener
        inner = &inner[2..];
        // Mark the array - Purpose: Part of the path
        marks.push_str("[]");
    }
    // Conditional block: a structure type - Purpose: Its fields are columns
    if definition_language_is(inner.first(), "struct") && definition_language_mark(inner.get(1), '<') {
        // Track the depth - Purpose: Find the matching closer
        let mut open = 0i64;
        // Find the closer - Purpose: Matching angle bracket
        let close = inner.iter().position(|placed| {
            // Count openers and closers - Purpose: Zero means matched
            open += match placed.token { Token::Mark('<') => 1, Token::Mark('>') => -1, _ => 0 };
            // Report the match - Purpose: Only on a closer
            open == 0 && placed.token == Token::Mark('>')
        // Refuse when no closer exists - Purpose: Fail closed
        }).ok_or_else(|| definition_language_fail(line, "a structure type is never closed"))?;
        // Loop over the fields - Purpose: Each is a column
        for field in definition_language_list(&inner[2..close])? {
            // Read the field - Purpose: Recurse with the longer prefix
            definition_language_column(field, &format!("{path}{marks}."), depth + 1, output)?;
        }
    // Otherwise a plain type - Purpose: The column is a leaf
    } else {
        // Keep the column - Purpose: A plain leaf
        output.push((path, definition_language_type(rest)));
    }
    // Report success - Purpose: Done
    Ok(())
}

// Define a function called definition_language_element with tokens, known columns and output - Purpose: Tell a column from a table rule
fn definition_language_element(element: &[Placed], known: &[(String, String)], output: &mut Vec<(String, String)>) -> Result<(), GateError> {
    // Note the line - Purpose: For messages
    let line = element.first().map(|placed| placed.line).unwrap_or(1);
    // Conditional block: a reserved table rule - Purpose: These words cannot be unquoted column names
    if definition_language_any(element.first(), &["constraint", "primary", "foreign", "unique", "check"]) || definition_language_is(element.first(), "period") && definition_language_is(element.get(1), "for") {
        // Skip it - Purpose: It adds no column
        return Ok(());
    }
    // Conditional block: an unreserved rule word - Purpose: Skip only when the next word shows it is a rule
    if definition_language_any(element.first(), &["exclude", "fulltext", "spatial"]) && (definition_language_any(element.get(1), &["using", "key", "index"]) || definition_language_mark(element.get(1), '(')) {
        // Skip it - Purpose: It adds no column
        return Ok(());
    }
    // Conditional block: copying another table - Purpose: Its columns are unknown here
    if definition_language_is(element.first(), "like") {
        // Return the refusal - Purpose: Fail closed
        return Err(definition_language_fail(line, "LIKE copies columns that this file does not list"));
    }
    // Conditional block: an index clause - Purpose: A column may also be called key or index
    if definition_language_any(element.first(), &["key", "index"]) {
        // Conditional block: a bracket right after the word - Purpose: No type word, so it is a clause
        if definition_language_mark(element.get(1), '(') {
            // Skip it - Purpose: It adds no column
            return Ok(());
        }
        // Read the first word inside a later bracket - Purpose: Either an indexed column or a type argument
        let inside = if definition_language_mark(element.get(2), '(') { definition_language_identifier(element.get(3)) } else { None };
        // Conditional block: it names a column already listed - Purpose: A real index clause
        if let Some(inside) = inside {
            // Conditional block: compare with the known columns - Purpose: Without regard to case
            if known.iter().chain(output.iter()).any(|column| column.0.eq_ignore_ascii_case(&inside)) {
                // Skip it - Purpose: It adds no column
                return Ok(());
            }
            // Conditional block: not a size either - Purpose: Guessing could hide a column
            if !inside.starts_with(|character: char| character.is_ascii_digit()) && inside != "max" {
                // Return the refusal - Purpose: Fail closed
                return Err(definition_language_fail(line, "this KEY or INDEX line may be a column; quote the column name or index only listed columns"));
            }
        }
    }
    // Read the column - Purpose: Everything else is a column
    definition_language_column(element, "", 0, output)
}

// Define a function called definition_language_no_hidden with tokens - Purpose: Stop when a skipped part holds a table statement
fn definition_language_no_hidden(tokens: &[Placed]) -> Result<(), GateError> {
    // Loop over the words - Purpose: Look for a second statement
    for index in 0..tokens.len() {
        // Conditional block: a statement opener - Purpose: CREATE or ALTER
        if definition_language_any(tokens.get(index), &["create", "alter"]) {
            // Step past modifiers - Purpose: CREATE OR REPLACE TEMPORARY TABLE is also a table
            let mut next = index + 1;
            // Loop over modifiers - Purpose: Find the object kind
            while definition_language_any(tokens.get(next), &["or", "replace", "global", "local", "temp", "temporary", "unlogged", "external", "transient", "foreign", "iceberg", "dynamic", "hybrid"]) {
                // Move on - Purpose: Past the modifier
                next += 1;
            }
            // Conditional block: it names a table - Purpose: It would be silently skipped
            if definition_language_is(tokens.get(next), "table") {
                // Return the refusal - Purpose: Fail closed
                return Err(definition_language_fail(tokens[index].line, "a table statement is hidden inside another statement; separate statements with semicolons"));
            }
        }
    }
    // Report success - Purpose: Nothing hidden
    Ok(())
}

// Define a function called definition_language_find with tables and a name - Purpose: Find a table or create it
fn definition_language_find<'a>(tables: &'a mut Vec<Table>, name: &str) -> &'a mut Table {
    // Find the position - Purpose: Exact name
    let position = tables.iter().position(|table| table.name == name).unwrap_or_else(|| {
        // Add a new table - Purpose: An altered table may be defined elsewhere
        tables.push(Table { name: name.to_string(), columns: Vec::new() });
        // Return its position - Purpose: Last one
        tables.len() - 1
    });
    // Return the table - Purpose: Ready to change
    &mut tables[position]
}

// Define a function called definition_language_add with a table and new columns - Purpose: Merge columns without repeats
fn definition_language_add(table: &mut Table, columns: Vec<(String, String)>) -> Result<(), GateError> {
    // Conditional block: too many columns - Purpose: Bound the work before comparing
    if table.columns.len() + columns.len() > DEFINITION_LANGUAGE_MAXIMUM_TABLE_COLUMNS {
        // Return the refusal - Purpose: Fail closed
        return Err(GateError::error_model_configuration("a table has too many columns"));
    }
    // Loop over the new columns - Purpose: Check each
    for column in columns {
        // Conditional block: not yet present - Purpose: A repeated definition adds only new names
        if !table.columns.iter().any(|existing| existing.0 == column.0) {
            // Keep the column - Purpose: Every name is judged
            table.columns.push(column);
        }
    }
    // Report success - Purpose: Done
    Ok(())
}

// Define a function called definition_language_create with a statement, tables and warnings - Purpose: Read a CREATE statement
fn definition_language_create(statement: &[Placed], tables: &mut Vec<Table>, warnings: &mut Vec<String>) -> Result<(), GateError> {
    // Note the line - Purpose: For messages
    let line = statement[0].line;
    // Start after the CREATE word - Purpose: Modifiers come next
    let mut position = 1;
    // Loop over modifiers - Purpose: Step to the object kind
    while definition_language_any(statement.get(position), &["or", "replace", "global", "local", "temp", "temporary", "unlogged", "external", "transient", "volatile", "foreign", "iceberg", "dynamic", "hybrid", "materialized", "secure", "recursive"]) {
        // Move on - Purpose: Past the modifier
        position += 1;
    }
    // Conditional block: a view - Purpose: Its columns come from a query
    if definition_language_is(statement.get(position), "view") {
        // Record a warning - Purpose: Never skip silently
        warnings.push(format!("a view at DDL line {line} was not checked"));
        // Check for a hidden statement - Purpose: Fail closed
        return definition_language_no_hidden(&statement[1..]);
    }
    // Conditional block: not a table - Purpose: Indexes, functions and grants add no column
    if !definition_language_is(statement.get(position), "table") {
        // Conditional block: an unknown kind that mentions a table - Purpose: Snapshot and managed tables must not be skipped
        if !definition_language_any(statement.get(position), &["index", "unique", "function", "procedure", "trigger", "sequence"]) && statement.iter().take(6).any(|placed| definition_language_is(Some(placed), "table")) {
            // Return the refusal - Purpose: Fail closed
            return Err(definition_language_fail(line, "this kind of table creation is not supported"));
        }
        // Check for a hidden statement - Purpose: Fail closed
        return definition_language_no_hidden(&statement[1..]);
    }
    // Move past TABLE - Purpose: The name follows
    position += 1;
    // Step over IF NOT EXISTS - Purpose: Optional
    definition_language_skip(statement, &mut position, &["if", "not", "exists"]);
    // Read the table name - Purpose: Prefix of the columns
    let name = definition_language_name(statement, &mut position, line)?;
    // Require the column list - Purpose: Other forms take columns from elsewhere
    if !definition_language_mark(statement.get(position), '(') {
        // Return the refusal - Purpose: Fail closed
        return Err(definition_language_fail(line, "only CREATE TABLE with a column list is supported"));
    }
    // Track the depth - Purpose: Find the matching bracket
    let mut depth = 0i64;
    // Find the closing bracket - Purpose: End of the column list
    let close = statement.iter().enumerate().skip(position).find(|(_, placed)| {
        // Count brackets - Purpose: Zero means matched
        depth += match placed.token { Token::Mark('(') => 1, Token::Mark(')') => -1, _ => 0 };
        // Report the match - Purpose: Depth returned to zero
        depth == 0
    // Keep the position of the closer, or refuse - Purpose: Fail closed
    }).map(|(index, _)| index).ok_or_else(|| definition_language_fail(line, "a bracket is never closed"))?;
    // Take what follows the list - Purpose: Table options
    let tail = &statement[close + 1..];
    // Check for a hidden statement - Purpose: Fail closed
    definition_language_no_hidden(tail)?;
    // Conditional block: inherited or queried columns - Purpose: They are not listed here
    if tail.iter().any(|placed| definition_language_any(Some(placed), &["inherits", "select"])) {
        // Return the refusal - Purpose: Fail closed
        return Err(definition_language_fail(line, "INHERITS and AS SELECT add columns that this file does not list"));
    }
    // Start the columns - Purpose: Collect
    let mut columns = Vec::new();
    // Loop over the elements - Purpose: Columns and table rules
    for element in definition_language_list(&statement[position + 1..close])? {
        // Read the element - Purpose: Add its columns
        definition_language_element(element, &[], &mut columns)?;
    }
    // Loop over the tail words - Purpose: Some dialects declare further columns in the partition clause
    for index in 0..tail.len() {
        // Conditional block: the clause opens here - Purpose: PARTITIONED BY and a bracket
        if definition_language_is(tail.get(index), "partitioned") && definition_language_is(tail.get(index + 1), "by") && definition_language_mark(tail.get(index + 2), '(') {
            // Find the closing bracket - Purpose: The last closer of the clause
            let mut depth = 0i64;
            // Locate it - Purpose: Matching bracket
            let end = tail.iter().enumerate().skip(index + 2).find(|(_, placed)| {
                // Count brackets - Purpose: Zero means matched
                depth += match placed.token { Token::Mark('(') => 1, Token::Mark(')') => -1, _ => 0 };
                // Report the match - Purpose: Depth returned to zero
                depth == 0
            // Keep the position of the closer, or refuse - Purpose: Fail closed
            }).map(|(end, _)| end).ok_or_else(|| definition_language_fail(line, "a bracket is never closed"))?;
            // Loop over the entries - Purpose: A typed entry is a new column
            for entry in definition_language_list(&tail[index + 3..end])? {
                // Conditional block: a name followed by a type word - Purpose: A plain name repeats a listed column
                if matches!(entry.get(1), Some(Placed { token: Token::Word(_), .. })) {
                    // Read the column - Purpose: Judged like the rest
                    definition_language_column(entry, "", 0, &mut columns)?;
                }
            }
        }
    }
    // Merge into the table - Purpose: New or existing
    definition_language_add(definition_language_find(tables, &name), columns)?;
    // Report success - Purpose: Done
    Ok(())
}

// Define a function called definition_language_rename with a table and two names - Purpose: Rename a column and its nested fields
fn definition_language_rename(table: &mut Table, old: &str, new: &str) {
    // Loop over the columns - Purpose: Find the old name and its children
    for column in &mut table.columns {
        // Conditional block: the column or a child - Purpose: Swap the leading part
        if let Some(rest) = column.0.strip_prefix(old).filter(|rest| rest.is_empty() || rest.starts_with('.') || rest.starts_with("[]")) {
            // Set the new path - Purpose: Same children under the new name
            column.0 = format!("{new}{rest}");
        }
    }
}

// Define a function called definition_language_alter with a statement and tables - Purpose: Follow ALTER TABLE changes
fn definition_language_alter(statement: &[Placed], tables: &mut Vec<Table>) -> Result<(), GateError> {
    // Note the line - Purpose: For messages
    let line = statement[0].line;
    // Start after ALTER TABLE - Purpose: Options come next
    let mut position = 2;
    // Step over IF EXISTS - Purpose: Optional
    definition_language_skip(statement, &mut position, &["if", "exists"]);
    // Step over ONLY - Purpose: Optional
    definition_language_skip(statement, &mut position, &["only"]);
    // Read the table name - Purpose: Which table changes
    let mut name = definition_language_name(statement, &mut position, line)?;
    // Check for a hidden statement - Purpose: Fail closed
    definition_language_no_hidden(&statement[position..])?;
    // Track whether the last action added columns - Purpose: A list may continue with more columns
    let mut adding = false;
    // Loop over the actions - Purpose: Separated by commas
    for action in definition_language_list(&statement[position..])? {
        // Start inside the action - Purpose: Read its words
        let mut at = 0;
        // Collect any new columns - Purpose: Merged at the end of the action
        let mut columns = Vec::new();
        // Conditional block: adding - Purpose: New columns or rules
        if definition_language_skip(action, &mut at, &["add"]) {
            // Step over COLUMN - Purpose: Optional
            let said_column = definition_language_skip(action, &mut at, &["column"]) || definition_language_skip(action, &mut at, &["columns"]);
            // Step over IF NOT EXISTS - Purpose: Optional
            definition_language_skip(action, &mut at, &["if", "not", "exists"]);
            // Conditional block: a bracketed list - Purpose: Some dialects add several at once
            if definition_language_mark(action.get(at), '(') {
                // Require the closing bracket at the end - Purpose: Anything else is not understood
                if !definition_language_mark(action.last(), ')') {
                    // Return the refusal - Purpose: Fail closed
                    return Err(definition_language_fail(line, "an ADD list is followed by text that is not supported"));
                }
                // Loop over the listed elements - Purpose: Each is a column or rule
                for element in definition_language_list(&action[at + 1..action.len() - 1])? {
                    // Read the element - Purpose: Add its columns
                    definition_language_element(element, &definition_language_find(tables, &name).columns, &mut columns)?;
                }
            // Otherwise the word COLUMN was given - Purpose: A column follows
            } else if said_column {
                // Read the column - Purpose: The word COLUMN leaves no doubt
                definition_language_column(&action[at..], "", 0, &mut columns)?;
            // Otherwise no COLUMN word - Purpose: It may be a table rule
            } else {
                // Read a column or rule - Purpose: ADD CONSTRAINT adds no column
                definition_language_element(&action[at..], &definition_language_find(tables, &name).columns, &mut columns)?;
            }
            // Remember the kind - Purpose: A bare item may follow
            adding = true;
        // Otherwise a drop action - Purpose: Columns may go
        } else if definition_language_skip(action, &mut at, &["drop"]) {
            // Step over COLUMN - Purpose: Optional
            let said_column = definition_language_skip(action, &mut at, &["column"]);
            // Step over IF EXISTS - Purpose: Optional
            definition_language_skip(action, &mut at, &["if", "exists"]);
            // Conditional block: a column drop - Purpose: Other drops change no column
            if said_column || !definition_language_any(action.get(at), &["constraint", "primary", "foreign", "unique", "check", "index", "key", "partition", "default"]) {
                // Read the column name - Purpose: Which column goes
                let column = definition_language_name(action, &mut at, line)?;
                // Remove it and its nested fields - Purpose: It no longer exists
                definition_language_find(tables, &name).columns.retain(|existing| existing.0 != column && !existing.0.starts_with(&format!("{column}.")) && !existing.0.starts_with(&format!("{column}[]")));
            }
            // Leave adding mode - Purpose: Another kind of action
            adding = false;
        // Otherwise a rename action - Purpose: Names may change
        } else if definition_language_skip(action, &mut at, &["rename"]) {
            // Conditional block: renaming the table - Purpose: Columns move to the new name
            if definition_language_skip(action, &mut at, &["to"]) || definition_language_skip(action, &mut at, &["as"]) {
                // Read the new table name - Purpose: Replace the old one
                let mut new_name = definition_language_name(action, &mut at, line)?;
                // Conditional block: the new name has no schema - Purpose: The table stays in its schema
                if let Some((schema, _)) = name.rsplit_once('.').filter(|_| !new_name.contains('.')) {
                    // Add the schema - Purpose: Keep the full path
                    new_name = format!("{schema}.{new_name}");
                }
                // Rename the table - Purpose: Keep its columns
                definition_language_find(tables, &name).name = new_name.clone();
                // Use the new name - Purpose: Later actions refer to it
                name = new_name;
            // Otherwise a column rename - Purpose: Constraint and index renames change no column
            } else if !definition_language_any(action.get(at), &["constraint", "index", "key"]) {
                // Step over COLUMN - Purpose: Optional
                definition_language_skip(action, &mut at, &["column"]);
                // Read the old name - Purpose: Which column
                let old = definition_language_name(action, &mut at, line)?;
                // Require TO - Purpose: The new name follows
                if !definition_language_skip(action, &mut at, &["to"]) {
                    // Return the refusal - Purpose: Fail closed
                    return Err(definition_language_fail(line, "RENAME needs TO"));
                }
                // Read the new name - Purpose: It must be declared again
                let new = definition_language_name(action, &mut at, line)?;
                // Rename the column - Purpose: The new name is judged
                definition_language_rename(definition_language_find(tables, &name), &old, &new);
            }
            // Leave adding mode - Purpose: Another kind of action
            adding = false;
        // Otherwise a change action - Purpose: It renames a column
        } else if definition_language_skip(action, &mut at, &["change"]) {
            // Step over COLUMN - Purpose: Optional
            definition_language_skip(action, &mut at, &["column"]);
            // Read the old name - Purpose: Which column
            let old = definition_language_name(action, &mut at, line)?;
            // Read the new name - Purpose: It must be declared again
            let new = definition_language_identifier(action.get(at)).ok_or_else(|| definition_language_fail(line, "CHANGE needs a new name"))?;
            // Rename the column - Purpose: The new name is judged
            definition_language_rename(definition_language_find(tables, &name), &old, &new);
            // Leave adding mode - Purpose: Another kind of action
            adding = false;
        // Otherwise an action that names no new column - Purpose: Safe to pass over
        } else if definition_language_any(action.first(), &["alter", "modify"]) || (!adding || definition_language_mark(action.get(1), '=')) && definition_language_any(action.first(), &["owner", "set", "reset", "enable", "disable", "validate", "cluster", "replica", "attach", "detach", "force", "no", "engine", "auto_increment", "comment", "default", "convert", "order", "algorithm", "lock"]) {
            // Leave adding mode - Purpose: These actions change no column name
            adding = false;
        // Otherwise a further item of an ADD list - Purpose: Read it as a column
        } else if adding && action.len() > 1 {
            // Read a further column of the same ADD - Purpose: Some dialects write ADD a int, b int
            definition_language_element(action, &definition_language_find(tables, &name).columns, &mut columns)?;
        // Otherwise an unknown action - Purpose: Fail closed
        } else {
            // Return the refusal - Purpose: An unknown action could add a column
            return Err(definition_language_fail(line, "this ALTER TABLE action is not supported"));
        }
        // Keep the new columns - Purpose: Judged like the rest
        definition_language_add(definition_language_find(tables, &name), columns)?;
    }
    // Report success - Purpose: Done
    Ok(())
}

// Define a function called definition_language_read with text - Purpose: List the columns created by a DDL file
pub fn definition_language_read(text: &str) -> Result<SchemaOutcome, GateError> {
    // Split into tokens - Purpose: Comments and strings are handled here
    let tokens = definition_language_tokens(text)?;
    // Start the tables and warnings - Purpose: Collect
    let (mut tables, mut warnings) = (Vec::new(), Vec::new());
    // Loop over the statements - Purpose: Separated by semicolons
    for statement in definition_language_split(&tokens, ';', false).unwrap_or_default() {
        // Conditional block: too many tables - Purpose: Bound the work
        if tables.len() > DEFINITION_LANGUAGE_MAXIMUM_TABLES {
            // Return the refusal - Purpose: Fail closed
            return Err(GateError::error_model_configuration("the schema has too many tables"));
        }
        // Conditional block: choose by the first words - Purpose: Only table statements change columns
        if definition_language_is(statement.first(), "create") {
            // Read the creation - Purpose: Add columns
            definition_language_create(statement, &mut tables, &mut warnings)?;
        // Otherwise a table change - Purpose: Follow it
        } else if definition_language_is(statement.first(), "alter") && definition_language_is(statement.get(1), "table") {
            // Follow the change - Purpose: Add, rename or drop
            definition_language_alter(statement, &mut tables)?;
        // Otherwise a table removal - Purpose: Forget the table
        } else if definition_language_is(statement.first(), "drop") && definition_language_is(statement.get(1), "table") {
            // Start after DROP TABLE - Purpose: Names follow
            let mut position = 2;
            // Step over IF EXISTS - Purpose: Optional
            definition_language_skip(statement, &mut position, &["if", "exists"]);
            // Check for a hidden statement - Purpose: Fail closed
            definition_language_no_hidden(&statement[position..])?;
            // Loop over the dropped names - Purpose: Several may be listed
            while position < statement.len() && definition_language_identifier(statement.get(position)).is_some() {
                // Read one name - Purpose: Which table goes
                let name = definition_language_name(statement, &mut position, statement[0].line)?;
                // Remove it - Purpose: It no longer exists
                tables.retain(|table: &Table| table.name != name);
                // Conditional block: a comma follows - Purpose: Another name
                if definition_language_mark(statement.get(position), ',') {
                    // Move past the comma - Purpose: Continue
                    position += 1;
                // Otherwise no comma - Purpose: The name list has ended
                } else {
                    // Stop - Purpose: Trailing words such as CASCADE
                    break;
                }
            }
        // Otherwise a query that creates a table - Purpose: Refuse it
        } else if definition_language_any(statement.first(), &["select", "with"]) && statement.iter().any(|placed| definition_language_is(Some(placed), "into")) && !statement.iter().any(|placed| definition_language_any(Some(placed), &["insert", "merge"])) {
            // Return the refusal - Purpose: SELECT INTO creates a table with unlisted columns
            return Err(definition_language_fail(statement[0].line, "SELECT INTO creates columns that this file does not list"));
        // Otherwise a dynamic statement - Purpose: Refuse it
        } else if definition_language_any(statement.first(), &["do", "exec", "execute", "prepare"]) && statement.iter().any(|placed| placed.token == Token::Text) || statement.iter().any(|placed| definition_language_is(Some(placed), "sp_rename")) {
            // Return the refusal - Purpose: A procedural block can change tables out of sight
            return Err(definition_language_fail(statement[0].line, "a statement that runs text or renames through a procedure cannot be followed"));
        // Otherwise an unrecognised statement - Purpose: Make sure it hides no table change
        } else if !definition_language_any(statement.first(), &["grant", "revoke", "truncate", "comment", "analyze", "optimize", "refresh", "lock", "cache", "uncache", "msck", "vacuum", "describe", "show", "repair"]) {
            // Conditional block: an unknown statement about a table - Purpose: Such as REPLACE TABLE or RENAME TABLE
            if statement.iter().take(4).any(|placed| definition_language_is(Some(placed), "table")) {
                // Return the refusal - Purpose: Fail closed
                return Err(definition_language_fail(statement[0].line, "this table statement is not supported"));
            }
            // Check for a hidden statement - Purpose: Fail closed
            definition_language_no_hidden(statement)?;
        }
    }
    // Start the flat list - Purpose: Table name and column name
    let mut columns: Vec<SchemaColumn> = Vec::new();
    // Loop over the tables - Purpose: In order of first appearance
    for table in tables {
        // Loop over its columns - Purpose: Build full paths
        for (column, type_name) in table.columns {
            // Conditional block: too many - Purpose: Bound memory
            if columns.len() >= SCHEMA_READING_MAXIMUM_COLUMNS {
                // Return the refusal - Purpose: Fail closed
                return Err(GateError::error_model_configuration("the schema has too many columns"));
            }
            // Keep the column with its full path - Purpose: Table, dot, column
            columns.push(SchemaColumn { name: format!("{}.{column}", table.name), type_name });
        }
    }
    // Start the seen paths - Purpose: Two different columns must not share one path
    let mut seen = std::collections::BTreeSet::new();
    // Conditional block: a repeated path - Purpose: One declaration would cover both
    if let Some(repeated) = columns.iter().find(|column| !seen.insert(column.name.as_str())) {
        // Return the refusal - Purpose: Fail closed
        return Err(GateError::error_model_configuration(format!("two different columns share the path {:?}", repeated.name)));
    }
    // Return the outcome - Purpose: Done
    Ok(SchemaOutcome { columns, warnings })
}
