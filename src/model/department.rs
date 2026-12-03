// A department, optionally inside a faculty.

use std::fmt;

use super::non_blank;

/// Fields are private (no `pub`). That way the only way to
/// get a Department is through `new`, so every Department that exists is valid.
#[derive(Debug, Clone, PartialEq)]
pub struct Department {
    id: u32,
    code: String,
    name: String,
    /// None for a department not placed in a faculty yet
    faculty_id: Option<u32>,
}

impl Department {
    /// Err when the id is 0 or the code or name is blank.
    pub fn new(id: u32, code: &str, name: &str) -> Result<Department, String> {
        // u32 can't be negative, so only 0 is left to reject
        if id == 0 {
            return Err("Department ID must be a positive integer.".to_string());
        }
        Ok(Department {
            id,
            code: non_blank(code, "Department code cannot be null or empty.")?,
            name: non_blank(name, "Department name cannot be null or empty.")?,
            faculty_id: None,
        })
    }

    /// Places the department in a faculty, builder style:
    /// `Department::new(1, "CENG", "Computer Engineering")?.in_faculty(Some(2))`.
    /// Whether that faculty exists is checked by the DataStore.
    pub fn in_faculty(mut self, faculty_id: Option<u32>) -> Department {
        self.set_faculty_id(faculty_id);
        self
    }

    pub fn faculty_id(&self) -> Option<u32> {
        self.faculty_id
    }

    /// 0 counts as "no faculty"
    pub fn set_faculty_id(&mut self, faculty_id: Option<u32>) {
        self.faculty_id = faculty_id.filter(|id| *id > 0);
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
    // so the old value stays.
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
