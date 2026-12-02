// Ported from Teacher.java (owner: Berk)

use std::fmt;

use super::{check_at_least, check_range, non_blank};

#[derive(Debug, Clone, PartialEq)]
pub struct Teacher {
    id: u32, // never changes after creation: there is simply no setter for it
    department_id: u32,
    full_name: String,
    max_weekly_hours: u32,
}

impl Teacher {
    // Java: public static final int ... -> associated constants
    pub const MIN_WEEKLY_HOURS: u32 = 1;
    pub const MAX_WEEKLY_HOURS: u32 = 40;
    pub const MIN_ID: u32 = 1;
    pub const MIN_DEPARTMENT_ID: u32 = 1;

    /// Creates a teacher, rejects a blank name and invalid numbers
    pub fn new(
        id: u32,
        department_id: u32,
        full_name: &str,
        max_weekly_hours: u32,
    ) -> Result<Teacher, String> {
        check_at_least(id, Self::MIN_ID, "id")?;
        check_department_id(department_id)?;
        check_max_hours(max_weekly_hours)?;
        let full_name = non_blank(full_name, "name cannot be blank.")?;
        Ok(Teacher {
            id,
            department_id,
            full_name,
            max_weekly_hours,
        })
    }

    // Getters
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn department_id(&self) -> u32 {
        self.department_id
    }

    pub fn full_name(&self) -> &str {
        &self.full_name
    }

    pub fn max_weekly_hours(&self) -> u32 {
        self.max_weekly_hours
    }

    // Setters. A rejected value leaves the old one in place.
    pub fn set_department_id(&mut self, department_id: u32) -> Result<(), String> {
        check_department_id(department_id)?;
        self.department_id = department_id;
        Ok(())
    }

    pub fn set_full_name(&mut self, full_name: &str) -> Result<(), String> {
        self.full_name = non_blank(full_name, "name cannot be blank.")?;
        Ok(())
    }

    pub fn set_max_weekly_hours(&mut self, hours: u32) -> Result<(), String> {
        check_max_hours(hours)?;
        self.max_weekly_hours = hours;
        Ok(())
    }
}

// Private helpers: no `pub`, so only this file can call them
fn check_department_id(department_id: u32) -> Result<(), String> {
    check_at_least(department_id, Teacher::MIN_DEPARTMENT_ID, "departmentId")
}

fn check_max_hours(hours: u32) -> Result<(), String> {
    check_range(
        hours,
        Teacher::MIN_WEEKLY_HOURS,
        Teacher::MAX_WEEKLY_HOURS,
        "hours",
    )
}

impl fmt::Display for Teacher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} | Bolum: {} | Azami: {} saat/hafta",
            self.id, self.full_name, self.department_id, self.max_weekly_hours
        )
    }
}
