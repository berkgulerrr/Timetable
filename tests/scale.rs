// A university-sized timetable, built through the bulk import and the normal
// add_entry checks, and the store's index checked against plain scans.
//
// `cargo test --release --test scale -- --ignored` runs the full size from the
// roadmap (10,000 teachers and 20,000 lessons).

use std::time::Instant;

use timetable::import::{self, Kind, Mode};
use timetable::model::{Time, Weekday};
use timetable::repository::DataStore;
use timetable::service::auto_scheduler::{self, Options, Request};
use timetable::service::schedule_service::{add_entry, find_conflicts, remove_entry};

const DAYS: [Weekday; 5] = [
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
    Weekday::Friday,
];

fn at(hour: u16) -> Time {
    Time::new(hour, 0).unwrap()
}

/// `groups` student groups (department + year), each with 20 two-hour
/// courses that fill its week exactly; two courses per teacher; one room per
/// group. Every lesson is added with add_entry, so every rule is checked.
fn university(groups: usize) -> DataStore {
    let departments = groups.div_ceil(4);
    let mut store = DataStore::new();
    let mut text = String::from("code,name\n");
    for f in 0..departments.div_ceil(10) {
        text.push_str(&format!("F{f},Faculty {f}\n"));
    }
    import(&mut store, Kind::Faculties, &text);

    let mut text = String::from("code,name,faculty\n");
    for d in 0..departments {
        text.push_str(&format!("D{d},Department {d},F{}\n", d / 10));
    }
    import(&mut store, Kind::Departments, &text);

    let mut teachers = String::from("full_name,department,max_weekly_hours\n");
    let mut courses = String::from("code,name,department,class_year,student_count,weekly_hours\n");
    let mut rooms = String::from("code,building,floor,capacity,room_type\n");
    for g in 0..groups {
        let (department, year) = (g / 4, g % 4 + 1);
        for k in 0..10 {
            teachers.push_str(&format!("Teacher {g}-{k},D{department},20\n"));
        }
        for k in 0..20 {
            courses.push_str(&format!("C{g}-{k},Course {g}-{k},D{department},{year},40,2\n"));
        }
        rooms.push_str(&format!("R{g},Building {},{},60,CLASSROOM\n", g / 50, g % 10));
    }
    import(&mut store, Kind::Teachers, &teachers);
    import(&mut store, Kind::Courses, &courses);
    import(&mut store, Kind::Classrooms, &rooms);

    // ids are given in file order from 1, so they can be computed
    for g in 0..groups {
        for k in 0..20 {
            let course = (g * 20 + k + 1) as u32;
            let teacher = (g * 10 + k / 2 + 1) as u32;
            let room = (g + 1) as u32;
            let (day, start) = (DAYS[k / 4], 9 + 2 * (k % 4) as u16);
            add_entry(&mut store, course, teacher, room, day, at(start), at(start + 2))
                .unwrap_or_else(|e| panic!("group {g} course {k}: {e}"));
        }
    }
    store
}

fn import(store: &mut DataStore, kind: Kind, text: &str) {
    let report = import::import(store, kind, text, Mode::AllOrNothing).unwrap();
    assert!(report.applied, "{kind:?}: {:?}", &report.problems[..report.problems.len().min(3)]);
}

fn build_and_check(groups: usize) {
    let started = Instant::now();
    let mut store = university(groups);
    let built = started.elapsed();
    assert_eq!(store.schedule().len(), groups * 20);
    assert_eq!(store.teachers().len(), groups * 10);

    let started = Instant::now();
    assert!(find_conflicts(&store).is_empty());
    let checked = started.elapsed();

    // every kind of clash is still caught
    assert!(add_entry(&mut store, 1, 2, groups as u32, Weekday::Monday, at(9), at(10)).is_err()); // students
    assert!(add_entry(&mut store, 21, 1, 2, Weekday::Monday, at(9), at(10)).is_err()); // teacher
    println!(
        "{groups} groups: {} lessons built in {built:?}, conflict report in {checked:?}",
        store.schedule().len()
    );

    // the automatic scheduler on top: a new department with free teachers
    // and rooms, which must fit around all the lessons already there
    import(&mut store, Kind::Departments, "code,name\nNEW,New\n");
    import(&mut store, Kind::Teachers, "full_name,department,max_weekly_hours\nNew A,NEW,20\nNew B,NEW,20\n");
    import(
        &mut store,
        Kind::Courses,
        "code,name,department,class_year,student_count,weekly_hours\nN1,a,NEW,1,40,3\nN2,b,NEW,1,40,3\nN3,c,NEW,1,40,2\n",
    );
    import(&mut store, Kind::Classrooms, "code,building,floor,capacity,room_type\nNEW1,New,0,50,CLASSROOM\n");
    let teacher = |name: &str| store.teachers().iter().find(|t| t.full_name() == name).unwrap().id();
    let course = |code: &str| store.courses().iter().find(|c| c.code() == code).unwrap().id();
    let requests = [
        Request { course_id: course("N1"), teacher_id: teacher("New A") },
        Request { course_id: course("N2"), teacher_id: teacher("New B") },
        Request { course_id: course("N3"), teacher_id: teacher("New A") },
    ];
    let started = Instant::now();
    let outcome = auto_scheduler::auto_schedule(&mut store, &requests, &Options::default()).unwrap();
    println!("automatic timetable: {} lessons in {:?}", outcome.added.len(), started.elapsed());
    assert!(find_conflicts(&store).is_empty());
}

#[test]
fn a_university_sized_timetable_is_built_and_checked() {
    build_and_check(200); // 2,000 teachers, 4,000 courses and lessons
}

#[test]
#[ignore = "full size; run with --release -- --ignored"]
fn the_roadmap_size_is_built_and_checked() {
    build_and_check(1000); // 10,000 teachers, 20,000 courses and lessons
}

/// After many adds and removes in any order, the index answers exactly what
/// a scan of the whole timetable answers
#[test]
fn the_index_agrees_with_a_plain_scan() {
    let mut store = university(8);
    // remove every third lesson, from the middle and the end
    let ids: Vec<u32> = store.schedule().iter().map(|e| e.id()).filter(|id| id % 3 == 0).collect();
    for id in ids.iter().rev().step_by(2).chain(ids.iter().step_by(2)) {
        let _ = remove_entry(&mut store, *id);
    }
    // the freed ids are given out again, smallest first
    let smallest = (1..).find(|id| store.find_schedule_entry(*id).is_none()).unwrap();
    assert_eq!(store.next_schedule_entry_id(), smallest);
    add_entry(&mut store, 3, 2, 1, Weekday::Monday, at(13), at(15)).unwrap();
    assert_eq!(store.find_schedule_entry(smallest).unwrap().course_id(), 3);

    let all = store.schedule();
    for e in all {
        assert_eq!(store.find_schedule_entry(e.id()), Some(e));
    }
    for day in Weekday::ALL {
        for id in 1..=12 {
            let ids = |it: Vec<u32>| it;
            assert_eq!(
                ids(store.lessons_of_teacher_on(id, day).map(|e| e.id()).collect()),
                all.iter().filter(|e| e.teacher_id() == id && e.day() == day).map(|e| e.id()).collect::<Vec<_>>()
            );
            assert_eq!(
                ids(store.lessons_in_room_on(id, day).map(|e| e.id()).collect()),
                all.iter().filter(|e| e.classroom_id() == id && e.day() == day).map(|e| e.id()).collect::<Vec<_>>()
            );
        }
        for department in 1..=2 {
            for year in 1..=4 {
                assert_eq!(
                    store.lessons_of_group_on(department, year, None, day).count(),
                    all.iter()
                        .filter(|e| e.department_id() == department && e.class_year() == year && e.day() == day)
                        .count()
                );
            }
        }
    }
    for course in 1..=40 {
        assert_eq!(
            store.lessons_of_course(course).count(),
            all.iter().filter(|e| e.course_id() == course).count()
        );
    }
    assert!(find_conflicts(&store).is_empty());
}
