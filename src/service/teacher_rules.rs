// Rules that can reject a lesson because of the teacher.

use super::teacher_service;
use crate::model::{ScheduleEntry, Teacher, Time, Weekday, check_time_range};

// The lesson lists below are `impl IntoIterator<Item = &ScheduleEntry>`: the
// whole timetable (`store.schedule()`, a slice) or only the lessons the
// store's index picked out (`store.lessons_of_teacher_on(...)`) both fit.

/// The lessons of one teacher, as a new Vec of references.
/// The Vec is new, but the entries inside are borrowed from `schedule`, so
/// nothing is copied and nothing in the real timetable can be changed through it.
pub fn entries_of<'a>(schedule: impl IntoIterator<Item = &'a ScheduleEntry>, teacher_id: u32) -> Vec<&'a ScheduleEntry> {
    schedule
        .into_iter()
        .filter(|e| e.teacher_id() == teacher_id)
        .collect()
}

/// How many minutes the teacher is already busy this week
pub fn assigned_minutes<'a>(schedule: impl IntoIterator<Item = &'a ScheduleEntry>, teacher_id: u32) -> u32 {
    entries_of(schedule, teacher_id)
        .iter()
        .map(|e| e.length_in_minutes())
        .sum()
}

/// Err if the teacher is not in the list
pub fn check_teacher_exists(teachers: &[Teacher], teacher_id: u32) -> Result<(), String> {
    match teacher_service::find_teacher(teachers, teacher_id) {
        Some(_) => Ok(()),
        None => Err(format!("Teacher with the id [{teacher_id}] was not found.")),
    }
}

/// Err if the teacher is busy then, even if the other lesson is in another classroom
pub fn check_teacher_free<'a>(
    schedule: impl IntoIterator<Item = &'a ScheduleEntry>,
    teacher_id: u32,
    day: Weekday,
    start: Time,
    end: Time,
) -> Result<(), String> {
    check_time_range(start, end)?;
    for e in entries_of(schedule, teacher_id) {
        if e.clashes_with(day, start, end) {
            return Err(format!(
                "Teacher conflict: teacher [{teacher_id}] is already busy on {day} between {} and {} (schedule entry [{}]).",
                e.start_time(),
                e.end_time(),
                e.id()
            ));
        }
    }
    Ok(())
}

/// Err if the new lesson would put the teacher over their weekly hour limit.
pub fn check_max_weekly_hours<'a>(
    teacher: &Teacher,
    schedule: impl IntoIterator<Item = &'a ScheduleEntry>,
    start: Time,
    end: Time,
) -> Result<(), String> {
    check_time_range(start, end)?;
    let new_minutes = start.minutes_until(end) as u32; // positive, checked just above
    let total_minutes = assigned_minutes(schedule, teacher.id()) + new_minutes;
    let limit_minutes = teacher.max_weekly_hours() * 60;

    if total_minutes > limit_minutes {
        return Err(format!(
            "Weekly hour limit: {} would reach {} but the limit is {} hours.",
            teacher.full_name(),
            minutes_to_text(total_minutes),
            teacher.max_weekly_hours()
        ));
    }
    Ok(())
}

/// Turns 90 into "1h 30m" so the message is easier to read
fn minutes_to_text(minutes: u32) -> String {
    format!("{}h {}m", minutes / 60, minutes % 60)
}

/// Runs every teacher check in order. This is what schedule_service calls.
pub fn validate_teacher_for_assignment(
    teachers: &[Teacher],
    schedule: &[ScheduleEntry],
    teacher_id: u32,
    day: Weekday,
    start: Time,
    end: Time,
) -> Result<(), String> {
    // One search finds the teacher and checks it exists: no teacher -> Err, otherwise we hold it.
    let teacher = teacher_service::find_teacher(teachers, teacher_id)
        .ok_or_else(|| format!("Teacher with the id [{teacher_id}] was not found."))?;
    check_teacher_free(schedule, teacher_id, day, start, end)?;
    check_max_weekly_hours(teacher, schedule, start, end)
}
