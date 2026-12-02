// Ported from CourseService.java (owner: Ege)
// Add, find, remove and list operations for courses.

use crate::model::{Course, Department};

/// Err if a course with the same id exists
pub fn check_duplicate_id(courses: &[Course], id: u32) -> Result<(), String> {
    if courses.iter().any(|c| c.id() == id) {
        return Err(format!("A course with the id [{id}] already exists."));
    }
    Ok(())
}

/// Err if another course already uses the same code (case does not matter)
pub fn check_duplicate_code(courses: &[Course], code: &str) -> Result<(), String> {
    let wanted = code.trim().to_lowercase();
    match courses.iter().find(|c| c.code().to_lowercase() == wanted) {
        Some(c) => Err(format!(
            "A course with the code [{}] already exists.",
            c.code()
        )),
        None => Ok(()),
    }
}

/// Err if the department the course belongs to does not exist
pub fn check_department_exists(
    departments: &[Department],
    department_id: u32,
) -> Result<(), String> {
    if departments.iter().any(|d| d.id() == department_id) {
        Ok(())
    } else {
        Err(format!(
            "Department with the id [{department_id}] was not found."
        ))
    }
}

/// Adds a course to the list
pub fn add_course(
    courses: &mut Vec<Course>,
    departments: &[Department],
    new_course: Course,
) -> Result<(), String> {
    check_duplicate_id(courses, new_course.id())?;
    check_duplicate_code(courses, new_course.code())?;
    check_department_exists(departments, new_course.department_id())?;
    courses.push(new_course);
    Ok(())
}

/// Removes a course from the list
pub fn remove_course(courses: &mut Vec<Course>, id: u32) -> Result<(), String> {
    let index = courses
        .iter()
        .position(|c| c.id() == id)
        .ok_or_else(|| format!("Course with the id [{id}] was not found."))?;
    courses.remove(index);
    Ok(())
}

/// Finds a course with the given id
pub fn find_course(courses: &[Course], id: u32) -> Option<&Course> {
    courses.iter().find(|c| c.id() == id)
}

/// Prints every course, or a message when the list is empty
pub fn list_courses(courses: &[Course]) {
    if courses.is_empty() {
        println!("No courses found.");
        return;
    }
    for c in courses {
        println!("{c}");
    }
}
