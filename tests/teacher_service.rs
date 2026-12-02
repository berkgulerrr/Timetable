// Ported from TeacherServiceTest.java

mod common;

use common::{sample_departments, sample_teachers};
use timetable::model::Teacher;
use timetable::service::teacher_service;

/// Duplicate check finds taken ids and ignores free ones
#[test]
fn check_duplicate_id_works() {
    let teachers = sample_teachers();

    assert!(
        teacher_service::check_duplicate_id(&teachers, 2).is_err(),
        "finds taken id 2"
    );
    assert!(
        teacher_service::check_duplicate_id(&teachers, 99).is_ok(),
        "allows free id 99"
    );
    assert!(
        teacher_service::check_duplicate_id(&[], 1).is_ok(),
        "allows any id on an empty list"
    );
}

/// Department check finds existing departments and rejects unknown ones
#[test]
fn check_department_exists_works() {
    let departments = sample_departments();

    assert!(teacher_service::check_department_exists(&departments, 250).is_ok());
    assert!(teacher_service::check_department_exists(&departments, 300).is_ok());
    assert!(teacher_service::check_department_exists(&departments, 999).is_err());
    assert!(teacher_service::check_department_exists(&[], 250).is_err());
}

/// A valid teacher is accepted and actually lands in the list
#[test]
fn add_teacher_accepts() {
    let mut teachers = sample_teachers();
    let departments = sample_departments();
    let new_teacher = Teacher::new(4, 300, "y.k", 18).unwrap();
    // `new_teacher` is MOVED into the list below, so keep a copy to compare against.
    // (Java compared object identity with ==; after a move that question no longer exists.)
    let expected = new_teacher.clone();

    let result = teacher_service::add_teacher(&mut teachers, &departments, new_teacher);

    assert!(result.is_ok(), "accepts a valid teacher");
    assert_eq!(teachers.len(), 4, "grows the list to 4");
    assert_eq!(
        teacher_service::find_teacher(&teachers, 4),
        Some(&expected),
        "stores the teacher"
    );
}

/// Rejected adds return an Err AND leave the list untouched
#[test]
fn add_teacher_rejects() {
    let mut teachers = sample_teachers();
    let departments = sample_departments();

    // id 2 is already taken by "b.g"
    let duplicate = Teacher::new(2, 250, "copy", 30).unwrap();
    assert!(teacher_service::add_teacher(&mut teachers, &departments, duplicate).is_err());
    assert_eq!(
        teachers.len(),
        3,
        "rejected duplicate does not change the list"
    );
    assert_eq!(
        teacher_service::find_teacher(&teachers, 2)
            .unwrap()
            .full_name(),
        "b.g",
        "rejected duplicate does not overwrite the original"
    );

    // department 999 does not exist
    let ghost = Teacher::new(5, 999, "ghost", 20).unwrap();
    assert!(teacher_service::add_teacher(&mut teachers, &departments, ghost).is_err());
    assert_eq!(
        teachers.len(),
        3,
        "rejected department does not change the list"
    );
    assert!(
        teacher_service::find_teacher(&teachers, 5).is_none(),
        "rejected teacher is not findable"
    );
}

/// Find returns the right teacher, or None when there is no match
#[test]
fn find_teacher_works() {
    let teachers = sample_teachers();

    let found = teacher_service::find_teacher(&teachers, 3).expect("finds id 3");
    assert_eq!(found.full_name(), "e.r", "returns the correct teacher");
    // std::ptr::eq is Rust's version of Java's == on objects: same address?
    assert!(
        std::ptr::eq(found, &teachers[2]),
        "returns a reference into the list, not a copy"
    );
    assert!(
        teacher_service::find_teacher(&teachers, 99).is_none(),
        "None for a missing id"
    );
    assert!(
        teacher_service::find_teacher(&[], 1).is_none(),
        "None on an empty list"
    );
}

/// Remove deletes the right teacher and reports a missing one
#[test]
fn remove_teacher_works() {
    let mut teachers = sample_teachers();

    assert!(teacher_service::remove_teacher(&mut teachers, 2).is_ok());
    assert_eq!(teachers.len(), 2, "shrinks the list to 2");
    assert!(
        teacher_service::find_teacher(&teachers, 2).is_none(),
        "removed teacher is gone"
    );
    assert!(
        teacher_service::find_teacher(&teachers, 1).is_some()
            && teacher_service::find_teacher(&teachers, 3).is_some(),
        "keeps the other teachers"
    );

    assert!(
        teacher_service::remove_teacher(&mut teachers, 99).is_err(),
        "rejects a missing id"
    );
    assert_eq!(
        teachers.len(),
        2,
        "rejected remove does not change the list"
    );
}

/// List doesn't crash on an empty list and prints every teacher.
/// Run `cargo test -- --nocapture` to see the printed lines.
#[test]
fn list_teachers_works() {
    teacher_service::list_teachers(&[]);
    let teachers = sample_teachers();
    teacher_service::list_teachers(&teachers);
    // It only gets `&[Teacher]`, so it *can't* modify the list; the compiler guarantees
    // what Java had to test. Kept for parity:
    assert_eq!(teachers.len(), 3);
}
