// A faculty of the university: the top of the faculty -> department ->
// program hierarchy.

use std::fmt;

use super::non_blank;

#[derive(Debug, Clone, PartialEq)]
pub struct Faculty {
    id: u32,
    code: String,
    name: String,
}

impl Faculty {
    /// Err when the id is 0 or the code or name is blank.
    pub fn new(id: u32, code: &str, name: &str) -> Result<Faculty, String> {
        if id == 0 {
            return Err("Faculty ID must be a positive integer.".to_string());
        }
        Ok(Faculty {
            id,
            code: non_blank(code, "Faculty code cannot be empty.")?,
            name: non_blank(name, "Faculty name cannot be empty.")?,
        })
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn set_name(&mut self, name: &str) -> Result<(), String> {
        self.name = non_blank(name, "Faculty name cannot be empty.")?;
        Ok(())
    }
}

impl fmt::Display for Faculty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {} - {}", self.id, self.code, self.name)
    }
}
