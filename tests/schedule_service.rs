// Ported from ScheduleServiceTest.java
// The twelve acceptance scenarios T01 to T12 from section 9.1 of the plan.
// Every test builds its own DataStore, so no test can affect another one.
//
// Note on `.unwrap_err()`: it gives the Err message, and makes the test fail
// if the result was Ok. So one line both checks "was rejected" and gets the
// message to inspect.

mod common;

use common::{at, sample_store};
use timetable::model::{Classroom, Course, Department, RoomType, Teacher, Weekday};
use timetable::service::schedule_service::{self, add_entry, filter, list_sorted, remove_entry};

const MON: Weekday = Weekday::Monday;
const TUE: Weekday = Weekday::Tuesday;

/// T01 - a valid entry is saved and appears in the list
#[test]
fn t01_valid_entry_is_saved() {
    let mut store = sample_store();

    assert!(
        add_entry(&mut store, 1, 1, 1, MON, at(10), at(12)).is_ok(),
        "valid entry accepted"
    );
    assert_eq!(store.schedule().len(), 1, "entry is in the timetable");

    let saved = &store.schedule()[0];
    assert!(
        saved.department_id() == 1 && saved.class_year() == 1,
        "department and class year come from the course"
    );
}

/// T02 - the same teacher can't be in two lessons at the same time
#[test]
fn t02_teacher_conflict_rejected() {
    let mut store = sample_store();
    add_entry(&mut store, 1, 1, 1, MON, at(10), at(12)).unwrap();

    // course 3 is another class year, so only the teacher can clash here
    let problem = add_entry(&mut store, 3, 1, 4, MON, at(11), at(13)).unwrap_err();

    assert!(problem.starts_with("Teacher conflict"), "got: {problem}");
    assert_eq!(store.schedule().len(), 1, "rejected entry was not saved");
}

/// T03 - the same classroom can't hold two lessons at the same time
#[test]
fn t03_classroom_conflict_rejected() {
    let mut store = sample_store();
    add_entry(&mut store, 1, 1, 1, MON, at(10), at(12)).unwrap();

    // different teacher and different class year, so only the room can clash
    let problem = add_entry(&mut store, 3, 2, 1, MON, at(11), at(13)).unwrap_err();

    assert!(problem.starts_with("Classroom conflict"), "got: {problem}");
    assert_eq!(store.schedule().len(), 1, "rejected entry was not saved");
}

/// T04 - the same department and class year can't have two lessons at once
#[test]
fn t04_student_group_conflict_rejected() {
    let mut store = sample_store();
    add_entry(&mut store, 1, 1, 1, MON, at(10), at(12)).unwrap();

    // courses 1 and 2 are both department 1 year 1, different teacher and room
    let problem = add_entry(&mut store, 2, 2, 4, MON, at(11), at(13)).unwrap_err();

    assert!(
        problem.starts_with("Student group conflict"),
        "got: {problem}"
    );
    assert_eq!(store.schedule().len(), 1, "rejected entry was not saved");
}

/// T05 - a room smaller than the student count is rejected
#[test]
fn t05_capacity_too_small_rejected() {
    let mut store = sample_store();
    // course 2 has 30 students, classroom 2 holds 10
    let problem = add_entry(&mut store, 2, 1, 2, MON, at(10), at(12)).unwrap_err();

    assert!(problem.starts_with("Capacity problem"), "got: {problem}");
    assert!(store.schedule().is_empty(), "rejected entry was not saved");
}

/// T06 - a course that needs a projector can't use a room without one
#[test]
fn t06_missing_projector_rejected() {
    let mut store = sample_store();
    // course 1 needs a projector, the new classroom 5 is big enough but has none
    let room = Classroom::new(5, "A104", "A Blok", 1, 60, RoomType::Classroom, false).unwrap();
    store.add_classroom(room).unwrap();
    let problem = add_entry(&mut store, 1, 1, 5, MON, at(10), at(12)).unwrap_err();

    assert!(problem.starts_with("Equipment problem"), "got: {problem}");
    assert!(store.schedule().is_empty(), "rejected entry was not saved");
}

/// T07 - the room type must match what the course asks for
#[test]
fn t07_wrong_room_type_rejected() {
    let mut store = sample_store();
    // course 4 needs a computer lab, classroom 1 is an ordinary classroom
    let problem = add_entry(&mut store, 4, 1, 1, MON, at(10), at(12)).unwrap_err();

    assert!(problem.starts_with("Room type problem"), "got: {problem}");
    assert!(store.schedule().is_empty(), "rejected entry was not saved");
}

/// T08 - 10:00-11:00 and 11:00-12:00 are both accepted, touching is not a clash
#[test]
fn t08_adjacent_slots_accepted() {
    let mut store = sample_store();

    assert!(
        add_entry(&mut store, 1, 1, 1, MON, at(10), at(11)).is_ok(),
        "first lesson"
    );
    assert!(
        add_entry(&mut store, 2, 1, 1, MON, at(11), at(12)).is_ok(),
        "touching lesson accepted, same teacher and same room"
    );
    assert_eq!(store.schedule().len(), 2);
}

/// T09 - the end time must be after the start time
#[test]
fn t09_backwards_time_rejected() {
    let mut store = sample_store();

    assert!(
        add_entry(&mut store, 1, 1, 1, MON, at(12), at(10)).is_err(),
        "end before start"
    );
    assert!(
        add_entry(&mut store, 1, 1, 1, MON, at(12), at(12)).is_err(),
        "end equal to start"
    );
    assert!(store.schedule().is_empty(), "nothing was saved");
}

/// T10 - an unknown id gives a message instead of closing the program
#[test]
fn t10_unknown_id_rejected() {
    let mut store = sample_store();

    assert!(
        add_entry(&mut store, 99, 1, 1, MON, at(10), at(12)).is_err(),
        "unknown course"
    );
    assert!(
        add_entry(&mut store, 1, 99, 1, MON, at(10), at(12)).is_err(),
        "unknown teacher"
    );
    assert!(
        add_entry(&mut store, 1, 1, 99, MON, at(10), at(12)).is_err(),
        "unknown classroom"
    );
    assert!(
        remove_entry(&mut store, 99).is_err(),
        "removing an unknown entry"
    );
    assert!(store.schedule().is_empty(), "nothing was saved");
}

/// T11 - a second record with the same id or code is refused
#[test]
fn t11_duplicate_id_rejected() {
    let mut store = sample_store();

    let teacher = Teacher::new(1, 1, "Kopya", 10).unwrap();
    assert!(store.add_teacher(teacher).is_err(), "duplicate teacher id");

    let room = Classroom::new(9, "A101", "A Blok", 2, 30, RoomType::Classroom, false).unwrap();
    assert!(
        store.add_classroom(room).is_err(),
        "duplicate classroom code"
    );

    let course = Course::new(
        9,
        "YZM101",
        "Kopya",
        1,
        1,
        10,
        2,
        RoomType::Classroom,
        false,
    )
    .unwrap();
    assert!(store.add_course(course).is_err(), "duplicate course code");

    let department = Department::new(9, "YZM", "Kopya").unwrap();
    assert!(
        store.add_department(department).is_err(),
        "duplicate department code"
    );

    assert_eq!(store.teachers().len(), 2, "the original records survived");
    assert_eq!(store.classrooms().len(), 4);
    assert_eq!(store.courses().len(), 4);
    assert_eq!(store.departments().len(), 2);
}

/// T12 - the listing is filtered and sorted by day and then start time
#[test]
fn t12_filtered_and_sorted_listing() {
    let mut store = sample_store();
    // added out of order on purpose
    add_entry(&mut store, 3, 2, 4, TUE, at(9), at(11)).unwrap();
    add_entry(&mut store, 2, 1, 1, MON, at(13), at(15)).unwrap();
    add_entry(&mut store, 1, 1, 1, MON, at(9), at(11)).unwrap();

    let sorted = list_sorted(&store);
    assert_eq!(sorted.len(), 3, "three lessons are listed");
    assert!(
        sorted[0].day() == MON && sorted[2].day() == TUE,
        "Monday before Tuesday"
    );
    assert!(
        sorted[0].start_time() == at(9) && sorted[1].start_time() == at(13),
        "Monday lessons are sorted by start time"
    );

    // Java passed 0 / null for "don't filter". Rust passes None.
    assert_eq!(
        filter(&store, None, Some(1), None, None).len(),
        2,
        "by teacher"
    );
    assert_eq!(
        filter(&store, None, None, None, Some(TUE)).len(),
        1,
        "by day"
    );
    assert_eq!(
        filter(&store, None, None, Some(4), None).len(),
        1,
        "by classroom"
    );
    assert_eq!(
        filter(&store, Some(1), None, None, None).len(),
        3,
        "by department"
    );
    assert_eq!(
        filter(&store, None, None, None, None).len(),
        3,
        "no filters"
    );
}

/// Removing a lesson, and the conflict report on a healthy timetable
#[test]
fn extra_remove_and_conflict_report() {
    let mut store = sample_store();
    add_entry(&mut store, 1, 1, 1, MON, at(10), at(12)).unwrap();
    add_entry(&mut store, 3, 2, 4, MON, at(10), at(12)).unwrap();

    assert_eq!(store.schedule().len(), 2, "both lessons were accepted");
    assert!(
        schedule_service::find_conflicts(&store).is_empty(),
        "conflict report is empty when every rule passed"
    );

    assert!(
        store.remove_teacher(1).is_err(),
        "a teacher with lessons can't be deleted"
    );
    assert!(
        store.remove_classroom(1).is_err(),
        "a classroom with lessons can't be deleted"
    );
    assert!(
        store.remove_course(1).is_err(),
        "a course with lessons can't be deleted"
    );

    assert!(
        remove_entry(&mut store, 1).is_ok(),
        "removing a lesson works"
    );
    assert_eq!(store.schedule().len(), 1, "the timetable shrank");

    // the teacher and the room are both free again after the removal
    assert!(
        add_entry(&mut store, 2, 1, 1, MON, at(10), at(12)).is_ok(),
        "freed slot can be reused"
    );
    assert!(
        store.remove_teacher(1).is_err(),
        "teacher is busy again, so deleting is still refused"
    );
}

// New in the Rust version: describe() pads its columns the way String.format did
#[test]
fn describe_uses_names() {
    let mut store = sample_store();
    add_entry(&mut store, 1, 1, 1, MON, at(10), at(12)).unwrap();
    let line = schedule_service::describe(&store, &store.schedule()[0]);
    assert!(
        line.starts_with("[1] MONDAY    10:00-12:00 | YZM101 Programlamaya Giris"),
        "got: {line}"
    );
    assert!(
        line.contains("Ahmet Yilmaz") && line.ends_with("| 1. sinif"),
        "got: {line}"
    );
}
