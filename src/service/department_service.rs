// Ported from DepartmentService.java (owner: Muhammet Ali)
// Add, find, remove and list operations for departments.

use crate::model::Department;

/// Err if a department with the same id exists
pub fn check_duplicate_id(departments: &[Department], id: u32) -> Result<(), String> {
    if departments.iter().any(|d| d.id() == id) {
        return Err(format!("A department with the id [{id}] already exists."));
    }
    Ok(())
}

/// Err if another department already uses the same code (case does not matter)
pub fn check_duplicate_code(departments: &[Department], code: &str) -> Result<(), String> {
    let wanted = code.trim().to_lowercase();
    match departments
        .iter()
        .find(|d| d.code().to_lowercase() == wanted)
    {
        Some(d) => Err(format!(
            "A department with the code [{}] already exists.",
            d.code()
        )),
        None => Ok(()),
    }
}

/// Adds a department to the list.
/// `&mut Vec` because the list grows; the other functions only read, so they take `&[...]`.
pub fn add_department(
    departments: &mut Vec<Department>,
    new_department: Department,
) -> Result<(), String> {
    check_duplicate_id(departments, new_department.id())?;
    check_duplicate_code(departments, new_department.code())?;
    departments.push(new_department);
    Ok(())
}

/// Removes a department from the list
pub fn remove_department(departments: &mut Vec<Department>, id: u32) -> Result<(), String> {
    // `position` gives Option<usize>; `ok_or_else` turns None into an Err, then `?` returns it
    let index = departments
        .iter()
        .position(|d| d.id() == id)
        .ok_or_else(|| format!("Department with the id [{id}] was not found."))?;
    departments.remove(index);
    Ok(())
}

/// Finds a department with the given id. None replaces Java's `return null`.
pub fn find_department(departments: &[Department], id: u32) -> Option<&Department> {
    departments.iter().find(|d| d.id() == id)
}

/// Prints every department, or a message when the list is empty
pub fn list_departments(departments: &[Department]) {
    if departments.is_empty() {
        println!("No departments found.");
        return;
    }
    for d in departments {
        println!("{d}");
    }
}
