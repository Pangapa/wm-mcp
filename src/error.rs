//! Errors with a code — an error is a result, not an exception.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub code: &'static str,
    pub message: String,
}

impl Error {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Error { code, message: message.into() }
    }

    pub fn missing_component(message: impl Into<String>) -> Self {
        Error::new("missing_component", message)
    }

    pub fn no_window(message: impl Into<String>) -> Self {
        Error::new("no_window", message)
    }

    pub fn unsupported(message: impl Into<String>) -> Self {
        Error::new("unsupported", message)
    }

    pub fn bad_syntax(message: impl Into<String>) -> Self {
        Error::new("bad_syntax", message)
    }

    pub fn sway_error(message: impl Into<String>) -> Self {
        Error::new("sway_error", message)
    }

    pub fn process_error(message: impl Into<String>) -> Self {
        Error::new("process_error", message)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
