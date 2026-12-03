// The faculty -> department -> program hierarchy, and teachers who teach
// outside their own faculty.
//
// A teacher has one home department, but nothing ties their lessons to it: any
// teacher can be given a course of any department. The weekly hour limit and
// the "busy then" check already count every lesson of the teacher, whatever
// faculty it is in. This module answers the questions around that: which
// faculty a record is in, whether a teacher is visiting for a course, and
// how a teacher's hours are split between faculties.

use crate::repository::DataStore;

/// The faculty of a department, None when the department is unknown or not
/// in a faculty
pub fn faculty_of_department(store: &DataStore, department_id: u32) -> Option<u32> {
    store.find_department(department_id)?.faculty_id()
}

/// The faculty of the teacher's home department
pub fn home_faculty(store: &DataStore, teacher_id: u32) -> Option<u32> {
    faculty_of_department(store, store.find_teacher(teacher_id)?.department_id())
}

/// The faculty the course is taught for
pub fn course_faculty(store: &DataStore, course_id: u32) -> Option<u32> {
    faculty_of_department(store, store.find_course(course_id)?.department_id())
}

/// True when the teacher's home faculty and the course's faculty are both
/// known and differ: the teacher comes from another faculty for this course.
pub fn is_visiting(store: &DataStore, teacher_id: u32, course_id: u32) -> bool {
    match (home_faculty(store, teacher_id), course_faculty(store, course_id)) {
        (Some(home), Some(course)) => home != course,
        _ => false,
    }
}

/// True when the teacher's home department differs from the course's
pub fn is_outside_department(store: &DataStore, teacher_id: u32, course_id: u32) -> bool {
    match (store.find_teacher(teacher_id), store.find_course(course_id)) {
        (Some(t), Some(c)) => t.department_id() != c.department_id(),
        _ => false,
    }
}

/// The teacher's minutes on the timetable per faculty, largest first.
/// None is the faculty of lessons whose department is in no faculty.
pub fn minutes_by_faculty(store: &DataStore, teacher_id: u32) -> Vec<(Option<u32>, u32)> {
    let mut totals: Vec<(Option<u32>, u32)> = Vec::new();
    for e in store.schedule().iter().filter(|e| e.teacher_id() == teacher_id) {
        let faculty = faculty_of_department(store, e.department_id());
        match totals.iter_mut().find(|(f, _)| *f == faculty) {
            Some((_, minutes)) => *minutes += e.length_in_minutes(),
            None => totals.push((faculty, e.length_in_minutes())),
        }
    }
    totals.sort_by_key(|&(faculty, minutes)| (std::cmp::Reverse(minutes), faculty));
    totals
}

/// The faculties the teacher teaches in besides their home faculty
pub fn other_faculties(store: &DataStore, teacher_id: u32) -> Vec<u32> {
    let home = home_faculty(store, teacher_id);
    minutes_by_faculty(store, teacher_id)
        .into_iter()
        .filter_map(|(faculty, _)| faculty)
        .filter(|f| Some(*f) != home)
        .collect()
}

/// True when the lesson's department is in the given faculty
pub fn entry_in_faculty(store: &DataStore, department_id: u32, faculty_id: u32) -> bool {
    faculty_of_department(store, department_id) == Some(faculty_id)
}
