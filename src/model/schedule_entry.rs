// One lesson in the timetable. It stores ids, not references to the Course,
// Teacher and Classroom, so no struct holds a borrow of another.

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
    /// The course's program, None when the course is for the whole department
    program_id: Option<u32>,
    day: Weekday,
    start_time: Time,
    end_time: Time,
    /// A locked lesson stays where it is: it can't be moved or deleted until
    /// it is unlocked, and the automatic timetable works around it
    locked: bool,
}

impl ScheduleEntry {
    pub const MIN_ID: u32 = 1;
    pub const MIN_CLASS_YEAR: u32 = 1;
    pub const MAX_CLASS_YEAR: u32 = 4;

    /// Creates a lesson, rejects bad ids, a bad class year and a bad time range
    #[allow(clippy::too_many_arguments)] // each one is a required field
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
            program_id: None,
            day,
            start_time,
            end_time,
            locked: false,
        })
    }

    /// Sets the program of the course, builder style
    pub fn for_program(mut self, program_id: Option<u32>) -> ScheduleEntry {
        self.program_id = program_id.filter(|id| *id > 0);
        self
    }

    /// Sets whether the lesson is locked, builder style
    pub fn with_locked(mut self, locked: bool) -> ScheduleEntry {
        self.locked = locked;
        self
    }

    pub fn is_locked(&self) -> bool {
        self.locked
    }

    pub fn program_id(&self) -> Option<u32> {
        self.program_id
    }

    /// True when this lesson's students and the given group can be the same
    /// people: the same department and year, and the same program, or one of
    /// the two is for the whole department.
    /// This is the only place the student group rule is written.
    pub fn shares_students_with(&self, department_id: u32, class_year: u32, program_id: Option<u32>) -> bool {
        self.department_id == department_id
            && self.class_year == class_year
            && (self.program_id.is_none() || program_id.is_none() || self.program_id == program_id)
    }

    // Getters only: a lesson is replaced, never changed in place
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
