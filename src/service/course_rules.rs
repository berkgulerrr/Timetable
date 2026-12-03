// Rules that can reject a lesson because of the course or the student group.
// A student group is one department and one class year together, for example
// Yazilim Muhendisligi 2. sinif, narrowed to one program when the course
// belongs to one. Those students can't be in two lessons at once.

use super::course_service;
use crate::model::{Course, ScheduleEntry, Time, Weekday, check_time_range};

/// The lessons the students of this course may also attend: the same
/// department and year, in the same program or for the whole department.
/// A new Vec of references.
pub fn entries_of_group<'a>(schedule: impl IntoIterator<Item = &'a ScheduleEntry>, course: &Course) -> Vec<&'a ScheduleEntry> {
    schedule
        .into_iter()
        .filter(|e| e.shares_students_with(course.department_id(), course.class_year(), course.program_id()))
        .collect()
}

/// The lessons of one course, as a new Vec of references
pub fn entries_of_course<'a>(schedule: impl IntoIterator<Item = &'a ScheduleEntry>, course_id: u32) -> Vec<&'a ScheduleEntry> {
    schedule
        .into_iter()
        .filter(|e| e.course_id() == course_id)
        .collect()
}

/// Err if the course is not in the list
pub fn check_course_exists(courses: &[Course], course_id: u32) -> Result<(), String> {
    match course_service::find_course(courses, course_id) {
        Some(_) => Ok(()),
        None => Err(format!("Course with the id [{course_id}] was not found.")),
    }
}

/// Err if the students of that department and class year already have a lesson then
pub fn check_student_group_free<'a>(
    schedule: impl IntoIterator<Item = &'a ScheduleEntry>,
    course: &Course,
    day: Weekday,
    start: Time,
    end: Time,
) -> Result<(), String> {
    check_time_range(start, end)?;
    for e in entries_of_group(schedule, course) {
        if e.clashes_with(day, start, end) {
            return Err(format!(
                "Student group conflict: department [{}] year [{}] already has a lesson on {day} between {} and {} (schedule entry [{}]).",
                course.department_id(),
                course.class_year(),
                e.start_time(),
                e.end_time(),
                e.id()
            ));
        }
    }
    Ok(())
}

/// How many minutes of this course are already on the timetable
pub fn assigned_minutes<'a>(schedule: impl IntoIterator<Item = &'a ScheduleEntry>, course_id: u32) -> u32 {
    entries_of_course(schedule, course_id)
        .iter()
        .map(|e| e.length_in_minutes())
        .sum()
}

/// Err if the course would be given more hours a week than it should be
pub fn check_weekly_hours<'a>(
    course: &Course,
    schedule: impl IntoIterator<Item = &'a ScheduleEntry>,
    start: Time,
    end: Time,
) -> Result<(), String> {
    check_time_range(start, end)?;
    let new_minutes = start.minutes_until(end) as u32;
    let total_minutes = assigned_minutes(schedule, course.id()) + new_minutes;
    let limit_minutes = course.weekly_hours() * 60;

    if total_minutes > limit_minutes {
        return Err(format!(
            "Weekly hours problem: {} would reach {}h {}m but the course is {} hours a week.",
            course.code(),
            total_minutes / 60,
            total_minutes % 60,
            course.weekly_hours()
        ));
    }
    Ok(())
}

/// Runs every course check in order. This is what schedule_service calls.
pub fn validate_course_for_assignment(
    courses: &[Course],
    schedule: &[ScheduleEntry],
    course_id: u32,
    day: Weekday,
    start: Time,
    end: Time,
) -> Result<(), String> {
    let course = course_service::find_course(courses, course_id)
        .ok_or_else(|| format!("Course with the id [{course_id}] was not found."))?;
    check_student_group_free(schedule, course, day, start, end)?;
    check_weekly_hours(course, schedule, start, end)
}
