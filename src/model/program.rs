// A degree program inside a department, for example Software Engineering
// and Computer Science in one engineering department. A course can belong to
// one program; its students are then a group of their own.

use std::fmt;

use super::{check_at_least, non_blank};

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    id: u32,
    department_id: u32,
    code: String,
    name: String,
}

impl Program {
    /// Err when an id is 0 or the code or name is blank.
    pub fn new(id: u32, department_id: u32, code: &str, name: &str) -> Result<Program, String> {
        check_at_least(id, 1, "id")?;
        check_at_least(department_id, 1, "departmentId")?;
        Ok(Program {
            id,
            department_id,
            code: non_blank(code, "Program code cannot be empty.")?,
            name: non_blank(name, "Program name cannot be empty.")?,
        })
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn department_id(&self) -> u32 {
        self.department_id
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

impl fmt::Display for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} - {} | Bolum: {}",
            self.id, self.code, self.name, self.department_id
        )
    }
}
