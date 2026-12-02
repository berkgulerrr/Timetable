// Ported from TeacherRulesTest.java
//
// Dropped because the compiler now rules them out: null day, null time.

mod common;

use common::{at, entry};
use timetable::model::{ScheduleEntry, Teacher, Time, Weekday};
use timetable::service::{teacher_rules, teacher_service};

const MON: Weekday = Weekday::Monday;
const TUE: Weekday = Weekday::Tuesday;

fn sample_teachers() -> Vec<Teacher> {
    vec![
        Teacher::new(1, 250, "o.a", 25).unwrap(),
        Teacher::new(2, 250, "b.g", 20).unwrap(),
        Teacher::new(3, 300, "e.r", 4).unwrap(), // small limit on purpose
    ]
}

/// Entry 1 is teacher 1 on Monday 10:00-12:00, entry 2 is teacher 2 on Monday 09:00-10:00
fn sample_schedule() -> Vec<ScheduleEntry> {
    vec![
        entry(1, 101, 1, 501, 250, 2, MON, at(10), at(12)),
        entry(2, 102, 2, 502, 250, 1, MON, at(9), at(10)),
    ]
}

/// T02 - the same teacher can't be in two lessons at the same time
#[test]
fn teacher_time_conflict_rejected() {
    let mut schedule = sample_schedule(); // teacher 1: Mon 10-12
    let half_past_ten = Time::new(10, 30).unwrap();

    let free = |s: &[ScheduleEntry], day, start, end| {
        teacher_rules::check_teacher_free(s, 1, day, start, end)
    };

    assert!(
        free(&schedule, MON, at(10), at(12)).is_err(),
        "exact same slot"
    );
    assert!(
        free(&schedule, MON, at(11), at(13)).is_err(),
        "starting inside the old one"
    );
    assert!(
        free(&schedule, MON, at(9), at(11)).is_err(),
        "ending inside the old one"
    );
    assert!(
        free(&schedule, MON, half_past_ten, at(11)).is_err(),
        "fully inside the old one"
    );
    assert!(
        free(&schedule, MON, at(8), at(14)).is_err(),
        "fully covering the old one"
    );

    // A different classroom must not make the conflict disappear
    schedule.push(entry(3, 103, 1, 999, 300, 3, TUE, at(13), at(15)));
    assert!(
        free(&schedule, TUE, at(14), at(16)).is_err(),
        "same teacher, different classroom, same time still rejected"
    );
}

/// T08 - the end of one lesson may be the start of the next one
#[test]
fn adjacent_slots_accepted() {
    let schedule = sample_schedule();

    assert!(teacher_rules::check_teacher_free(&schedule, 1, MON, at(8), at(10)).is_ok());
    assert!(teacher_rules::check_teacher_free(&schedule, 1, MON, at(12), at(14)).is_ok());
}

/// Different day / different teacher / empty timetable are all free
#[test]
fn non_conflicting_slots_accepted() {
    let schedule = sample_schedule();

    assert!(
        teacher_rules::check_teacher_free(&schedule, 1, TUE, at(10), at(12)).is_ok(),
        "another day"
    );
    assert!(
        teacher_rules::check_teacher_free(&schedule, 3, MON, at(10), at(12)).is_ok(),
        "another teacher"
    );
    assert!(
        teacher_rules::check_teacher_free(&[], 1, MON, at(10), at(12)).is_ok(),
        "empty timetable"
    );
}

/// The teacher can't be booked over max_weekly_hours
#[test]
fn max_weekly_hours_enforced() {
    let teachers = sample_teachers();
    let small = &teachers[2]; // e.r, limit 4 hours
    let schedule = vec![entry(10, 101, 3, 501, 300, 2, MON, at(9), at(12))]; // 3h used
    let half_past_one = Time::new(13, 30).unwrap();

    assert!(
        teacher_rules::check_max_weekly_hours(small, &schedule, at(13), half_past_one).is_ok(),
        "under the limit"
    );
    assert!(
        teacher_rules::check_max_weekly_hours(small, &schedule, at(13), at(14)).is_ok(),
        "exactly on the limit"
    );
    assert!(
        teacher_rules::check_max_weekly_hours(small, &schedule, at(13), at(15)).is_err(),
        "one hour over"
    );

    // The full entry point reports the limit too, not only the clash
    assert!(
        teacher_rules::validate_teacher_for_assignment(&teachers, &schedule, 3, TUE, at(9), at(12))
            .is_err()
    );
    assert!(
        teacher_rules::validate_teacher_for_assignment(&teachers, &schedule, 3, TUE, at(9), at(10))
            .is_ok()
    );
}

/// T10 - an unknown or already deleted teacher doesn't crash the program
#[test]
fn missing_teacher_rejected() {
    let mut teachers = sample_teachers();
    let schedule = sample_schedule();

    assert!(
        teacher_rules::check_teacher_exists(&teachers, 99).is_err(),
        "unknown id rejected"
    );
    assert!(
        teacher_rules::check_teacher_exists(&teachers, 1).is_ok(),
        "existing id accepted"
    );
    assert!(
        teacher_rules::validate_teacher_for_assignment(
            &teachers,
            &schedule,
            99,
            TUE,
            at(9),
            at(10)
        )
        .is_err()
    );

    // Week 4 scenario: the teacher is deleted after already being scheduled
    teacher_service::remove_teacher(&mut teachers, 1).unwrap();
    assert!(
        teacher_rules::validate_teacher_for_assignment(&teachers, &schedule, 1, TUE, at(9), at(10))
            .is_err(),
        "deleted teacher can no longer be assigned"
    );
}

/// T09 - a backwards or empty time range is refused before anything else
#[test]
fn invalid_time_range_rejected() {
    let schedule = sample_schedule();

    assert!(
        teacher_rules::check_teacher_free(&schedule, 1, TUE, at(14), at(12)).is_err(),
        "end before start"
    );
    assert!(
        teacher_rules::check_teacher_free(&schedule, 1, TUE, at(14), at(14)).is_err(),
        "end equal to start"
    );
}

/// entries_of and assigned_minutes are used by the hour limit
#[test]
fn helper_methods_work() {
    let schedule = sample_schedule();

    assert_eq!(
        teacher_rules::entries_of(&schedule, 1).len(),
        1,
        "only that teacher's lessons"
    );
    assert!(
        teacher_rules::entries_of(&schedule, 99).is_empty(),
        "empty for an unknown teacher"
    );
    assert_eq!(
        teacher_rules::assigned_minutes(&schedule, 1),
        120,
        "10:00-12:00 is 120 minutes"
    );
    assert_eq!(
        teacher_rules::assigned_minutes(&schedule, 3),
        0,
        "0 for an unscheduled teacher"
    );

    // entries_of hands out a new Vec, clearing it leaves the real timetable alone
    let mut copy = teacher_rules::entries_of(&schedule, 1);
    copy.clear();
    assert_eq!(schedule.len(), 2);
}
