// New after v1.0: detailed classroom equipment and teacher availability
// (plan section 10.1).

mod common;

use common::{at, sample_store};
use timetable::model::{Availability, AvailabilityKind, Classroom, Course, Equipment, RoomType, Weekday};
use timetable::service::availability_rules;
use timetable::service::schedule_service::add_entry;

const MON: Weekday = Weekday::Monday;

fn block(id: u32, teacher_id: u32, kind: AvailabilityKind, start: u16, end: u16) -> Availability {
    Availability::new(id, teacher_id, kind, MON, at(start), at(end)).unwrap()
}

#[test]
fn equipment_list_parses_and_normalizes() {
    assert_eq!(
        Equipment::parse_list("2, 1,2").unwrap(),
        vec![Equipment::Smartboard, Equipment::SoundSystem],
        "sorted and without repeats"
    );
    assert_eq!(Equipment::parse_list("").unwrap(), vec![], "blank is none");
    assert_eq!(
        Equipment::parse_list("SMARTBOARD|wheelchair_access").unwrap(),
        vec![Equipment::Smartboard, Equipment::WheelchairAccess]
    );
    assert!(Equipment::parse_list("1,9").is_none(), "unknown number");
    assert!(Equipment::parse_list("laser").is_none(), "unknown name");
}

#[test]
fn missing_equipment_is_rejected_and_named() {
    let mut store = sample_store();
    let course = Course::new(5, "YZM401", "Sunum", 2, 1, 30, 4, RoomType::Classroom, false)
        .unwrap()
        .with_required_equipment(&[Equipment::Smartboard, Equipment::SoundSystem]);
    store.add_course(course).unwrap();

    // classroom 4 is big enough but has neither
    let problem = add_entry(&mut store, 5, 1, 4, MON, at(10), at(12)).unwrap_err();
    assert!(problem.starts_with("Equipment problem"), "got: {problem}");
    assert!(
        problem.contains("Akilli tahta") && problem.contains("Ses sistemi"),
        "every missing item is named, got: {problem}"
    );

    let equipped = Classroom::new(5, "A105", "A Blok", 1, 40, RoomType::Classroom, false)
        .unwrap()
        .with_equipment(&[Equipment::SoundSystem, Equipment::Smartboard, Equipment::WheelchairAccess]);
    store.add_classroom(equipped).unwrap();
    assert!(
        add_entry(&mut store, 5, 1, 5, MON, at(10), at(12)).is_ok(),
        "a room with more than needed is fine"
    );
}

#[test]
fn unavailable_hours_reject_a_lesson() {
    let mut store = sample_store();
    store
        .add_availability(block(1, 1, AvailabilityKind::Unavailable, 9, 12))
        .unwrap();

    let problem = add_entry(&mut store, 1, 1, 1, MON, at(11), at(13)).unwrap_err();
    assert!(problem.starts_with("Availability problem"), "got: {problem}");
    assert!(
        add_entry(&mut store, 1, 1, 1, MON, at(12), at(13)).is_ok(),
        "touching the end of the block is allowed"
    );
    assert!(
        add_entry(&mut store, 3, 2, 4, MON, at(9), at(11)).is_ok(),
        "another teacher is not affected"
    );
}

#[test]
fn preferred_hours_never_reject() {
    let mut store = sample_store();
    store
        .add_availability(block(1, 1, AvailabilityKind::Preferred, 9, 12))
        .unwrap();
    assert!(add_entry(&mut store, 1, 1, 1, MON, at(14), at(16)).is_ok());
    assert_eq!(
        availability_rules::preferred_minutes(store.availability(), 1, MON, at(11), at(13)),
        60,
        "one hour of 11-13 is inside 9-12"
    );
}

#[test]
fn bad_availability_blocks_are_refused() {
    let mut store = sample_store();
    store
        .add_availability(block(1, 1, AvailabilityKind::Unavailable, 9, 12))
        .unwrap();

    assert!(
        store
            .add_availability(block(2, 1, AvailabilityKind::Preferred, 11, 14))
            .is_err(),
        "overlaps a block of the same teacher"
    );
    assert!(
        store
            .add_availability(block(1, 2, AvailabilityKind::Preferred, 13, 14))
            .is_err(),
        "duplicate id"
    );
    assert!(
        store
            .add_availability(block(3, 99, AvailabilityKind::Unavailable, 13, 14))
            .is_err(),
        "unknown teacher"
    );
    assert!(
        Availability::new(4, 1, AvailabilityKind::Unavailable, MON, at(12), at(12)).is_err(),
        "empty time range"
    );

    add_entry(&mut store, 1, 2, 1, MON, at(14), at(16)).unwrap();
    let problem = store
        .add_availability(block(5, 2, AvailabilityKind::Unavailable, 15, 17))
        .unwrap_err();
    assert!(
        problem.contains("already teaches"),
        "can't block time the teacher already teaches, got: {problem}"
    );
    assert!(
        store
            .add_availability(block(5, 2, AvailabilityKind::Preferred, 15, 17))
            .is_ok(),
        "a preference over a lesson is fine"
    );
    assert_eq!(store.availability().len(), 2);
}

#[test]
fn removing_a_teacher_removes_their_blocks() {
    let mut store = sample_store();
    store
        .add_availability(block(1, 2, AvailabilityKind::Unavailable, 9, 12))
        .unwrap();
    store
        .add_availability(block(2, 1, AvailabilityKind::Unavailable, 9, 12))
        .unwrap();

    store.remove_teacher(2).unwrap();
    assert_eq!(store.availability().len(), 1);
    assert_eq!(store.availability()[0].teacher_id(), 1, "only teacher 1's block is left");
    assert!(store.remove_availability(2).is_ok());
    assert!(store.remove_availability(2).is_err(), "already gone");
}
