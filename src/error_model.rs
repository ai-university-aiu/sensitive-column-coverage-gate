// Define how kinds are copied and compared - Purpose: Tests compare them
#[derive(Debug, Clone, Copy, PartialEq)]
// Define the failure families - Purpose: Each has one exit code
pub enum GateErrorKind {
    // A broken configuration or schema - Purpose: Exit code two
    Configuration,
    // An input or location that cannot be read or written - Purpose: Exit code three
    Unreadable,
    // A fault inside the program - Purpose: Exit code four
    Internal,
}

// Define how errors are copied and printed for debugging - Purpose: Tests need both
#[derive(Debug, Clone)]
// Define the error structure - Purpose: A kind and a plain message that holds no cell values
pub struct GateError {
    // Hold the kind - Purpose: Chooses the exit code
    pub kind: GateErrorKind,
    // Hold the message - Purpose: Tells the user what to fix
    pub message: String,
}

// Define the helper methods - Purpose: Short constructors and the exit code
impl GateError {
    // Define a function called error_model_configuration with a message - Purpose: Build a schema or configuration error
    pub fn error_model_configuration(message: impl Into<String>) -> GateError {
        // Return the error - Purpose: Kind is configuration
        GateError { kind: GateErrorKind::Configuration, message: message.into() }
    }

    // Define a function called error_model_unreadable with a message - Purpose: Build an unreadable input error
    pub fn error_model_unreadable(message: impl Into<String>) -> GateError {
        // Return the error - Purpose: Kind is unreadable
        GateError { kind: GateErrorKind::Unreadable, message: message.into() }
    }

    // Define a function called error_model_exit_code - Purpose: Map the kind to the documented exit code
    pub fn error_model_exit_code(&self) -> u8 {
        // Conditional block: choose by kind - Purpose: One code per family
        match self.kind {
            // Arm for configuration - Purpose: Two
            GateErrorKind::Configuration => 2,
            // Arm for unreadable - Purpose: Three
            GateErrorKind::Unreadable => 3,
            // Arm for internal - Purpose: Four
            GateErrorKind::Internal => 4,
        }
    }
}
