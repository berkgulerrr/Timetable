// Ported from Department.java (owner: Muhammet Ali)
// A department of the faculty.

use std::fmt;

use super::non_blank;

/// Fields are private (no `pub`), like Java's `private`. That way the only way to
/// get a Department is through `new`, so every Department that exists is valid.
#[derive(Debug, Clone, PartialEq)]
pub struct Department {
    id: u32,
    code: String,
    name: String,
}

impl Department {
    /// Java threw IllegalArgumentException; here the caller gets an Err to handle.
    pub fn new(id: u32, code: &str, name: &str) -> Result<Department, String> {
        // u32 can't be negative, so only 0 is left to reject
        if id == 0 {
            return Err("Department ID must be a positive integer.".to_string());
        }
        Ok(Department {
            id,
            code: non_blank(code, "Department code cannot be null or empty.")?,
            name: non_blank(name, "Department name cannot be null or empty.")?,
        })
    }

    // Getters. Rust style drops the `get` prefix: `id()` not `get_id()`.
    pub fn id(&self) -> u32 {
        self.id
    }

    // Returns &str (a borrowed view of the text) so the caller doesn't get a copy
    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    // Setters take `&mut self`. On error, `?` returns before the assignment,
    // so the old value stays, exactly like the Java version.
    pub fn set_code(&mut self, code: &str) -> Result<(), String> {
        self.code = non_blank(code, "Department code cannot be null or empty.")?;
        Ok(())
    }

    pub fn set_name(&mut self, name: &str) -> Result<(), String> {
        self.name = non_blank(name, "Department name cannot be null or empty.")?;
        Ok(())
    }
}

impl fmt::Display for Department {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Department{{id={}, code='{}', name='{}'}}", // {{ prints a literal {
            self.id, self.code, self.name
        )
    }
}
