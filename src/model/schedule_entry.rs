// Ported from ScheduleEntry.java (owner: Muhammet Ali)
// One lesson in the timetable. It stores ids, not references to the Course,
// Teacher and Classroom. That was already the Java design, and in Rust it's
// what keeps the borrow checker happy: no struct holds a borrow of another.

use std::fmt;

use super::{Time, Weekday, check_at_least, check_range, check_time_range};

#[derive(Debug, Clone, PartialEq)]
pub struct ScheduleEntry {
    id: u32,
    course_id: u32,
    teacher_id: u32,
    classroom_id: u32,
    department_id: u32,
    class_year: u32,
    day: Weekday,
    start_time: Time,
    end_time: Time,
}

impl ScheduleEntry {
    pub const MIN_ID: u32 = 1;
    pub const MIN_CLASS_YEAR: u32 = 1;
    pub const MAX_CLASS_YEAR: u32 = 4;

    /// Creates a lesson, rejects bad ids, a bad class year and a bad time range
    #[allow(clippy::too_many_arguments)] // matches the Java constructor
    pub fn new(
        id: u32,
        course_id: u32,
        teacher_id: u32,
        classroom_id: u32,
        department_id: u32,
        class_year: u32,
        day: Weekday,
        start_time: Time,
        end_time: Time,
    ) -> Result<ScheduleEntry, String> {
        check_at_least(id, Self::MIN_ID, "id")?;
        check_at_least(course_id, Self::MIN_ID, "courseId")?;
        check_at_least(teacher_id, Self::MIN_ID, "teacherId")?;
        check_at_least(classroom_id, Self::MIN_ID, "classroomId")?;
        check_at_least(department_id, Self::MIN_ID, "departmentId")?;
        check_range(
            class_year,
            Self::MIN_CLASS_YEAR,
            Self::MAX_CLASS_YEAR,
            "classYear",
        )?;
        check_time_range(start_time, end_time)?;
        Ok(ScheduleEntry {
            id,
            course_id,
            teacher_id,
            classroom_id,
            department_id,
            class_year,
            day,
            start_time,
            end_time,
        })
    }

    // Getters (no setters: every field was `final` in Java)
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn course_id(&self) -> u32 {
        self.course_id
    }

    pub fn teacher_id(&self) -> u32 {
        self.teacher_id
    }

    pub fn classroom_id(&self) -> u32 {
        self.classroom_id
    }

    pub fn department_id(&self) -> u32 {
        self.department_id
    }

    pub fn class_year(&self) -> u32 {
        self.class_year
    }

    pub fn day(&self) -> Weekday {
        self.day
    }

    pub fn start_time(&self) -> Time {
        self.start_time
    }

    pub fn end_time(&self) -> Time {
        self.end_time
    }

    /// True when this lesson is on the same day and really overlaps the given range.
    /// Touching is allowed, so 10:00-11:00 and 11:00-12:00 do not clash.
    /// This is the only place the overlap rule is written; every rules module calls it.
    pub fn clashes_with(&self, other_day: Weekday, other_start: Time, other_end: Time) -> bool {
        self.day == other_day && self.start_time < other_end && other_start < self.end_time
    }

    /// How many minutes this lesson lasts. Always positive, `new` made sure of that.
    pub fn length_in_minutes(&self) -> u32 {
        self.start_time.minutes_until(self.end_time) as u32
    }
}

impl fmt::Display for ScheduleEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} {}-{} | Ders: {} | Ogretim elemani: {} | Derslik: {} | Bolum/Sinif: {}/{}",
            self.id,
            self.day,
            self.start_time,
            self.end_time,
            self.course_id,
            self.teacher_id,
            self.classroom_id,
            self.department_id,
            self.class_year
        )
    }
}
