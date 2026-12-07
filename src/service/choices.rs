// Which courses, teachers and classrooms can be used for a new lesson, so the
// add-lesson form can leave out the ones that can't. Each function gives the
// reason a choice can't be used (the same message adding the lesson would
// give), or None when it can.
//
// The time is optional: before a valid day and time are chosen, only what
// doesn't depend on the time is checked (a course with all its hours placed,
// a room too small for the course).

use super::{auto_scheduler, availability_rules, classroom_rules, course_rules, teacher_rules};
use crate::model::{Time, Weekday};
use crate::repository::DataStore;

/// The day and time of the lesson being added
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    pub day: Weekday,
    pub start: Time,
    pub end: Time,
}

impl Slot {
    /// None unless `end` is after `start`
    pub fn new(day: Weekday, start: Time, end: Time) -> Option<Slot> {
        (end > start).then_some(Slot { day, start, end })
    }

    fn minutes(self) -> u32 {
        self.start.minutes_until(self.end) as u32
    }
}

/// Why the course can't get this lesson: all its weekly hours are placed
/// (or fewer hours are left than the lesson is long), or its students
/// already have a lesson then
pub fn course_problem(store: &DataStore, course_id: u32, slot: Option<Slot>) -> Option<String> {
    let course = store.find_course(course_id)?;
    let left = auto_scheduler::remaining_minutes(store, course_id);
    if left == 0 {
        return Some(format!("All {} weekly hours of {} are on the timetable.", course.weekly_hours(), course.code()));
    }
    let slot = slot?;
    if slot.minutes() > left {
        return Some(format!(
            "{} has only {}h {}m left to place this week.",
            course.code(),
            left / 60,
            left % 60
        ));
    }
    let group = store.lessons_of_group_on(course.department_id(), course.class_year(), course.program_id(), slot.day);
    course_rules::check_student_group_free(group, course, slot.day, slot.start, slot.end).err()
}

/// Why the teacher can't give this lesson: busy then, unavailable then, or
/// the lesson would take them over their weekly limit (with no time chosen:
/// already at the limit)
pub fn teacher_problem(store: &DataStore, teacher_id: u32, slot: Option<Slot>) -> Option<String> {
    let teacher = store.find_teacher(teacher_id)?;
    let Some(slot) = slot else {
        let used = teacher_rules::assigned_minutes(store.lessons_of_teacher(teacher_id), teacher_id);
        return (used >= teacher.max_weekly_hours() * 60).then(|| {
            format!("{} has reached the weekly limit of {} hours.", teacher.full_name(), teacher.max_weekly_hours())
        });
    };
    let Slot { day, start, end } = slot;
    teacher_rules::check_teacher_free(store.lessons_of_teacher_on(teacher_id, day), teacher_id, day, start, end)
        .and_then(|()| availability_rules::check_teacher_available(store.availability_of(teacher_id), teacher_id, day, start, end))
        .and_then(|()| teacher_rules::check_max_weekly_hours(teacher, store.lessons_of_teacher(teacher_id), start, end))
        .err()
}

/// Why the classroom can't hold this lesson: taken then, or (when the
/// course is known) too small, the wrong type, or missing a projector or
/// equipment the course needs
pub fn room_problem(store: &DataStore, classroom_id: u32, course_id: Option<u32>, slot: Option<Slot>) -> Option<String> {
    let room = store.find_classroom(classroom_id)?;
    if let Some(course) = course_id.and_then(|id| store.find_course(id)) {
        let suitable = classroom_rules::check_capacity(room, course)
            .and_then(|()| classroom_rules::check_room_type(room, course))
            .and_then(|()| classroom_rules::check_projector(room, course))
            .and_then(|()| classroom_rules::check_equipment(room, course));
        if let Err(problem) = suitable {
            return Some(problem);
        }
    }
    let Slot { day, start, end } = slot?;
    classroom_rules::check_classroom_free(store.lessons_in_room_on(classroom_id, day), classroom_id, day, start, end).err()
}
