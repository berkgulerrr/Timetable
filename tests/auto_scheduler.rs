// New after v1.0: automatic timetable generation with backtracking
// (plan section 10.1).

mod common;

use common::{at, sample_store};
use timetable::model::{Availability, AvailabilityKind, Course, RoomType, Weekday};
use timetable::service::auto_scheduler::{Options, Request, auto_schedule, remaining_minutes};
use timetable::service::schedule_service::find_conflicts;

fn req(course_id: u32, teacher_id: u32) -> Request {
    Request {
        course_id,
        teacher_id,
    }
}

#[test]
fn fills_every_missing_hour_without_conflicts() {
    let mut store = sample_store();
    // courses 1 and 2 are the same student group, courses 1 and 3 the same teacher
    let outcome = auto_schedule(
        &mut store,
        &[req(1, 1), req(2, 2), req(3, 1)],
        &Options::default(),
    )
    .unwrap();

    assert_eq!(outcome.added.len(), 9, "three courses of 6 hours in 2 hour blocks");
    for course_id in [1, 2, 3] {
        assert_eq!(remaining_minutes(&store, course_id), 0, "course {course_id} is complete");
    }
    assert!(find_conflicts(&store).is_empty(), "{:?}", find_conflicts(&store));

    let course_1_days: std::collections::HashSet<_> = store
        .schedule()
        .iter()
        .filter(|e| e.course_id() == 1)
        .map(|e| e.day())
        .collect();
    assert_eq!(course_1_days.len(), 3, "a course is spread over different days");
}

#[test]
fn respects_unavailable_and_prefers_preferred_hours() {
    let mut store = sample_store();
    for (id, day) in [(1, Weekday::Monday), (2, Weekday::Tuesday), (3, Weekday::Wednesday), (4, Weekday::Thursday)] {
        let block = Availability::new(id, 1, AvailabilityKind::Unavailable, day, at(8), at(18)).unwrap();
        store.add_availability(block).unwrap();
    }
    let wish = Availability::new(5, 2, AvailabilityKind::Preferred, Weekday::Wednesday, at(13), at(15)).unwrap();
    store.add_availability(wish).unwrap();

    auto_schedule(&mut store, &[req(1, 1), req(3, 2)], &Options::default()).unwrap();

    assert!(
        store
            .schedule()
            .iter()
            .filter(|e| e.teacher_id() == 1)
            .all(|e| e.day() == Weekday::Friday),
        "teacher 1 is only free on Friday"
    );
    assert!(
        store.schedule().iter().any(|e| e.teacher_id() == 2
            && e.day() == Weekday::Wednesday
            && e.start_time() == at(13)),
        "teacher 2's preferred slot was used"
    );
}

#[test]
fn backtracks_out_of_a_dead_end() {
    let mut store = sample_store();
    // two one-hour courses of the same student group (department 2, year 1)
    for (id, code, projector) in [(5, "BLM101", true), (6, "BLM102", false)] {
        let course = Course::new(id, code, "Kisa ders", 2, 1, 30, 1, RoomType::Classroom, projector).unwrap();
        store.add_course(course).unwrap();
    }
    // teacher 1 would like 09:00, which sends course 5 there first...
    let wish = Availability::new(1, 1, AvailabilityKind::Preferred, Weekday::Monday, at(9), at(10)).unwrap();
    store.add_availability(wish).unwrap();
    // ...but teacher 2 can only teach course 6 at 09:00
    let off = Availability::new(2, 2, AvailabilityKind::Unavailable, Weekday::Monday, at(10), at(11)).unwrap();
    store.add_availability(off).unwrap();

    let options = Options {
        days: vec![Weekday::Monday],
        day_start: at(9),
        day_end: at(11),
        max_block_minutes: 60,
        ..Options::default()
    };
    let outcome = auto_schedule(&mut store, &[req(5, 1), req(6, 2)], &options).unwrap();

    let start_of = |course_id| {
        store
            .schedule()
            .iter()
            .find(|e| e.course_id() == course_id)
            .unwrap()
            .start_time()
    };
    assert_eq!(start_of(6), at(9), "course 6 got the only hour it could have");
    assert_eq!(start_of(5), at(10), "course 5 was moved off its preferred hour");
    assert!(outcome.attempts > 2, "a first choice had to be undone");
}

#[test]
fn impossible_requests_change_nothing() {
    let mut store = sample_store();
    let tiny = Options {
        days: vec![Weekday::Monday],
        day_start: at(9),
        day_end: at(12),
        ..Options::default()
    };
    let problem = auto_schedule(&mut store, &[req(1, 1)], &tiny).unwrap_err();
    assert!(problem.starts_with("No complete timetable"), "got: {problem}");
    assert!(store.schedule().is_empty(), "nothing half done is kept");

    let problem = auto_schedule(&mut store, &[req(1, 1), req(1, 2)], &Options::default()).unwrap_err();
    assert!(problem.contains("requested twice"), "got: {problem}");

    // 18 hours fit teacher 1's 20 hour limit; a fourth 6 hour course does not
    store.add_course(Course::new(5, "YZM205", "Ek", 1, 4, 20, 6, RoomType::Classroom, false).unwrap()).unwrap();
    let problem = auto_schedule(&mut store, &[req(1, 1), req(2, 1), req(3, 1), req(5, 1)], &Options::default())
        .unwrap_err();
    assert!(problem.starts_with("Weekly hour limit"), "got: {problem}");

    // course 4 needs a computer lab for 50, the only lab holds 40
    let problem = auto_schedule(&mut store, &[req(4, 2)], &Options::default()).unwrap_err();
    assert!(problem.starts_with("No classroom fits"), "got: {problem}");

    assert!(auto_schedule(&mut store, &[req(99, 1)], &Options::default()).is_err(), "unknown course");
    assert!(auto_schedule(&mut store, &[req(1, 99)], &Options::default()).is_err(), "unknown teacher");
    assert!(store.schedule().is_empty(), "still nothing was kept");
}

#[test]
fn only_the_missing_hours_are_added() {
    let mut store = sample_store();
    timetable::service::schedule_service::add_entry(&mut store, 1, 1, 1, Weekday::Monday, at(9), at(13))
        .unwrap();
    assert_eq!(remaining_minutes(&store, 1), 120);

    let outcome = auto_schedule(&mut store, &[req(1, 1)], &Options::default()).unwrap();
    assert_eq!(outcome.added.len(), 1, "one 2 hour block was missing");
    assert_eq!(remaining_minutes(&store, 1), 0);

    let outcome = auto_schedule(&mut store, &[req(1, 1)], &Options::default()).unwrap();
    assert!(outcome.added.is_empty(), "a complete course needs nothing");
}
