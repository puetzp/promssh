use std::fmt;

#[derive(Debug)]
pub struct UserError {
    message: String,
}

impl fmt::Display for UserError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl UserError {
    pub fn new(message: String) -> Self {
        Self { message }
    }
}
