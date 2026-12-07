// The add-lesson form leaves out the courses, teachers and classrooms that
// can't be used; these are the reasons it uses.

mod common;

use common::{at, sample_store};
use timetable::model::{Availability, AvailabilityKind, Weekday};
use timetable::service::choices::{Slot, course_problem, room_problem, teacher_problem};
use timetable::service::schedule_service::add_entry;

fn monday(from: u16, to: u16) -> Option<Slot> {
    Slot::new(Weekday::Monday, at(from), at(to))
}

#[test]
fn a_course_with_its_hours_placed_or_its_students_busy_is_left_out() {
    let mut store = sample_store();
    add_entry(&mut store, 1, 1, 1, Weekday::Monday, at(9), at(13)).unwrap(); // YZM101, 4 of 6 hours
    // 2 hours left: a 3 hour lesson is too long, a 2 hour one fits
    assert!(course_problem(&store, 1, Slot::new(Weekday::Tuesday, at(9), at(12))).unwrap().contains("only 2h"));
    assert_eq!(course_problem(&store, 1, Slot::new(Weekday::Tuesday, at(9), at(11))), None);
    // YZM102 has the same students, who are busy Monday 9-13
    assert!(course_problem(&store, 2, monday(10, 12)).unwrap().contains("Student group"));
    assert_eq!(course_problem(&store, 2, monday(13, 15)), None);
    // all 6 hours placed: left out whatever the time
    add_entry(&mut store, 1, 1, 1, Weekday::Tuesday, at(9), at(11)).unwrap();
    assert!(course_problem(&store, 1, None).unwrap().contains("All 6 weekly hours"));
    assert_eq!(course_problem(&store, 3, None), None);
}

#[test]
fn a_busy_unavailable_or_full_teacher_is_left_out() {
    let mut store = sample_store();
    add_entry(&mut store, 1, 1, 1, Weekday::Monday, at(9), at(11)).unwrap();
    assert!(teacher_problem(&store, 1, monday(10, 12)).unwrap().contains("Teacher conflict"));
    assert_eq!(teacher_problem(&store, 1, monday(11, 13)), None);
    let off = Availability::new(1, 2, AvailabilityKind::Unavailable, Weekday::Monday, at(14), at(18)).unwrap();
    store.add_availability(off).unwrap();
    assert!(teacher_problem(&store, 2, monday(15, 16)).is_some());

    // a teacher with a 2 hour limit and a 2 hour lesson is full
    store.add_teacher(timetable::model::Teacher::new(3, 1, "Kisa Sure", 2).unwrap()).unwrap();
    assert_eq!(teacher_problem(&store, 3, None), None);
    add_entry(&mut store, 3, 3, 1, Weekday::Friday, at(9), at(11)).unwrap();
    assert!(teacher_problem(&store, 3, None).unwrap().contains("weekly limit"));
    assert!(teacher_problem(&store, 3, Slot::new(Weekday::Friday, at(13), at(14))).unwrap().contains("Weekly hour limit"));
}

#[test]
fn a_taken_or_unsuitable_room_is_left_out() {
    let mut store = sample_store();
    add_entry(&mut store, 2, 2, 4, Weekday::Monday, at(9), at(11)).unwrap(); // A103
    assert!(room_problem(&store, 4, None, monday(10, 12)).unwrap().contains("Classroom conflict"));
    assert_eq!(room_problem(&store, 4, None, monday(11, 13)), None);
    // A102 seats 10, YZM101 has 30 students; B105 is a lab
    assert!(room_problem(&store, 2, Some(1), None).unwrap().to_lowercase().contains("capacity"));
    assert!(room_problem(&store, 3, Some(1), None).is_some());
    assert_eq!(room_problem(&store, 1, Some(1), monday(9, 11)), None);
    assert_eq!(Slot::new(Weekday::Monday, at(11), at(9)), None, "an end before the start is no time");
}
