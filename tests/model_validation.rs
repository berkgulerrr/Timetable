// Ported from ModelValidationTest.java
// Checks that the models refuse bad data in `new`, so an object that exists is
// always a valid one. Teacher has its own file, teacher.rs.
//
// Java's checkRejected(...) caught IllegalArgumentException.
// In Rust, `new` returns a Result, so the test is simply `.is_err()`.
//
// Dropped from the Java version because the compiler now rules them out:
//   - null room type, null day, null RoomType.parse input (no null in Rust)
//   - negative capacity (capacity is a u32, which can't be negative)

mod common;

use common::at;
use timetable::model::{Classroom, Course, Department, RoomType, ScheduleEntry, Time, Weekday};

const MON: Weekday = Weekday::Monday;
const TUE: Weekday = Weekday::Tuesday;

#[test]
fn department_rules() {
    assert!(
        Department::new(0, "YZM", "Yazilim").is_err(),
        "id [0] rejected"
    );
    assert!(
        Department::new(1, "  ", "Yazilim").is_err(),
        "blank code rejected"
    );
    assert!(
        Department::new(1, "YZM", "").is_err(),
        "blank name rejected"
    );
    assert_eq!(Department::new(1, "YZM", "Yazilim").unwrap().code(), "YZM");
}

#[test]
fn classroom_rules() {
    let c = RoomType::Classroom;
    assert!(
        Classroom::new(0, "A101", "A Blok", 1, 30, c, true).is_err(),
        "id [0] rejected"
    );
    assert!(
        Classroom::new(1, "", "A Blok", 1, 30, c, true).is_err(),
        "blank code rejected"
    );
    assert!(
        Classroom::new(1, "A101", "   ", 1, 30, c, true).is_err(),
        "blank building rejected"
    );
    assert!(
        Classroom::new(1, "A101", "A Blok", 1, 0, c, true).is_err(),
        "capacity [0] rejected"
    );
    assert!(
        Classroom::new(1, "A101", "A Blok", 99, 30, c, true).is_err(),
        "floor [99] rejected"
    );

    let room = Classroom::new(1, " A101 ", " A Blok ", 0, 30, RoomType::Laboratory, false).unwrap();
    assert_eq!(room.code(), "A101", "trims the code");
    assert_eq!(room.floor(), 0, "floor [0] is allowed");
    assert!(!room.has_projector(), "keeps the projector answer");
}

#[test]
fn course_rules() {
    let c = RoomType::Classroom;
    assert!(
        Course::new(0, "YZM101", "Giris", 1, 1, 30, 3, c, true).is_err(),
        "id [0]"
    );
    assert!(
        Course::new(1, "", "Giris", 1, 1, 30, 3, c, true).is_err(),
        "blank code"
    );
    assert!(
        Course::new(1, "YZM101", "Giris", 1, 0, 30, 3, c, true).is_err(),
        "class year [0]"
    );
    assert!(
        Course::new(1, "YZM101", "Giris", 1, 5, 30, 3, c, true).is_err(),
        "class year [5]"
    );
    assert!(
        Course::new(1, "YZM101", "Giris", 1, 1, 0, 3, c, true).is_err(),
        "student count [0]"
    );
    assert!(
        Course::new(1, "YZM101", "Giris", 1, 1, 30, 0, c, true).is_err(),
        "weekly hours [0]"
    );
    assert!(
        Course::new(1, "YZM101", "Giris", 0, 1, 30, 3, c, true).is_err(),
        "department id [0]"
    );

    let course = Course::new(
        1,
        "YZM101",
        "Giris",
        1,
        Course::MAX_CLASS_YEAR,
        30,
        Course::MAX_WEEKLY_HOURS,
        RoomType::ComputerLab,
        true,
    )
    .unwrap();
    assert_eq!(
        course.class_year(),
        Course::MAX_CLASS_YEAR,
        "accepts the highest class year"
    );
    assert_eq!(
        course.weekly_hours(),
        Course::MAX_WEEKLY_HOURS,
        "accepts the highest weekly hours"
    );
}

#[test]
fn schedule_entry_rules() {
    assert!(
        ScheduleEntry::new(0, 1, 1, 1, 1, 1, MON, at(10), at(12)).is_err(),
        "id [0]"
    );
    assert!(
        ScheduleEntry::new(1, 1, 1, 1, 1, 9, MON, at(10), at(12)).is_err(),
        "class year [9]"
    );
    assert!(
        ScheduleEntry::new(1, 1, 1, 1, 1, 1, MON, at(12), at(10)).is_err(),
        "backwards time"
    );

    let half_past_eleven = Time::new(11, 30).unwrap();
    let entry = ScheduleEntry::new(1, 1, 1, 1, 1, 1, MON, at(10), half_past_eleven).unwrap();
    assert_eq!(entry.length_in_minutes(), 90, "counts its own minutes");
    assert!(
        entry.clashes_with(MON, at(11), at(12)),
        "clashes with an overlapping range"
    );
    assert!(
        !entry.clashes_with(MON, half_past_eleven, at(13)),
        "no clash with a touching range"
    );
    assert!(
        !entry.clashes_with(TUE, at(10), at(11)),
        "no clash on another day"
    );
}

#[test]
fn room_type_parsing() {
    assert_eq!(
        RoomType::parse("2"),
        Some(RoomType::Laboratory),
        "parses a menu number"
    );
    assert_eq!(
        RoomType::parse("computer_lab"),
        Some(RoomType::ComputerLab),
        "parses a name"
    );
    assert_eq!(
        RoomType::parse("  CLASSROOM  "),
        Some(RoomType::Classroom),
        "ignores spaces"
    );
    assert_eq!(RoomType::parse("banyo"), None, "None for junk");
    assert_eq!(
        RoomType::Classroom.label(),
        "Derslik",
        "has a Turkish label"
    );
}

// New in the Rust version: Time replaces java.time.LocalTime, so it gets its own tests
#[test]
fn time_parsing() {
    assert_eq!(Time::parse("10:00"), Time::new(10, 0));
    assert_eq!(Time::parse("09:05").unwrap().to_string(), "09:05");
    assert_eq!(
        Time::parse("9:00"),
        None,
        "needs two digits, like LocalTime.parse"
    );
    assert_eq!(Time::parse("24:00"), None, "hour out of range");
    assert_eq!(Time::parse("10:60"), None, "minute out of range");
    assert_eq!(Time::parse("ab:cd"), None, "not numbers");
    assert_eq!(Time::parse("+1:00"), None, "a sign is not a digit");
    assert!(at(9) < at(10), "times compare by clock order");
}
