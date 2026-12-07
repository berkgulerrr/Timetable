// The automatic timetable (backtracking).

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

/// The hours of a course spread over the week in lessons of at most 2 hours,
/// as before back-to-back lessons became the default
fn spread() -> Options {
    Options { keep_together: false, ..Options::default() }
}

/// Nothing is kept unless everything fits
fn whole() -> Options {
    Options { all_or_nothing: true, ..Options::default() }
}

#[test]
fn fills_every_missing_hour_without_conflicts() {
    let mut store = sample_store();
    // courses 1 and 2 are the same student group, courses 1 and 3 the same teacher
    let outcome = auto_schedule(
        &mut store,
        &[req(1, 1), req(2, 2), req(3, 1)],
        &spread(),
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

    auto_schedule(&mut store, &[req(1, 1), req(3, 2)], &spread()).unwrap();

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
        all_or_nothing: true,
        ..Options::default()
    };
    let problem = auto_schedule(&mut store, &[req(1, 1)], &tiny).unwrap_err();
    assert!(problem.starts_with("No complete timetable"), "got: {problem}");
    assert!(store.schedule().is_empty(), "nothing half done is kept");

    let problem = auto_schedule(&mut store, &[req(1, 1), req(1, 2)], &Options::default()).unwrap_err();
    assert!(problem.contains("requested twice"), "got: {problem}");

    // 18 hours fit teacher 1's 20 hour limit; a fourth 6 hour course does not
    store.add_course(Course::new(5, "YZM205", "Ek", 1, 4, 20, 6, RoomType::Classroom, false).unwrap()).unwrap();
    let problem = auto_schedule(&mut store, &[req(1, 1), req(2, 1), req(3, 1), req(5, 1)], &whole())
        .unwrap_err();
    assert!(problem.starts_with("Weekly hour limit"), "got: {problem}");

    // course 4 needs a computer lab for 50, the only lab holds 40
    let problem = auto_schedule(&mut store, &[req(4, 2)], &whole()).unwrap_err();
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

// ------------------------------------------------- back-to-back (the default)

fn lessons_of(store: &timetable::repository::DataStore, course_id: u32) -> Vec<(Weekday, u16, u16)> {
    let mut found: Vec<_> = store
        .schedule()
        .iter()
        .filter(|e| e.course_id() == course_id)
        .map(|e| (e.day(), e.start_time().hour(), e.end_time().hour()))
        .collect();
    found.sort();
    found
}

#[test]
fn a_course_is_kept_in_one_block_on_one_day() {
    let mut store = sample_store();
    let outcome = auto_schedule(&mut store, &[req(1, 1), req(2, 2), req(3, 1)], &Options::default()).unwrap();
    assert_eq!(outcome.added.len(), 3, "one 6 hour lesson per course");
    assert!(outcome.failed.is_empty() && outcome.split.is_empty(), "{outcome:?}");
    for course_id in [1, 2, 3] {
        let lessons = lessons_of(&store, course_id);
        assert_eq!(lessons.len(), 1, "course {course_id}: {lessons:?}");
        assert_eq!(lessons[0].2 - lessons[0].1, 6);
    }
    assert!(find_conflicts(&store).is_empty());
}

#[test]
fn the_missing_hours_go_right_after_the_course_s_own_lesson() {
    let mut store = sample_store();
    timetable::service::schedule_service::add_entry(&mut store, 1, 1, 1, Weekday::Wednesday, at(9), at(11)).unwrap();
    auto_schedule(&mut store, &[req(1, 1)], &Options::default()).unwrap();
    assert_eq!(
        lessons_of(&store, 1),
        [(Weekday::Wednesday, 9, 11), (Weekday::Wednesday, 11, 15)],
        "Wednesday 09:00-15:00 in one go"
    );
}

#[test]
fn a_course_that_can_t_stay_together_is_split() {
    let mut store = sample_store();
    // teacher 1 has lunch 12-13 every day, so no 6 hour stretch is free
    for (id, day) in Weekday::ALL[..5].iter().enumerate() {
        let lunch = Availability::new(id as u32 + 1, 1, AvailabilityKind::Unavailable, *day, at(12), at(13)).unwrap();
        store.add_availability(lunch).unwrap();
    }
    let outcome = auto_schedule(&mut store, &[req(1, 1)], &Options::default()).unwrap();
    assert!(outcome.failed.is_empty(), "{outcome:?}");
    assert_eq!(outcome.split, [1], "the course is reported as split");
    assert!(lessons_of(&store, 1).len() > 1);
    assert_eq!(remaining_minutes(&store, 1), 0);
    assert!(find_conflicts(&store).is_empty());
}

// ---------------------------------------------------------- partial results

#[test]
fn what_fits_is_placed_and_the_rest_is_reported_with_the_reason() {
    let mut store = sample_store();
    // 24 hours for teacher 1, whose limit is 20
    store.add_course(Course::new(5, "YZM205", "Ek", 1, 4, 20, 6, RoomType::Classroom, false).unwrap()).unwrap();
    // course 4 needs a computer lab for 50, the only lab holds 40
    let requests = [req(1, 1), req(2, 1), req(3, 1), req(5, 1), req(4, 2)];
    let outcome = auto_schedule(&mut store, &requests, &Options::default()).unwrap();

    let teacher_1: u32 = store.schedule().iter().filter(|e| e.teacher_id() == 1).map(|e| e.length_in_minutes()).sum();
    assert_eq!(teacher_1, 20 * 60, "teacher 1 is filled up to the limit");
    let over: u32 = outcome.failed.iter().filter(|f| f.teacher_id == 1).map(|f| f.minutes).sum();
    assert_eq!(over, 4 * 60, "the 4 hours over the limit are reported");
    assert!(outcome.failed.iter().filter(|f| f.teacher_id == 1).all(|f| f.reason.contains("weekly limit")), "{outcome:?}");
    let lab = outcome.failed.iter().find(|f| f.course_id == 4).expect("course 4 is reported");
    assert!(lab.reason.starts_with("No classroom fits"), "{}", lab.reason);
    assert_eq!(lab.minutes, 6 * 60);
    assert!(find_conflicts(&store).is_empty());
}

#[test]
fn a_full_day_is_reported_as_no_common_free_time() {
    let mut store = sample_store();
    let one_day = Options { days: vec![Weekday::Monday], ..Options::default() };
    // courses 1 and 2 have the same students: 12 hours in an 8 hour day
    let outcome = auto_schedule(&mut store, &[req(1, 1), req(2, 2)], &one_day).unwrap();
    let missing: u32 = outcome.failed.iter().map(|f| f.minutes).sum();
    let placed: u32 = store.schedule().iter().map(|e| e.length_in_minutes()).sum();
    assert_eq!(placed + missing, 12 * 60, "{outcome:?}");
    assert!(placed >= 8 * 60 - 60, "the day is (nearly) filled: {placed}");
    assert!(outcome.failed.iter().all(|f| f.reason.contains("no common free")), "{outcome:?}");
    assert!(find_conflicts(&store).is_empty());
}

// ------------------------------------------------------------ locked lessons

#[test]
fn a_rebuild_places_unlocked_lessons_again_around_the_locked_ones() {
    use timetable::service::schedule_service::{add_entry, set_locked};
    let mut store = sample_store();
    add_entry(&mut store, 1, 1, 1, Weekday::Tuesday, at(9), at(11)).unwrap(); // id 1, locked below
    add_entry(&mut store, 1, 1, 1, Weekday::Friday, at(15), at(17)).unwrap(); // id 2
    set_locked(&mut store, 1, true).unwrap();

    let rebuild = Options { replace_unlocked: true, ..Options::default() };
    let outcome = auto_schedule(&mut store, &[req(1, 1)], &rebuild).unwrap();
    assert_eq!(outcome.removed, [2]);
    let locked = store.find_schedule_entry(1).unwrap();
    assert!(locked.is_locked());
    assert_eq!((locked.day(), locked.start_time()), (Weekday::Tuesday, at(9)), "the locked lesson stayed");
    assert_eq!(
        lessons_of(&store, 1),
        [(Weekday::Tuesday, 9, 11), (Weekday::Tuesday, 11, 15)],
        "the other 4 hours were placed again, back to back with the locked lesson"
    );

    // a rebuild that can't place everything changes nothing
    let before = store.schedule().to_vec();
    let tiny = Options { days: vec![Weekday::Monday], day_end: at(10), ..rebuild };
    assert!(auto_schedule(&mut store, &[req(1, 1)], &tiny).is_err());
    assert_eq!(store.schedule(), &before[..]);
}
