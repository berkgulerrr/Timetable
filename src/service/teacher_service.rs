// Add, find, remove and list operations for teachers.

use crate::model::{Department, Teacher};

/// Err if a teacher with the same id exists
pub fn check_duplicate_id(teachers: &[Teacher], id: u32) -> Result<(), String> {
    if teachers.iter().any(|t| t.id() == id) {
        return Err("This teacher already exists.".to_string());
    }
    Ok(())
}

/// Err if the department does not exist
pub fn check_department_exists(departments: &[Department], id: u32) -> Result<(), String> {
    if departments.iter().any(|d| d.id() == id) {
        Ok(())
    } else {
        Err("Department was not found".to_string())
    }
}

/// Adds a teacher to the list
pub fn add_teacher(
    teachers: &mut Vec<Teacher>,
    departments: &[Department],
    new_teacher: Teacher,
) -> Result<(), String> {
    check_duplicate_id(teachers, new_teacher.id())?;
    check_department_exists(departments, new_teacher.department_id())?;
    teachers.push(new_teacher);
    Ok(())
}

/// Removes a teacher from the list
pub fn remove_teacher(teachers: &mut Vec<Teacher>, id: u32) -> Result<(), String> {
    let index = teachers
        .iter()
        .position(|t| t.id() == id)
        .ok_or("Teacher was not found.")?; // a &str error converts to String by itself
    teachers.remove(index);
    Ok(())
}

/// Finds a teacher with the given id in the list
pub fn find_teacher(teachers: &[Teacher], id: u32) -> Option<&Teacher> {
    teachers.iter().find(|t| t.id() == id)
}

/// Prints every teacher, or a message when there are none
pub fn list_teachers(teachers: &[Teacher]) {
    if teachers.is_empty() {
        println!("No available teachers found.");
        return;
    }
    for t in teachers {
        println!("{t}");
    }
}
