// Several windows on one SQLite file (storage::sqlite::shared): each saves
// only what changed, notices the others' saves, and when two save at the
// same time the second one's changes are merged on top of the first's.
#![cfg(feature = "sqlite")]

use std::fs;
use std::path::PathBuf;

use rusqlite::Connection;
use timetable::app::sample_data;
use timetable::model::{Course, Program, RoomType, Teacher, Time, Weekday};
use timetable::repository::DataStore;
use timetable::service::schedule_service::{add_entry, find_conflicts};
use timetable::storage::sqlite::shared::{Saved, Session};
use timetable::storage::sqlite::{load, save};

struct TempDb(PathBuf);

impl TempDb {
    fn new(name: &str) -> TempDb {
        let path = std::env::temp_dir().join(format!("timetable_shared_{name}_{}.db", std::process::id()));
        let _ = fs::remove_file(&path);
        TempDb(path)
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
        let _ = fs::remove_file(self.0.with_extension("db-journal"));
    }
}

fn at(hour: u16) -> Time {
    Time::new(hour, 0).unwrap()
}

/// The sample data in a new file, and two windows on it
fn two_windows(db: &TempDb) -> ((Session, DataStore), (Session, DataStore)) {
    let mut store = DataStore::new();
    sample_data::load(&mut store);
    Session::create(&db.0, &store).unwrap();
    (Session::open(&db.0).unwrap(), Session::open(&db.0).unwrap())
}

fn add_teacher(store: &mut DataStore, name: &str) -> u32 {
    let id = store.next_teacher_id();
    let department = store.departments()[0].id();
    store.add_teacher(Teacher::new(id, department, name, 10).unwrap()).unwrap();
    store.log("test", &format!("added {name}"));
    id
}

fn add_course(store: &mut DataStore, code: &str) -> u32 {
    let id = store.next_course_id();
    let department = store.departments()[0].id();
    let course = Course::new(id, code, "New course", department, 4, 10, 2, RoomType::Classroom, false).unwrap();
    store.add_course(course).unwrap();
    id
}

fn teacher_named<'a>(store: &'a DataStore, name: &str) -> Option<&'a Teacher> {
    store.teachers().iter().find(|t| t.full_name() == name)
}

/// A free classroom at a time nobody uses in the sample data
fn saturday_lesson(store: &mut DataStore, course: u32, teacher: u32, start: u16) -> Result<(), String> {
    let room = store.classrooms()[0].id();
    add_entry(store, course, teacher, room, Weekday::Saturday, at(start), at(start + 2))
}

#[test]
fn a_save_is_seen_by_the_other_window() {
    let db = TempDb::new("seen");
    let ((mut a, mut store_a), (mut b, _)) = two_windows(&db);
    assert!(matches!(a.save(&store_a).unwrap(), Saved::Unchanged));
    assert!(!b.remote_changed().unwrap());

    add_teacher(&mut store_a, "Deniz Kaya");
    assert!(matches!(a.save(&store_a).unwrap(), Saved::Written));
    assert!(!a.remote_changed().unwrap(), "its own save is not news");
    assert!(b.remote_changed().unwrap());

    let store_b = b.reload().unwrap();
    assert!(teacher_named(&store_b, "Deniz Kaya").is_some());
    assert!(!b.remote_changed().unwrap());
}

#[test]
fn changes_saved_at_the_same_time_are_both_kept() {
    let db = TempDb::new("both");
    let ((mut a, mut store_a), (mut b, mut store_b)) = two_windows(&db);

    add_teacher(&mut store_a, "Deniz Kaya");
    a.save(&store_a).unwrap();

    // b didn't reload: its new teacher has the same id as a's
    let b_teacher = add_teacher(&mut store_b, "Ece Tan");
    let b_course = add_course(&mut store_b, "NEW100");
    saturday_lesson(&mut store_b, b_course, b_teacher, 9).unwrap();
    store_b.log("test", "added a lesson");

    let Saved::Merged { store, notes } = b.save(&store_b).unwrap() else {
        panic!("expected a merge");
    };
    assert!(notes.iter().any(|n| n.contains("so yours is now")), "{notes:?}");
    let deniz = teacher_named(&store, "Deniz Kaya").unwrap().id();
    let ece = teacher_named(&store, "Ece Tan").unwrap().id();
    assert_ne!(deniz, ece);
    // b's lesson follows its teacher to the new id
    let lesson = store.schedule().iter().find(|e| e.day() == Weekday::Saturday).unwrap();
    assert_eq!(lesson.teacher_id(), ece);
    assert!(find_conflicts(&store).is_empty());
    // both histories are there, a's first
    let actions: Vec<&str> = store.history().iter().map(|r| r.action()).collect();
    let (deniz_line, ece_line) = (
        actions.iter().position(|a| *a == "added Deniz Kaya").unwrap(),
        actions.iter().position(|a| *a == "added Ece Tan").unwrap(),
    );
    assert!(deniz_line < ece_line);

    // the file holds exactly what b now shows, and a sees it
    let on_disk = load(&db.0).unwrap();
    assert_eq!(on_disk.teachers().len(), store.teachers().len());
    assert_eq!(on_disk.schedule().len(), store.schedule().len());
    assert!(matches!(b.save(&store).unwrap(), Saved::Unchanged));
    assert!(a.remote_changed().unwrap());
}

#[test]
fn the_same_record_changed_twice_keeps_the_first_save() {
    let db = TempDb::new("same");
    let ((mut a, mut store_a), (mut b, mut store_b)) = two_windows(&db);
    let department = store_a.departments().iter().find(|d| d.faculty_id().is_some()).unwrap().id();
    let faculties: Vec<u32> = store_a.faculties().iter().map(|f| f.id()).collect();

    store_a.set_department_faculty(department, Some(faculties[1])).unwrap();
    store_a.log("test", "moved");
    a.save(&store_a).unwrap();
    store_b.set_department_faculty(department, None).unwrap();
    store_b.log("test", "moved too");

    let Saved::Merged { store, notes } = b.save(&store_b).unwrap() else {
        panic!("expected a merge");
    };
    assert!(notes.iter().any(|n| n.contains("their version was kept")), "{notes:?}");
    assert_eq!(store.find_department(department).unwrap().faculty_id(), Some(faculties[1]));
    assert!(store.history().iter().any(|r| r.action() == "moved too"));
}

#[test]
fn a_lesson_that_clashes_with_the_other_save_is_dropped() {
    let db = TempDb::new("clash");
    // two plain courses and two free teachers, saved before the windows open
    let mut store = DataStore::new();
    sample_data::load(&mut store);
    let courses = [add_course(&mut store, "NEW100"), add_course(&mut store, "NEW200")];
    let teachers = [add_teacher(&mut store, "Free One"), add_teacher(&mut store, "Free Two")];
    Session::create(&db.0, &store).unwrap();
    let (mut a, mut store_a) = Session::open(&db.0).unwrap();
    let (mut b, mut store_b) = Session::open(&db.0).unwrap();

    // the same room at the same time, with different courses and teachers
    saturday_lesson(&mut store_a, courses[0], teachers[0], 9).unwrap();
    store_a.log("test", "a's lesson");
    a.save(&store_a).unwrap();
    saturday_lesson(&mut store_b, courses[1], teachers[1], 10).unwrap();
    add_teacher(&mut store_b, "Ece Tan"); // not part of the clash: kept

    let Saved::Merged { store, notes } = b.save(&store_b).unwrap() else {
        panic!("expected a merge");
    };
    assert!(notes.iter().any(|n| n.contains("clashed")), "{notes:?}");
    assert!(find_conflicts(&store).is_empty());
    let saturday: Vec<_> = store.schedule().iter().filter(|e| e.day() == Weekday::Saturday).collect();
    assert_eq!(saturday.len(), 1);
    assert_eq!(saturday[0].course_id(), courses[0]);
    assert!(teacher_named(&store, "Ece Tan").is_some());
    assert!(find_conflicts(&load(&db.0).unwrap()).is_empty());
}

#[test]
fn a_change_to_a_record_the_other_removed_is_dropped() {
    let db = TempDb::new("removed");
    let ((mut a, mut store_a), (mut b, _)) = two_windows(&db);
    let course = add_course(&mut store_a, "TMP100");
    let department = store_a.find_course(course).unwrap().department_id();
    let program = store_a.next_program_id();
    store_a
        .add_program(Program::new(program, department, "TMP-P", "Temporary").unwrap())
        .unwrap();
    store_a.log("test", "added TMP100");
    a.save(&store_a).unwrap();
    let mut store_b = b.reload().unwrap();

    store_a.remove_course(course).unwrap();
    store_a.log("test", "removed TMP100");
    a.save(&store_a).unwrap();

    store_b.set_course_program(course, Some(program)).unwrap();
    store_b.log("test", "moved TMP100");
    let Saved::Merged { store, notes } = b.save(&store_b).unwrap() else {
        panic!("expected a merge");
    };
    assert!(notes.iter().any(|n| n.contains("removed by someone else")), "{notes:?}");
    assert!(store.find_course(course).is_none());
    assert!(store.history().iter().any(|r| r.action() == "moved TMP100"));
}

#[test]
fn a_full_save_from_elsewhere_is_noticed_and_an_old_file_is_upgraded() {
    let db = TempDb::new("full");
    let ((_, mut store), (b, _)) = two_windows(&db);
    // the console's "save to SQLite" writes the whole file
    add_teacher(&mut store, "Deniz Kaya");
    save(&store, &db.0).unwrap();
    assert!(b.remote_changed().unwrap());

    // a version 3 file (no meta table) works and is upgraded by the session
    let sql = Connection::open(&db.0).unwrap();
    sql.execute_batch("DROP TABLE meta; PRAGMA user_version = 3;").unwrap();
    drop(sql);
    let (mut session, mut store) = Session::open(&db.0).unwrap();
    add_teacher(&mut store, "Ece Tan");
    assert!(matches!(session.save(&store).unwrap(), Saved::Written));
    let version: i64 = Connection::open(&db.0)
        .unwrap()
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 6);
    assert!(teacher_named(&load(&db.0).unwrap(), "Ece Tan").is_some());
}

#[test]
fn an_incremental_save_touches_only_the_changed_rows() {
    let db = TempDb::new("incremental");
    let ((mut a, mut store_a), _) = two_windows(&db);
    // a row changed behind the program's back stays as it is: the session
    // only writes the rows that differ from what it read
    let sql = Connection::open(&db.0).unwrap();
    sql.execute("UPDATE classrooms SET building_name = 'Hand edited' WHERE id = 1", []).unwrap();
    drop(sql);
    add_teacher(&mut store_a, "Deniz Kaya");
    assert!(matches!(a.save(&store_a).unwrap(), Saved::Written));
    let on_disk = load(&db.0).unwrap();
    assert_eq!(on_disk.find_classroom(1).unwrap().building_name(), "Hand edited");
    assert!(teacher_named(&on_disk, "Deniz Kaya").is_some());
}
