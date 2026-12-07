// Holds every record of the program while it is running.
//
// The getters return `&[T]`, a read-only borrowed view (a "slice"), so callers
// can't change the lists; every change goes through a method that checks it.
// Next to the lists the store keeps an index (repository/index.rs), so
// finding a record by id or the lessons of a teacher on a day doesn't scan
// everything.

mod index;

use crate::model::{
    Availability, AvailabilityKind, ChangeRecord, ChangeRequest, Classroom, Course, Department, Faculty, PendingChange,
    Program, Role, ScheduleEntry, Teacher, User, Weekday, now_unix,
};
use crate::service::{classroom_service, course_service, department_service, teacher_service};
use index::{AvailabilityIndex, Ids, ScheduleIndex};

use std::collections::HashMap;

// `Default` gives every field its empty value (an empty Vec), so `new` is one line.
// `Clone` lets the automatic scheduler and the approval
// workflow try changes on a copy and keep the copy only if everything worked.
#[derive(Debug, Default, Clone)]
pub struct DataStore {
    faculties: Vec<Faculty>,
    departments: Vec<Department>,
    programs: Vec<Program>,
    teachers: Vec<Teacher>,
    courses: Vec<Course>,
    classrooms: Vec<Classroom>,
    schedule: Vec<ScheduleEntry>,
    availability: Vec<Availability>,
    users: Vec<User>,
    history: Vec<ChangeRecord>,
    pending: Vec<PendingChange>,
    index: Index,
}

/// Kept in step with the lists by every method that changes them
#[derive(Debug, Default, Clone)]
struct Index {
    faculties: Ids,
    departments: Ids,
    programs: Ids,
    teachers: Ids,
    courses: Ids,
    classrooms: Ids,
    // codes in lower case -> id; the code must be unique (case does not matter)
    department_codes: HashMap<String, u32>,
    course_codes: HashMap<String, u32>,
    classroom_codes: HashMap<String, u32>,
    schedule: ScheduleIndex,
    availability: AvailabilityIndex,
}

/// What still uses a record that is about to be removed.
#[derive(Clone, Copy)]
enum UsedBy {
    Teacher,
    Course,
    Classroom,
}

impl DataStore {
    pub fn new() -> DataStore {
        DataStore::default()
    }

    // Read-only views, safe to hand to the menu for printing
    pub fn faculties(&self) -> &[Faculty] {
        &self.faculties
    }

    pub fn departments(&self) -> &[Department] {
        &self.departments
    }

    pub fn programs(&self) -> &[Program] {
        &self.programs
    }

    pub fn teachers(&self) -> &[Teacher] {
        &self.teachers
    }

    pub fn courses(&self) -> &[Course] {
        &self.courses
    }

    pub fn classrooms(&self) -> &[Classroom] {
        &self.classrooms
    }

    pub fn schedule(&self) -> &[ScheduleEntry] {
        &self.schedule
    }

    pub fn availability(&self) -> &[Availability] {
        &self.availability
    }

    pub fn users(&self) -> &[User] {
        &self.users
    }

    pub fn history(&self) -> &[ChangeRecord] {
        &self.history
    }

    pub fn pending(&self) -> &[PendingChange] {
        &self.pending
    }

    // -------------------------------------------------------------- faculties

    /// Ids and codes (case does not matter) must be unique
    pub fn add_faculty(&mut self, faculty: Faculty) -> Result<(), String> {
        if self.find_faculty(faculty.id()).is_some() {
            return Err(format!("A faculty with the id [{}] already exists.", faculty.id()));
        }
        if let Some(other) = self
            .faculties
            .iter()
            .find(|f| f.code().eq_ignore_ascii_case(faculty.code()))
        {
            return Err(format!("A faculty with the code [{}] already exists.", other.code()));
        }
        self.index.faculties.pushed(faculty.id(), self.faculties.len());
        self.faculties.push(faculty);
        Ok(())
    }

    /// A faculty can't be deleted while a department is still in it
    pub fn remove_faculty(&mut self, id: u32) -> Result<(), String> {
        if self.departments.iter().any(|d| d.faculty_id() == Some(id)) {
            return Err(format!(
                "Faculty [{id}] still has departments, move or remove them first."
            ));
        }
        let index = self
            .faculties
            .iter()
            .position(|f| f.id() == id)
            .ok_or_else(|| format!("Faculty with the id [{id}] was not found."))?;
        self.faculties.remove(index);
        self.index.faculties = Ids::of(self.faculties.iter().map(Faculty::id));
        Ok(())
    }

    pub fn find_faculty(&self, id: u32) -> Option<&Faculty> {
        self.index.faculties.position(id).map(|i| &self.faculties[i])
    }

    // ------------------------------------------------------------ departments

    // `department` is moved in: after this call the caller no longer owns it,
    // the store does.
    pub fn add_department(&mut self, department: Department) -> Result<(), String> {
        self.check_faculty(department.faculty_id())?;
        let id = department.id();
        // the service's checks get only the record that could match, so its
        // messages are kept without scanning the whole list
        department_service::check_duplicate_id(one(self.find_department(id)), id)?;
        let code = department.code().to_lowercase();
        let same_code = self.index.department_codes.get(&code).and_then(|&other| self.find_department(other));
        department_service::check_duplicate_code(one(same_code), department.code())?;
        self.index.departments.pushed(id, self.departments.len());
        self.index.department_codes.insert(code, id);
        self.departments.push(department);
        Ok(())
    }

    /// Moves a department to another faculty, or out of any (None).
    /// Nothing else depends on it: teachers and courses keep their department.
    pub fn set_department_faculty(&mut self, department_id: u32, faculty_id: Option<u32>) -> Result<(), String> {
        self.check_faculty(faculty_id)?;
        self.departments
            .iter_mut()
            .find(|d| d.id() == department_id)
            .ok_or_else(|| format!("Department with the id [{department_id}] was not found."))?
            .set_faculty_id(faculty_id);
        Ok(())
    }

    /// Err when a faculty is given but doesn't exist
    fn check_faculty(&self, faculty_id: Option<u32>) -> Result<(), String> {
        match faculty_id {
            Some(id) if self.find_faculty(id).is_none() => {
                Err(format!("Faculty with the id [{id}] was not found."))
            }
            _ => Ok(()),
        }
    }

    /// A department can't be deleted while a program, a teacher or a course
    /// still uses it
    pub fn remove_department(&mut self, id: u32) -> Result<(), String> {
        if self.programs.iter().any(|p| p.department_id() == id) {
            return Err(format!(
                "Department [{id}] still has programs, remove them first."
            ));
        }
        if self.teachers.iter().any(|t| t.department_id() == id) {
            return Err(format!(
                "Department [{id}] still has teachers, remove them first."
            ));
        }
        if self.courses.iter().any(|c| c.department_id() == id) {
            return Err(format!(
                "Department [{id}] still has courses, remove them first."
            ));
        }
        department_service::remove_department(&mut self.departments, id)?;
        self.index.departments = Ids::of(self.departments.iter().map(Department::id));
        self.index.department_codes = codes(self.departments.iter().map(|d| (d.code(), d.id())));
        Ok(())
    }

    pub fn find_department(&self, id: u32) -> Option<&Department> {
        self.index.departments.position(id).map(|i| &self.departments[i])
    }

    // --------------------------------------------------------------- programs

    /// The department must exist; ids and codes must be unique
    pub fn add_program(&mut self, program: Program) -> Result<(), String> {
        if self.find_program(program.id()).is_some() {
            return Err(format!("A program with the id [{}] already exists.", program.id()));
        }
        if let Some(other) = self
            .programs
            .iter()
            .find(|p| p.code().eq_ignore_ascii_case(program.code()))
        {
            return Err(format!("A program with the code [{}] already exists.", other.code()));
        }
        if self.find_department(program.department_id()).is_none() {
            return Err(format!(
                "Department with the id [{}] was not found.",
                program.department_id()
            ));
        }
        self.index.programs.pushed(program.id(), self.programs.len());
        self.programs.push(program);
        Ok(())
    }

    /// A program can't be deleted while a course still belongs to it
    pub fn remove_program(&mut self, id: u32) -> Result<(), String> {
        if self.courses.iter().any(|c| c.program_id() == Some(id)) {
            return Err(format!(
                "Program [{id}] still has courses, move or remove them first."
            ));
        }
        let index = self
            .programs
            .iter()
            .position(|p| p.id() == id)
            .ok_or_else(|| format!("Program with the id [{id}] was not found."))?;
        self.programs.remove(index);
        self.index.programs = Ids::of(self.programs.iter().map(Program::id));
        Ok(())
    }

    pub fn find_program(&self, id: u32) -> Option<&Program> {
        self.index.programs.position(id).map(|i| &self.programs[i])
    }

    /// The programs of one department
    pub fn programs_of(&self, department_id: u32) -> Vec<&Program> {
        self.programs
            .iter()
            .filter(|p| p.department_id() == department_id)
            .collect()
    }

    /// Err when a program is given but doesn't exist or is in another department
    fn check_program(&self, department_id: u32, program_id: Option<u32>) -> Result<(), String> {
        let Some(id) = program_id else {
            return Ok(());
        };
        let program = self
            .find_program(id)
            .ok_or_else(|| format!("Program with the id [{id}] was not found."))?;
        if program.department_id() != department_id {
            return Err(format!(
                "Program [{}] belongs to department [{}], not to department [{department_id}].",
                program.code(),
                program.department_id()
            ));
        }
        Ok(())
    }

    // --------------------------------------------------------------- teachers

    pub fn add_teacher(&mut self, teacher: Teacher) -> Result<(), String> {
        // Borrowing one field mutably and another immutably at the same time is
        // fine: the compiler can see they are different fields.
        let id = teacher.id();
        teacher_service::check_duplicate_id(one(self.find_teacher(id)), id)?;
        let department = teacher.department_id();
        teacher_service::check_department_exists(one(self.find_department(department)), department)?;
        self.index.teachers.pushed(id, self.teachers.len());
        self.teachers.push(teacher);
        Ok(())
    }

    /// A teacher can't be deleted while they still have lessons on the timetable.
    /// Their availability blocks belong to them, so those go too.
    pub fn remove_teacher(&mut self, id: u32) -> Result<(), String> {
        let lessons = self.count_schedule(UsedBy::Teacher, id);
        if lessons > 0 {
            return Err(format!(
                "Teacher [{id}] still has {lessons} scheduled lesson(s), remove them from the timetable first."
            ));
        }
        teacher_service::remove_teacher(&mut self.teachers, id)?;
        self.index.teachers = Ids::of(self.teachers.iter().map(Teacher::id));
        self.availability.retain(|a| a.teacher_id() != id);
        self.reindex_availability();
        Ok(())
    }

    pub fn find_teacher(&self, id: u32) -> Option<&Teacher> {
        self.index.teachers.position(id).map(|i| &self.teachers[i])
    }

    // ---------------------------------------------------------------- courses

    pub fn add_course(&mut self, course: Course) -> Result<(), String> {
        self.check_program(course.department_id(), course.program_id())?;
        let id = course.id();
        course_service::check_duplicate_id(one(self.find_course(id)), id)?;
        let code = course.code().to_lowercase();
        let same_code = self.index.course_codes.get(&code).and_then(|&other| self.find_course(other));
        course_service::check_duplicate_code(one(same_code), course.code())?;
        let department = course.department_id();
        course_service::check_department_exists(one(self.find_department(department)), department)?;
        self.index.courses.pushed(id, self.courses.len());
        self.index.course_codes.insert(code, id);
        self.courses.push(course);
        Ok(())
    }

    /// Moves a course to another program of its department, or to the whole
    /// department (None). Its lessons on the timetable move with it, so the
    /// student groups stay right; a move that would make two lessons of the
    /// same students overlap is refused.
    pub fn set_course_program(&mut self, course_id: u32, program_id: Option<u32>) -> Result<(), String> {
        let course = self
            .find_course(course_id)
            .ok_or_else(|| format!("Course with the id [{course_id}] was not found."))?;
        self.check_program(course.department_id(), program_id)?;

        // the course's lessons as they would be after the move
        let moved: Vec<ScheduleEntry> = self
            .schedule
            .iter()
            .filter(|e| e.course_id() == course_id)
            .map(|e| e.clone().for_program(program_id))
            .collect();
        for lesson in &moved {
            if let Some(other) = self.schedule.iter().find(|o| {
                o.course_id() != course_id
                    && o.shares_students_with(lesson.department_id(), lesson.class_year(), lesson.program_id())
                    && o.clashes_with(lesson.day(), lesson.start_time(), lesson.end_time())
            }) {
                return Err(format!(
                    "Student group conflict: after the move, schedule entry [{}] would overlap entry [{}].",
                    lesson.id(),
                    other.id()
                ));
            }
        }

        for entry in self.schedule.iter_mut().filter(|e| e.course_id() == course_id) {
            *entry = entry.clone().for_program(program_id);
        }
        self.courses
            .iter_mut()
            .find(|c| c.id() == course_id)
            .expect("found above")
            .set_program_id(program_id);
        Ok(())
    }

    /// The course with this code, upper or lower case alike
    pub fn find_course_by_code(&self, code: &str) -> Option<&Course> {
        self.index
            .course_codes
            .get(&code.trim().to_lowercase())
            .and_then(|&id| self.find_course(id))
    }

    /// A new number of students for a course, e.g. from the registrations in
    /// the student information system. The lessons already on the timetable
    /// stay where they are; `rooms_too_small` lists the ones whose room no
    /// longer seats everybody.
    pub fn set_course_student_count(&mut self, course_id: u32, student_count: u32) -> Result<(), String> {
        let position = self
            .index
            .courses
            .position(course_id)
            .ok_or_else(|| format!("Course with the id [{course_id}] was not found."))?;
        self.courses[position].set_student_count(student_count)
    }

    /// Lessons of the course held in a room with fewer seats than the course
    /// has students
    pub fn rooms_too_small(&self, course_id: u32) -> Vec<&ScheduleEntry> {
        let Some(course) = self.find_course(course_id) else {
            return Vec::new();
        };
        self.lessons_of_course(course_id)
            .filter(|e| {
                self.find_classroom(e.classroom_id())
                    .is_some_and(|room| room.capacity() < course.student_count())
            })
            .collect()
    }

    /// A course can't be deleted while it still has lessons on the timetable
    pub fn remove_course(&mut self, id: u32) -> Result<(), String> {
        let lessons = self.count_schedule(UsedBy::Course, id);
        if lessons > 0 {
            return Err(format!(
                "Course [{id}] still has {lessons} scheduled lesson(s), remove them from the timetable first."
            ));
        }
        course_service::remove_course(&mut self.courses, id)?;
        self.index.courses = Ids::of(self.courses.iter().map(Course::id));
        self.index.course_codes = codes(self.courses.iter().map(|c| (c.code(), c.id())));
        Ok(())
    }

    pub fn find_course(&self, id: u32) -> Option<&Course> {
        self.index.courses.position(id).map(|i| &self.courses[i])
    }

    // ------------------------------------------------------------- classrooms

    pub fn add_classroom(&mut self, classroom: Classroom) -> Result<(), String> {
        let id = classroom.id();
        classroom_service::check_duplicate_id(one(self.find_classroom(id)), id)?;
        let code = classroom.code().to_lowercase();
        let same_code = self.index.classroom_codes.get(&code).and_then(|&other| self.find_classroom(other));
        classroom_service::check_duplicate_code(one(same_code), classroom.code())?;
        self.index.classrooms.pushed(id, self.classrooms.len());
        self.index.classroom_codes.insert(code, id);
        self.classrooms.push(classroom);
        Ok(())
    }

    /// A classroom can't be deleted while it still has lessons on the timetable
    pub fn remove_classroom(&mut self, id: u32) -> Result<(), String> {
        let lessons = self.count_schedule(UsedBy::Classroom, id);
        if lessons > 0 {
            return Err(format!(
                "Classroom [{id}] still has {lessons} scheduled lesson(s), remove them from the timetable first."
            ));
        }
        classroom_service::remove_classroom(&mut self.classrooms, id)?;
        self.index.classrooms = Ids::of(self.classrooms.iter().map(Classroom::id));
        self.index.classroom_codes = codes(self.classrooms.iter().map(|c| (c.code(), c.id())));
        Ok(())
    }

    pub fn find_classroom(&self, id: u32) -> Option<&Classroom> {
        self.index.classrooms.position(id).map(|i| &self.classrooms[i])
    }

    /// Counts how many timetable lessons use the given teacher, course or classroom
    fn count_schedule(&self, what: UsedBy, id: u32) -> usize {
        let index = &self.index.schedule;
        match what {
            UsedBy::Course => index.of_course(id).len(),
            UsedBy::Teacher => Weekday::ALL.iter().map(|&d| index.of_teacher(id, d).len()).sum(),
            UsedBy::Classroom => Weekday::ALL.iter().map(|&d| index.in_room(id, d).len()).sum(),
        }
    }

    // -------------------------------------------------------------- timetable

    /// schedule_service runs the checks before calling this.
    /// Loading a saved file uses it too, after checking the id is free.
    pub fn add_schedule_entry(&mut self, entry: ScheduleEntry) {
        self.index.schedule.add(&entry, self.schedule.len());
        self.schedule.push(entry);
    }

    /// Removes one lesson from the timetable, false when the id is unknown
    pub fn remove_schedule_entry(&mut self, entry_id: u32) -> bool {
        let Some(position) = self.index.schedule.ids.position(entry_id) else {
            return false;
        };
        let entry = self.schedule.remove(position);
        self.index.schedule.remove(&entry);
        if position == self.schedule.len() {
            // the last one, as when the scheduler undoes its latest try
            self.index.schedule.ids.popped(entry_id);
        } else {
            // the lessons after it moved one place forward
            self.index.schedule.ids = Ids::of(self.schedule.iter().map(ScheduleEntry::id));
        }
        true
    }

    /// Locks or unlocks a lesson in place; false when the id is unknown.
    /// Nothing the index looks at changes.
    pub fn set_schedule_entry_locked(&mut self, entry_id: u32, locked: bool) -> bool {
        let Some(position) = self.index.schedule.ids.position(entry_id) else {
            return false;
        };
        let entry = self.schedule[position].clone().with_locked(locked);
        self.schedule[position] = entry;
        true
    }

    pub fn find_schedule_entry(&self, entry_id: u32) -> Option<&ScheduleEntry> {
        self.index.schedule.ids.position(entry_id).map(|i| &self.schedule[i])
    }

    /// The lessons with these ids (ids taken from the index)
    fn lessons<'a>(&'a self, ids: &'a [u32]) -> impl Iterator<Item = &'a ScheduleEntry> + Clone + 'a {
        ids.iter()
            .filter_map(move |&id| self.index.schedule.ids.position(id).map(|i| &self.schedule[i]))
    }

    /// The lessons of a teacher on one day
    pub fn lessons_of_teacher_on(&self, teacher_id: u32, day: Weekday) -> impl Iterator<Item = &ScheduleEntry> + Clone {
        self.lessons(self.index.schedule.of_teacher(teacher_id, day))
    }

    /// Every lesson of a teacher this week
    pub fn lessons_of_teacher(&self, teacher_id: u32) -> impl Iterator<Item = &ScheduleEntry> + Clone {
        Weekday::ALL
            .iter()
            .flat_map(move |&day| self.lessons_of_teacher_on(teacher_id, day))
    }

    /// The lessons in a classroom on one day
    pub fn lessons_in_room_on(&self, classroom_id: u32, day: Weekday) -> impl Iterator<Item = &ScheduleEntry> + Clone {
        self.lessons(self.index.schedule.in_room(classroom_id, day))
    }

    /// The lessons on one day that the students of this group may attend:
    /// same department and year, in the same program or for the whole
    /// department (see ScheduleEntry::shares_students_with)
    pub fn lessons_of_group_on(
        &self,
        department_id: u32,
        class_year: u32,
        program_id: Option<u32>,
        day: Weekday,
    ) -> impl Iterator<Item = &ScheduleEntry> + Clone {
        self.lessons(self.index.schedule.of_year(department_id, class_year, day))
            .filter(move |e| e.shares_students_with(department_id, class_year, program_id))
    }

    /// Every lesson of one course
    pub fn lessons_of_course(&self, course_id: u32) -> impl Iterator<Item = &ScheduleEntry> + Clone {
        self.lessons(self.index.schedule.of_course(course_id))
    }

    // ----------------------------------------------------------- availability

    /// Adds an unavailable or preferred block for a teacher.
    /// Refused when the teacher is unknown, when it overlaps another block of
    /// the same teacher, or when it would make an existing lesson illegal.
    pub fn add_availability(&mut self, block: Availability) -> Result<(), String> {
        let teacher_id = block.teacher_id();
        let (day, start, end) = (block.day(), block.start_time(), block.end_time());

        if self.find_availability(block.id()).is_some() {
            return Err(format!(
                "An availability block with the id [{}] already exists.",
                block.id()
            ));
        }
        if self.find_teacher(teacher_id).is_none() {
            return Err(format!("Teacher with the id [{teacher_id}] was not found."));
        }
        if let Some(other) = self
            .availability_of(teacher_id)
            .into_iter()
            .find(|a| a.overlaps(day, start, end))
        {
            return Err(format!(
                "Availability block overlaps block [{}] ({} {}-{}) of the same teacher.",
                other.id(),
                other.day(),
                other.start_time(),
                other.end_time()
            ));
        }
        if block.kind() == AvailabilityKind::Unavailable
            && let Some(lesson) = self
                .lessons_of_teacher_on(teacher_id, day)
                .find(|e| e.clashes_with(day, start, end))
        {
            return Err(format!(
                "Teacher [{teacher_id}] already teaches then (schedule entry [{}]), remove that lesson first.",
                lesson.id()
            ));
        }
        self.index
            .availability
            .add(block.id(), teacher_id, self.availability.len());
        self.availability.push(block);
        Ok(())
    }

    pub fn remove_availability(&mut self, id: u32) -> Result<(), String> {
        let index = self
            .index
            .availability
            .ids
            .position(id)
            .ok_or_else(|| format!("Availability block with the id [{id}] was not found."))?;
        self.availability.remove(index);
        self.reindex_availability();
        Ok(())
    }

    fn reindex_availability(&mut self) {
        self.index.availability =
            AvailabilityIndex::of(self.availability.iter().map(|a| (a.id(), a.teacher_id())));
    }

    pub fn find_availability(&self, id: u32) -> Option<&Availability> {
        self.index.availability.ids.position(id).map(|i| &self.availability[i])
    }

    /// The blocks of one teacher, in the order they were added
    pub fn availability_of(&self, teacher_id: u32) -> Vec<&Availability> {
        self.index
            .availability
            .of_teacher(teacher_id)
            .iter()
            .filter_map(|&id| self.find_availability(id))
            .collect()
    }

    // ------------------------------------------------------------------ users

    pub fn add_user(&mut self, user: User) -> Result<(), String> {
        if self.find_user(user.username()).is_some() {
            return Err(format!(
                "A user named [{}] already exists.",
                user.username()
            ));
        }
        self.users.push(user);
        Ok(())
    }

    /// The last admin can't be removed, otherwise nobody could approve anything
    pub fn remove_user(&mut self, username: &str) -> Result<(), String> {
        let wanted = username.trim().to_lowercase();
        let index = self
            .users
            .iter()
            .position(|u| u.username() == wanted)
            .ok_or_else(|| format!("User [{wanted}] was not found."))?;
        let admins = self.users.iter().filter(|u| u.role() == Role::Admin).count();
        if self.users[index].role() == Role::Admin && admins == 1 {
            return Err("The last admin can't be removed.".to_string());
        }
        self.users.remove(index);
        Ok(())
    }

    /// Case does not matter: "Admin" finds "admin"
    pub fn find_user(&self, username: &str) -> Option<&User> {
        let wanted = username.trim().to_lowercase();
        self.users.iter().find(|u| u.username() == wanted)
    }

    /// Gives the user a new password. Who may do this is decided in
    /// service/auth.rs; this only stores it.
    pub fn set_password(&mut self, username: &str, password: &str) -> Result<(), String> {
        let wanted = username.trim().to_lowercase();
        self.users
            .iter_mut()
            .find(|u| u.username() == wanted)
            .ok_or_else(|| format!("User [{wanted}] was not found."))?
            .set_password(password)
    }

    // ---------------------------------------------------------------- history

    /// Appends one line to the change history, stamped with the current time
    pub fn log(&mut self, username: &str, action: &str) {
        self.log_at(now_unix(), username, action);
    }

    /// Same as `log` with a given time. Used when loading a saved history.
    pub fn log_at(&mut self, timestamp: u64, username: &str, action: &str) {
        let seq = self.history.last().map_or(1, |r| r.seq() + 1);
        self.history
            .push(ChangeRecord::new(seq, timestamp, username, action));
    }

    // ---------------------------------------------------------------- pending

    /// Queues a change for approval and returns its id
    pub fn add_pending(&mut self, requested_by: &str, request: ChangeRequest) -> Result<u32, String> {
        let id = smallest_free_id(|id| self.find_pending(id).is_some());
        self.insert_pending(PendingChange::new(id, requested_by, request)?)?;
        Ok(id)
    }

    /// Puts an already built PendingChange back, keeping its id (used by loading)
    pub fn insert_pending(&mut self, change: PendingChange) -> Result<(), String> {
        if self.find_pending(change.id()).is_some() {
            return Err(format!(
                "A pending change with the id [{}] already exists.",
                change.id()
            ));
        }
        self.pending.push(change);
        Ok(())
    }

    /// Takes a pending change out of the queue and gives it back
    pub fn take_pending(&mut self, id: u32) -> Result<PendingChange, String> {
        let index = self
            .pending
            .iter()
            .position(|p| p.id() == id)
            .ok_or_else(|| format!("Pending change with the id [{id}] was not found."))?;
        Ok(self.pending.remove(index))
    }

    pub fn find_pending(&self, id: u32) -> Option<&PendingChange> {
        self.pending.iter().find(|p| p.id() == id)
    }

    // ------------------------------------------------------------- next ids
    // The smallest id from 1 up that is free, found in the index (binary search)

    pub fn next_schedule_entry_id(&self) -> u32 {
        self.index.schedule.ids.smallest_free()
    }

    pub fn next_faculty_id(&self) -> u32 {
        self.index.faculties.smallest_free()
    }

    pub fn next_department_id(&self) -> u32 {
        self.index.departments.smallest_free()
    }

    pub fn next_program_id(&self) -> u32 {
        self.index.programs.smallest_free()
    }

    pub fn next_teacher_id(&self) -> u32 {
        self.index.teachers.smallest_free()
    }

    pub fn next_course_id(&self) -> u32 {
        self.index.courses.smallest_free()
    }

    pub fn next_classroom_id(&self) -> u32 {
        self.index.classrooms.smallest_free()
    }

    pub fn next_availability_id(&self) -> u32 {
        self.index.availability.ids.smallest_free()
    }
}

/// The record found, as a list of zero or one, for the services' checks
fn one<T>(found: Option<&T>) -> &[T] {
    found.map_or(&[], std::slice::from_ref)
}

/// Lower-case code -> id
fn codes<'a>(records: impl Iterator<Item = (&'a str, u32)>) -> HashMap<String, u32> {
    records.map(|(code, id)| (code.to_lowercase(), id)).collect()
}

/// Finds the smallest id, starting at 1, for which `is_taken` says false
fn smallest_free_id(is_taken: impl Fn(u32) -> bool) -> u32 {
    let mut id = 1;
    while is_taken(id) {
        id += 1;
    }
    id
}
