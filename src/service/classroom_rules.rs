// Rules that can reject a lesson because of the classroom.

use super::classroom_service;
use crate::model::{
    Classroom, Course, Equipment, ScheduleEntry, Time, Weekday, check_time_range,
};

/// The lessons given in one classroom, as a new Vec of references
pub fn entries_of<'a>(schedule: impl IntoIterator<Item = &'a ScheduleEntry>, classroom_id: u32) -> Vec<&'a ScheduleEntry> {
    schedule
        .into_iter()
        .filter(|e| e.classroom_id() == classroom_id)
        .collect()
}

/// Err if the classroom is not in the list
pub fn check_classroom_exists(classrooms: &[Classroom], classroom_id: u32) -> Result<(), String> {
    match classroom_service::find_classroom(classrooms, classroom_id) {
        Some(_) => Ok(()),
        None => Err(format!(
            "Classroom with the id [{classroom_id}] was not found."
        )),
    }
}

/// Err if the room is already used at that time
pub fn check_classroom_free<'a>(
    schedule: impl IntoIterator<Item = &'a ScheduleEntry>,
    classroom_id: u32,
    day: Weekday,
    start: Time,
    end: Time,
) -> Result<(), String> {
    check_time_range(start, end)?;
    for e in entries_of(schedule, classroom_id) {
        if e.clashes_with(day, start, end) {
            return Err(format!(
                "Classroom conflict: classroom [{classroom_id}] is already used on {day} between {} and {} (schedule entry [{}]).",
                e.start_time(),
                e.end_time(),
                e.id()
            ));
        }
    }
    Ok(())
}

/// Err if the room is too small for the students of the course
pub fn check_capacity(classroom: &Classroom, course: &Course) -> Result<(), String> {
    if classroom.capacity() < course.student_count() {
        return Err(format!(
            "Capacity problem: classroom [{}] holds {} students but the course needs {}.",
            classroom.code(),
            classroom.capacity(),
            course.student_count()
        ));
    }
    Ok(())
}

/// Err if the room is not the type the course asks for
pub fn check_room_type(classroom: &Classroom, course: &Course) -> Result<(), String> {
    if classroom.room_type() != course.required_room_type() {
        return Err(format!(
            "Room type problem: the course needs a {} but classroom [{}] is a {}.",
            course.required_room_type().label(),
            classroom.code(),
            classroom.room_type().label()
        ));
    }
    Ok(())
}

/// Err if the course needs a projector and the room has none
pub fn check_projector(classroom: &Classroom, course: &Course) -> Result<(), String> {
    if course.projector_required() && !classroom.has_projector() {
        return Err(format!(
            "Equipment problem: the course needs a projector but classroom [{}] does not have one.",
            classroom.code()
        ));
    }
    Ok(())
}

/// Err if the course needs equipment the room does not have.
/// Every missing item is named, not only the first one.
pub fn check_equipment(classroom: &Classroom, course: &Course) -> Result<(), String> {
    let missing: Vec<Equipment> = course
        .required_equipment()
        .iter()
        .copied()
        .filter(|item| !classroom.has_equipment(*item))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!(
        "Equipment problem: the course needs {} but classroom [{}] does not have it.",
        Equipment::labels(&missing),
        classroom.code()
    ))
}

/// True when the room passes every check that does not depend on time:
/// capacity, room type, projector and equipment. The automatic scheduler
/// uses it to skip rooms that could never work for a course.
pub fn is_suitable(classroom: &Classroom, course: &Course) -> bool {
    check_capacity(classroom, course).is_ok()
        && check_room_type(classroom, course).is_ok()
        && check_projector(classroom, course).is_ok()
        && check_equipment(classroom, course).is_ok()
}

/// Runs every classroom check in order. This is what schedule_service calls.
pub fn validate_classroom_for_assignment(
    classrooms: &[Classroom],
    schedule: &[ScheduleEntry],
    classroom_id: u32,
    course: &Course,
    day: Weekday,
    start: Time,
    end: Time,
) -> Result<(), String> {
    let classroom = classroom_service::find_classroom(classrooms, classroom_id)
        .ok_or_else(|| format!("Classroom with the id [{classroom_id}] was not found."))?;
    check_classroom_free(schedule, classroom_id, day, start, end)?;
    check_capacity(classroom, course)?;
    check_room_type(classroom, course)?;
    check_projector(classroom, course)?;
    check_equipment(classroom, course)
}
