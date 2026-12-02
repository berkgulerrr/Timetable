// Ported from ClassroomService.java (owner: Baris)
// Add, find, remove and list operations for classrooms.

use crate::model::Classroom;

/// Err if a classroom with the same id exists
pub fn check_duplicate_id(classrooms: &[Classroom], id: u32) -> Result<(), String> {
    if classrooms.iter().any(|c| c.id() == id) {
        return Err(format!("A classroom with the id [{id}] already exists."));
    }
    Ok(())
}

/// Err if another classroom already uses the same code (case does not matter)
pub fn check_duplicate_code(classrooms: &[Classroom], code: &str) -> Result<(), String> {
    let wanted = code.trim().to_lowercase();
    match classrooms
        .iter()
        .find(|c| c.code().to_lowercase() == wanted)
    {
        Some(c) => Err(format!(
            "A classroom with the code [{}] already exists.",
            c.code()
        )),
        None => Ok(()),
    }
}

/// Adds a classroom to the list
pub fn add_classroom(
    classrooms: &mut Vec<Classroom>,
    new_classroom: Classroom,
) -> Result<(), String> {
    check_duplicate_id(classrooms, new_classroom.id())?;
    check_duplicate_code(classrooms, new_classroom.code())?;
    classrooms.push(new_classroom);
    Ok(())
}

/// Removes a classroom from the list
pub fn remove_classroom(classrooms: &mut Vec<Classroom>, id: u32) -> Result<(), String> {
    let index = classrooms
        .iter()
        .position(|c| c.id() == id)
        .ok_or_else(|| format!("Classroom with the id [{id}] was not found."))?;
    classrooms.remove(index);
    Ok(())
}

/// Finds a classroom with the given id
pub fn find_classroom(classrooms: &[Classroom], id: u32) -> Option<&Classroom> {
    classrooms.iter().find(|c| c.id() == id)
}

/// Prints every classroom, or a message when the list is empty
pub fn list_classrooms(classrooms: &[Classroom]) {
    if classrooms.is_empty() {
        println!("No classrooms found.");
        return;
    }
    for c in classrooms {
        println!("{c}");
    }
}
