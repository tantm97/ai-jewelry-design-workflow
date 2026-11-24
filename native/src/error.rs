//! The one error type. Every error a user can cause says what to do next.

use std::fmt;

#[derive(Debug)]
pub struct JdwError {
    pub message: String,
    pub hint: Option<String>,
}

pub type Result<T> = std::result::Result<T, JdwError>;

impl JdwError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            hint: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl fmt::Display for JdwError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)?;
        if let Some(h) = &self.hint {
            write!(f, "\n  {h}")?;
        }
        Ok(())
    }
}

impl From<serde_json::Error> for JdwError {
    fn from(e: serde_json::Error) -> Self {
        JdwError::new(format!("invalid JSON: {e}"))
    }
}

/// Shorthand for an error result.
pub fn fail<T>(message: impl Into<String>) -> Result<T> {
    Err(JdwError::new(message))
}
