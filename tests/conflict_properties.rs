// Property-based tests for the conflict rules (roadmap step 7).
//
// Instead of a few hand-picked cases, proptest makes up hundreds of random
// timetables and random sequences of adds, moves and removes, and checks
// rules that must hold for every one of them. The expected answers come from
// plain "compare every lesson with every other lesson" code written here,
// which is too slow for a real timetable but easy to trust. When a property
// fails, proptest shrinks the input to the smallest case that still fails
// and prints it.
//
// `PROPTEST_CASES=5000 cargo test --release --test conflict_properties` runs
// many more cases than the default 256.

use std::collections::BTreeSet;

use proptest::prelude::*;
use timetable::model::{Classroom, Course, Department, Program, RoomType, ScheduleEntry, Teacher, Time, Weekday};
use timetable::repository::DataStore;
use timetable::service::schedule_service::{add_entry, check_move, conflicts, move_entry, remove_entry, set_locked};

const DAYS: [Weekday; 5] = [
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
    Weekday::Friday,
];

/// A small faculty, small enough that random lessons clash often:
///   departments 1 and 2; department 1 has programs 1 and 2
///   teachers 1 (6 h a week), 2 (10 h), 3 and 4 (40 h)
///   rooms 1 classroom 60 seats projector, 2 classroom 20 seats,
///         3 computer lab 40 seats projector, 4 classroom 100 seats projector
///   courses (department, year, students, weekly hours, room type, projector, program)
///     1 d1 y1  30 12 classroom -          all of year 1
///     2 d1 y1  30 12 classroom projector  program 1 only
///     3 d1 y1  15 12 classroom -          program 2 only
///     4 d1 y2  50 12 classroom -
///     5 d2 y1  35 12 lab       -
///     6 d2 y1  90  6 classroom projector
fn faculty() -> DataStore {
    let mut store = DataStore::new();
    store.add_department(Department::new(1, "D1", "One").unwrap()).unwrap();
    store.add_department(Department::new(2, "D2", "Two").unwrap()).unwrap();
    store.add_program(Program::new(1, 1, "P1", "Program 1").unwrap()).unwrap();
    store.add_program(Program::new(2, 1, "P2", "Program 2").unwrap()).unwrap();
    for (id, hours) in [(1, 6), (2, 10), (3, 40), (4, 40)] {
        store.add_teacher(Teacher::new(id, 1, &format!("Teacher {id}"), hours).unwrap()).unwrap();
    }
    use RoomType as R;
    for (id, capacity, room_type, projector) in
        [(1, 60, R::Classroom, true), (2, 20, R::Classroom, false), (3, 40, R::ComputerLab, true), (4, 100, R::Classroom, true)]
    {
        let room = Classroom::new(id, &format!("R{id}"), "B", 1, capacity, room_type, projector).unwrap();
        store.add_classroom(room).unwrap();
    }
    for (id, department, year, students, hours, room_type, projector, program) in [
        (1, 1, 1, 30, 12, R::Classroom, false, None),
        (2, 1, 1, 30, 12, R::Classroom, true, Some(1)),
        (3, 1, 1, 15, 12, R::Classroom, false, Some(2)),
        (4, 1, 2, 50, 12, R::Classroom, false, None),
        (5, 2, 1, 35, 12, R::ComputerLab, false, None),
        (6, 2, 1, 90, 6, R::Classroom, true, None),
    ] {
        let course =
            Course::new(id, &format!("C{id}"), "Course", department, year, students, hours, room_type, projector)
                .unwrap();
        store.add_course(course).unwrap();
        store.set_course_program(id, program).unwrap();
    }
    store
}

/// A place on the timetable: a day, a start on the half hour from 08:00 to
/// 17:30 and a length of 30 minutes to 3 hours
#[derive(Debug, Clone, Copy)]
struct Slot {
    day: Weekday,
    start: Time,
    end: Time,
}

fn slot() -> impl Strategy<Value = Slot> {
    (0..5usize, 0..20u16, 1..=6u16).prop_map(|(day, start, length)| {
        let start = 8 * 60 + 30 * start;
        let end = start + 30 * length;
        Slot { day: DAYS[day], start: minutes(start), end: minutes(end) }
    })
}

fn minutes(m: u16) -> Time {
    Time::new(m / 60, m % 60).unwrap()
}

#[derive(Debug, Clone)]
enum Op {
    Add { course: u32, teacher: u32, room: u32, slot: Slot },
    /// `pick` chooses a lesson of the timetable as it is then
    Move { pick: usize, room: u32, slot: Slot },
    Remove { pick: usize },
    /// Locks the lesson, or unlocks it when it is locked
    Lock { pick: usize },
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        5 => (1..=6u32, 1..=4u32, 1..=4u32, slot())
            .prop_map(|(course, teacher, room, slot)| Op::Add { course, teacher, room, slot }),
        3 => (any::<usize>(), 1..=4u32, slot()).prop_map(|(pick, room, slot)| Op::Move { pick, room, slot }),
        1 => any::<usize>().prop_map(|pick| Op::Remove { pick }),
        1 => any::<usize>().prop_map(|pick| Op::Lock { pick }),
    ]
}

/// The same students: same department and year, and either lesson for the
/// whole year or both for the same program
fn same_students(a: (u32, u32, Option<u32>), b: (u32, u32, Option<u32>)) -> bool {
    a.0 == b.0 && a.1 == b.1 && (a.2.is_none() || b.2.is_none() || a.2 == b.2)
}

fn overlap(a: &ScheduleEntry, day: Weekday, start: Time, end: Time) -> bool {
    a.day() == day && a.start_time() < end && start < a.end_time()
}

/// Would a lesson of `course` by `teacher` in `room` at `slot` share a
/// teacher, a room or students with a lesson already there (other than
/// `ignore`)? Worked out by looking at every lesson.
fn clashes(store: &DataStore, ignore: Option<u32>, course: u32, teacher: u32, room: u32, slot: Slot) -> bool {
    let c = store.find_course(course).unwrap();
    let group = (c.department_id(), c.class_year(), c.program_id());
    store.schedule().iter().filter(|e| Some(e.id()) != ignore).any(|e| {
        overlap(e, slot.day, slot.start, slot.end)
            && (e.teacher_id() == teacher
                || e.classroom_id() == room
                || same_students((e.department_id(), e.class_year(), e.program_id()), group))
    })
}

/// Every rule checked over the whole timetable by looking at every lesson
fn assert_valid(store: &DataStore) -> Result<(), TestCaseError> {
    let all = store.schedule();
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            if overlap(a, b.day(), b.start_time(), b.end_time()) {
                prop_assert!(a.teacher_id() != b.teacher_id(), "teacher twice at once: {a:?} {b:?}");
                prop_assert!(a.classroom_id() != b.classroom_id(), "room twice at once: {a:?} {b:?}");
                prop_assert!(
                    !same_students(
                        (a.department_id(), a.class_year(), a.program_id()),
                        (b.department_id(), b.class_year(), b.program_id())
                    ),
                    "students twice at once: {a:?} {b:?}"
                );
            }
        }
        let course = store.find_course(a.course_id()).unwrap();
        prop_assert!(store.find_classroom(a.classroom_id()).unwrap().capacity() >= course.student_count());
        // the lesson's students are the course's
        prop_assert_eq!(
            (a.department_id(), a.class_year(), a.program_id()),
            (course.department_id(), course.class_year(), course.program_id())
        );
    }
    let minutes = |keep: &dyn Fn(&ScheduleEntry) -> bool| -> u32 {
        all.iter().filter(|e| keep(e)).map(|e| e.length_in_minutes()).sum()
    };
    for teacher in store.teachers() {
        let used = minutes(&|e| e.teacher_id() == teacher.id());
        prop_assert!(used <= teacher.max_weekly_hours() * 60, "teacher {} over the limit", teacher.id());
    }
    for course in store.courses() {
        let used = minutes(&|e| e.course_id() == course.id());
        prop_assert!(used <= course.weekly_hours() * 60, "course {} over its hours", course.id());
    }
    prop_assert!(conflicts(store).is_empty(), "{:?}", conflicts(store));
    Ok(())
}

/// The index hands over exactly the lessons a scan finds
fn assert_index_agrees(store: &DataStore) -> Result<(), TestCaseError> {
    let all = store.schedule();
    let ids = |keep: &dyn Fn(&ScheduleEntry) -> bool| -> BTreeSet<u32> {
        all.iter().filter(|e| keep(e)).map(|e| e.id()).collect()
    };
    for day in DAYS {
        for id in 1..=4 {
            prop_assert_eq!(
                store.lessons_of_teacher_on(id, day).map(|e| e.id()).collect::<BTreeSet<_>>(),
                ids(&|e| e.teacher_id() == id && e.day() == day)
            );
            prop_assert_eq!(
                store.lessons_in_room_on(id, day).map(|e| e.id()).collect::<BTreeSet<_>>(),
                ids(&|e| e.classroom_id() == id && e.day() == day)
            );
        }
    }
    for course in 1..=6 {
        prop_assert_eq!(
            store.lessons_of_course(course).map(|e| e.id()).collect::<BTreeSet<_>>(),
            ids(&|e| e.course_id() == course)
        );
    }
    Ok(())
}

fn picked(store: &DataStore, pick: usize) -> Option<u32> {
    let all = store.schedule();
    (!all.is_empty()).then(|| all[pick % all.len()].id())
}

/// Plays a list of operations, checking each against the plain scan
fn play(ops: &[Op]) -> Result<DataStore, TestCaseError> {
    let mut store = faculty();
    for op in ops {
        let before = store.schedule().to_vec();
        let (result, clash) = match *op {
            Op::Add { course, teacher, room, slot } => {
                let clash = clashes(&store, None, course, teacher, room, slot);
                (add_entry(&mut store, course, teacher, room, slot.day, slot.start, slot.end), clash)
            }
            Op::Move { pick, room, slot } => {
                let Some(id) = picked(&store, pick) else { continue };
                let e = store.find_schedule_entry(id).unwrap().clone();
                let clash = clashes(&store, Some(id), e.course_id(), e.teacher_id(), room, slot);
                let checked = check_move(&store, id, room, slot.day, slot.start, slot.end);
                let moved = move_entry(&mut store, id, room, slot.day, slot.start, slot.end);
                // asking first and then doing it always agree
                prop_assert_eq!(&checked, &moved);
                // a locked lesson never moves
                prop_assert!(!(e.is_locked() && moved.is_ok()), "locked lesson {id} moved");
                (moved, clash)
            }
            Op::Remove { pick } => {
                let Some(id) = picked(&store, pick) else { continue };
                let locked = store.find_schedule_entry(id).unwrap().is_locked();
                // a locked lesson is never deleted, any other one always can be
                prop_assert_eq!(remove_entry(&mut store, id).is_ok(), !locked);
                prop_assert_eq!(store.find_schedule_entry(id).is_some(), locked);
                continue;
            }
            Op::Lock { pick } => {
                let Some(id) = picked(&store, pick) else { continue };
                let locked = store.find_schedule_entry(id).unwrap().is_locked();
                prop_assert!(set_locked(&mut store, id, !locked).is_ok());
                // only the lock changed
                let after: Vec<_> = store.schedule().iter().map(|e| e.clone().with_locked(false)).collect();
                let before: Vec<_> = before.iter().map(|e| e.clone().with_locked(false)).collect();
                prop_assert_eq!(after, before);
                continue;
            }
        };
        // a clash is always refused
        prop_assert!(!(clash && result.is_ok()), "{op:?} was accepted although it clashes");
        // a refused change changes nothing
        if result.is_err() {
            prop_assert_eq!(store.schedule(), &before[..]);
        }
    }
    Ok(store)
}

proptest! {
    /// Whatever the editors do through the normal checks, the timetable never
    /// has a clash or breaks a limit, and the index stays right; locked
    /// lessons are never moved or deleted
    #[test]
    fn checked_changes_never_break_a_rule(ops in prop::collection::vec(op(), 1..60)) {
        let store = play(&ops)?;
        assert_valid(&store)?;
        assert_index_agrees(&store)?;
    }

    /// Moving a lesson is allowed exactly when removing it and adding it at
    /// the new place would be, and gives the same lesson
    #[test]
    fn a_move_is_a_remove_and_an_add(ops in prop::collection::vec(op(), 1..40), pick: usize, room in 1..=4u32, to in slot()) {
        let store = play(&ops)?;
        let Some(id) = picked(&store, pick) else { return Ok(()) };
        let old = store.find_schedule_entry(id).unwrap().clone();
        if old.is_locked() {
            return Ok(()); // neither is allowed; checked in play
        }

        let mut moved = store.clone();
        let by_move = move_entry(&mut moved, id, room, to.day, to.start, to.end);

        let mut readded = store.clone();
        remove_entry(&mut readded, id).unwrap();
        let by_add = add_entry(&mut readded, old.course_id(), old.teacher_id(), room, to.day, to.start, to.end);
        prop_assert_eq!(by_move.is_ok(), by_add.is_ok(), "move {:?}, add {:?}", by_move, by_add);
        if by_move.is_ok() {
            let a = moved.find_schedule_entry(id).unwrap();
            let b = readded.schedule().last().unwrap();
            prop_assert_eq!(
                (a.course_id(), a.teacher_id(), a.classroom_id(), a.day(), a.start_time(), a.end_time()),
                (b.course_id(), b.teacher_id(), b.classroom_id(), b.day(), b.start_time(), b.end_time())
            );
        }
    }

    /// For lessons loaded from a file, which nothing checked, the conflict
    /// report names exactly the pairs that share a teacher, a room or
    /// students at the same time
    #[test]
    fn the_report_finds_exactly_the_clashes(
        lessons in prop::collection::vec((1..=6u32, 1..=4u32, 1..=4u32, slot()), 0..30)
    ) {
        let mut store = faculty();
        for (i, &(course, teacher, room, slot)) in lessons.iter().enumerate() {
            let c = store.find_course(course).unwrap();
            let entry = ScheduleEntry::new(
                i as u32 + 1, course, teacher, room, c.department_id(), c.class_year(), slot.day, slot.start, slot.end,
            )
            .unwrap()
            .for_program(c.program_id());
            store.add_schedule_entry(entry);
        }

        let mut expected = BTreeSet::new();
        let all = store.schedule();
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                if !overlap(a, b.day(), b.start_time(), b.end_time()) {
                    continue;
                }
                let pair = (a.id().min(b.id()), a.id().max(b.id()));
                if a.teacher_id() == b.teacher_id() {
                    expected.insert(("Teacher", pair));
                }
                if a.classroom_id() == b.classroom_id() {
                    expected.insert(("Classroom", pair));
                }
                if same_students(
                    (a.department_id(), a.class_year(), a.program_id()),
                    (b.department_id(), b.class_year(), b.program_id()),
                ) {
                    expected.insert(("Student group", pair));
                }
            }
        }

        let mut found = BTreeSet::new();
        for conflict in conflicts(&store) {
            prop_assert_eq!(conflict.entries.len(), 2, "{:?}", conflict);
            let pair = (conflict.entries[0].min(conflict.entries[1]), conflict.entries[0].max(conflict.entries[1]));
            let kind = ["Teacher", "Classroom", "Student group"]
                .into_iter()
                .find(|k| conflict.text.starts_with(&format!("{k} conflict")))
                .unwrap_or_else(|| panic!("unknown kind: {}", conflict.text));
            // each problem only once
            prop_assert!(found.insert((kind, pair)), "{:?} reported twice", conflict);
        }
        prop_assert_eq!(found, expected);
    }

    /// One lesson ending when the next one starts is no clash, even for the
    /// same teacher, room and students; one minute of overlap is
    #[test]
    fn back_to_back_is_fine_and_one_minute_over_is_not(day in 0..5usize, start in 8 * 60..15 * 60u16, a in 30..=120u16, b in 30..=120u16, over in 1..30u16) {
        let mut store = faculty();
        let day = DAYS[day];
        add_entry(&mut store, 4, 3, 4, day, minutes(start), minutes(start + a)).unwrap();
        // course 4, teacher 3, room 4 again
        let mut late = store.clone();
        prop_assert!(add_entry(&mut late, 4, 3, 4, day, minutes(start + a - over), minutes(start + a + b)).is_err());
        add_entry(&mut store, 4, 3, 4, day, minutes(start + a), minutes(start + a + b)).unwrap();
        prop_assert!(conflicts(&store).is_empty());
    }
}
