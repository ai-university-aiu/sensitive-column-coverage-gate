// Import the runner - Purpose: All logic lives in the library
use sensitive_column_coverage_gate::command_line::command_line_run;
// Import the storage chooser - Purpose: Local or cloud by build
use sensitive_column_coverage_gate::sensitive_column_coverage_gate_storage;
// Import writing - Purpose: Print without panicking on a closed pipe
use std::io::Write;

// Define the program entry - Purpose: Run and exit with the documented code
fn main() -> std::process::ExitCode {
    // Collect the arguments as text - Purpose: Arguments that are not UTF-8 are replaced, never a crash
    let arguments: Vec<String> = std::env::args_os().skip(1).map(|argument| argument.to_string_lossy().into_owned()).collect();
    // Run, catching any crash - Purpose: A fault inside becomes exit code four
    let result = std::panic::catch_unwind(|| command_line_run(&arguments, sensitive_column_coverage_gate_storage().as_ref()));
    // Conditional block: it crashed - Purpose: Report an internal error
    let Ok(outcome) = result else {
        // Return four - Purpose: The panic text was already printed
        return std::process::ExitCode::from(4);
    };
    // Print the report - Purpose: Ignore a closed pipe
    let _ = std::io::stdout().write_all(outcome.standard_output.as_bytes());
    // Print the messages - Purpose: Ignore a closed pipe
    let _ = std::io::stderr().write_all(outcome.standard_error.as_bytes());
    // Exit with the code - Purpose: Done
    std::process::ExitCode::from(outcome.code)
}
