// Ported from TeacherTest.java
//
// Dropped because the compiler now rules them out:
//   - null name (no null in Rust)
//   - negative id, negative hours, negative departmentId (they are u32)

mod common;

use common::sample_teachers;
use timetable::model::Teacher;

/// Setters update the fields
#[test]
fn set_all() {
    let mut teachers = sample_teachers();
    let teacher = &mut teachers[0]; // Teacher(1, 250, "o.a", 25)

    teacher.set_full_name("p.d").unwrap();
    assert_eq!(teacher.full_name(), "p.d");

    teacher.set_department_id(300).unwrap();
    assert_eq!(teacher.department_id(), 300);

    teacher.set_max_weekly_hours(30).unwrap();
    assert_eq!(teacher.max_weekly_hours(), 30);
}

/// Getters return exactly the values given to `new`
#[test]
fn get_all() {
    let teachers = sample_teachers();
    let teacher = &teachers[1]; // Teacher(2, 250, "b.g", 20)

    assert_eq!(teacher.id(), 2);
    assert_eq!(teacher.department_id(), 250);
    assert_eq!(teacher.full_name(), "b.g");
    assert_eq!(teacher.max_weekly_hours(), 20);
}

/// Blank text is rejected and the old value survives
#[test]
fn blank_fields_rejected() {
    let mut teachers = sample_teachers();
    let teacher = &mut teachers[2]; // Teacher(3, 300, "e.r", 34)

    assert!(teacher.set_full_name("").is_err(), "blank name rejected");
    assert!(
        teacher.set_full_name("   ").is_err(),
        "whitespace name rejected"
    );
    assert_eq!(
        teacher.full_name(),
        "e.r",
        "rejected setter keeps old value"
    );
}

/// The hour setter rejects out-of-range values and keeps the old one
#[test]
fn invalid_hours_rejected() {
    let mut teachers = sample_teachers();
    let teacher = &mut teachers[0]; // max_weekly_hours = 25

    assert!(
        teacher.set_max_weekly_hours(65).is_err(),
        "hours [65] rejected"
    );
    assert!(
        teacher.set_max_weekly_hours(0).is_err(),
        "hours [0] rejected"
    );
    assert_eq!(
        teacher.max_weekly_hours(),
        25,
        "rejected setter keeps old value"
    );
}

/// The department id setter rejects 0 and keeps the old one
#[test]
fn invalid_department_id_rejected() {
    let mut teachers = sample_teachers();
    let teacher = &mut teachers[1]; // department_id = 250

    assert!(
        teacher.set_department_id(0).is_err(),
        "departmentId [0] rejected"
    );
    assert_eq!(
        teacher.department_id(),
        250,
        "rejected setter keeps old value"
    );
}

/// `new` rejects bad input and accepts the boundary values
#[test]
fn constructor_validation() {
    // rejections
    assert!(Teacher::new(0, 250, "o.a", 25).is_err(), "id [0] rejected");
    assert!(
        Teacher::new(1, 0, "o.a", 25).is_err(),
        "departmentId [0] rejected"
    );
    assert!(Teacher::new(1, 250, "", 25).is_err(), "blank name rejected");
    assert!(
        Teacher::new(1, 250, "o.a", 0).is_err(),
        "hours [0] rejected"
    );
    assert!(
        Teacher::new(1, 250, "o.a", Teacher::MAX_WEEKLY_HOURS + 1).is_err(),
        "hours [41] rejected"
    );

    // boundary values must be ACCEPTED (catches < vs <= mistakes)
    let min = Teacher::new(1, 250, "o.a", Teacher::MIN_WEEKLY_HOURS).unwrap();
    assert_eq!(min.max_weekly_hours(), Teacher::MIN_WEEKLY_HOURS);
    let max = Teacher::new(1, 250, "o.a", Teacher::MAX_WEEKLY_HOURS).unwrap();
    assert_eq!(max.max_weekly_hours(), Teacher::MAX_WEEKLY_HOURS);
    let min_id = Teacher::new(Teacher::MIN_ID, 250, "o.a", 25).unwrap();
    assert_eq!(min_id.id(), Teacher::MIN_ID);

    // name is trimmed, not rejected
    let trimmed = Teacher::new(1, 250, "  o.a  ", 25).unwrap();
    assert_eq!(trimmed.full_name(), "o.a");
}
