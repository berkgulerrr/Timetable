// New after v1.0: saving to and loading from a SQLite database
// (plan section 10.1). Only built with the `sqlite` feature.
#![cfg(feature = "sqlite")]

mod common;

use std::fs;
use std::path::PathBuf;

use common::{at, sample_store};
use rusqlite::Connection;
use timetable::model::{
    Availability, AvailabilityKind, ChangeRequest, Classroom, Course, Equipment, Role, RoomType,
    User, Weekday,
};
use timetable::repository::DataStore;
use timetable::service::schedule_service::{add_entry, find_conflicts, remove_entry};
use timetable::storage::sqlite::{load, save};

/// A database path for one test, removed when the guard is dropped
struct TempDb(PathBuf);

impl TempDb {
    fn new(name: &str) -> TempDb {
        let path = std::env::temp_dir().join(format!("timetable_db_{name}_{}.db", std::process::id()));
        let _ = fs::remove_file(&path);
        TempDb(path)
    }

    fn sql(&self) -> Connection {
        Connection::open(&self.0).unwrap()
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn full_store() -> DataStore {
    let mut store = sample_store();
    store.add_user(User::new("admin", Role::Admin).unwrap()).unwrap();
    store.add_user(User::new("editor", Role::Editor).unwrap()).unwrap();
    let course = Course::new(5, "YZM302", "Veri 'Bilimi', Giriş", 2, 3, 20, 3, RoomType::Classroom, true)
        .unwrap()
        .with_required_equipment(&[Equipment::Smartboard]);
    store.add_course(course).unwrap();
    let room = Classroom::new(5, "A301", "A Blok", -1, 45, RoomType::Classroom, true)
        .unwrap()
        .with_equipment(&[Equipment::Smartboard, Equipment::WheelchairAccess]);
    store.add_classroom(room).unwrap();
    let block = Availability::new(1, 2, AvailabilityKind::Preferred, Weekday::Friday, at(9), at(12)).unwrap();
    store.add_availability(block).unwrap();
    add_entry(&mut store, 1, 1, 1, Weekday::Monday, at(10), at(12)).unwrap();
    add_entry(&mut store, 5, 2, 5, Weekday::Tuesday, at(13), at(16)).unwrap();
    store.add_pending("editor", ChangeRequest::RemoveEntry { entry_id: 1 }).unwrap();
    store
        .add_pending(
            "editor",
            ChangeRequest::AddEntry {
                course_id: 3,
                teacher_id: 2,
                classroom_id: 4,
                day: Weekday::Wednesday,
                start: at(9),
                end: at(11),
            },
        )
        .unwrap();
    store.log_at(1_700_000_000, "admin", "did something");
    store
}

#[test]
fn everything_survives_a_save_and_load() {
    let db = TempDb::new("round_trip");
    let store = full_store();
    save(&store, &db.0).unwrap();
    let loaded = load(&db.0).unwrap();

    assert_eq!(loaded.departments(), store.departments());
    assert_eq!(loaded.teachers(), store.teachers());
    assert_eq!(loaded.classrooms(), store.classrooms());
    assert_eq!(loaded.courses(), store.courses());
    assert_eq!(loaded.schedule(), store.schedule());
    assert_eq!(loaded.availability(), store.availability());
    assert_eq!(loaded.users(), store.users());
    assert_eq!(loaded.pending(), store.pending());
    assert_eq!(loaded.history(), store.history());
}

#[test]
fn saving_again_replaces_the_old_content() {
    let db = TempDb::new("replace");
    let mut store = full_store();
    save(&store, &db.0).unwrap();

    remove_entry(&mut store, 1).unwrap();
    store.remove_course(1).unwrap();
    save(&store, &db.0).unwrap();

    let loaded = load(&db.0).unwrap();
    assert_eq!(loaded.schedule().len(), 1);
    assert!(loaded.find_course(1).is_none(), "the removed course is gone from the file too");
}

#[test]
fn the_database_uses_real_types_and_keys() {
    let db = TempDb::new("schema");
    save(&full_store(), &db.0).unwrap();
    let sql = db.sql();

    let (capacity, projector): (i64, i64) = sql
        .query_row("SELECT capacity, has_projector FROM classrooms WHERE code = 'A301'", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((capacity, projector), (45, 1), "numbers and yes/no are INTEGERs");

    let null_entry: Option<i64> = sql
        .query_row("SELECT entry_id FROM pending WHERE kind = 'ADD'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(null_entry, None, "unused pending fields are NULL");

    // the joins an outside tool would write work as expected
    let teacher: String = sql
        .query_row(
            "SELECT t.full_name FROM schedule s JOIN teachers t ON t.id = s.teacher_id WHERE s.id = 2",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(teacher, "Elif Kaya");

    sql.pragma_update(None, "foreign_keys", true).unwrap();
    assert!(
        sql.execute("DELETE FROM courses WHERE id = 1", []).is_err(),
        "a course with lessons can't be deleted behind the program's back"
    );
    assert!(
        sql.execute("INSERT INTO departments (id, code, name) VALUES (9, 'yzm', 'Kopya')", [])
            .is_err(),
        "codes are unique regardless of case"
    );
}

#[test]
fn a_bad_value_names_the_table_and_row() {
    let db = TempDb::new("bad_value");
    save(&full_store(), &db.0).unwrap();
    db.sql()
        .execute("UPDATE teachers SET max_weekly_hours = 99 WHERE id = 2", [])
        .unwrap();

    let problem = load(&db.0).unwrap_err();
    assert!(problem.starts_with("teachers table, id 2:"), "got: {problem}");
}

#[test]
fn a_hand_edited_lesson_in_unavailable_hours_shows_in_the_conflict_report() {
    let db = TempDb::new("unavailable");
    save(&full_store(), &db.0).unwrap();
    db.sql()
        .execute(
            "INSERT INTO availability VALUES (2, 1, 'UNAVAILABLE', 'MONDAY', '11:00', '12:00')",
            [],
        )
        .unwrap();

    let problems = find_conflicts(&load(&db.0).unwrap());
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("Entry [1]: Availability problem"));
}

#[test]
fn foreign_and_missing_files_are_refused() {
    let missing = TempDb::new("missing");
    assert!(load(&missing.0).unwrap_err().contains("was not found"));

    let other = TempDb::new("other_program");
    other.sql().execute("CREATE TABLE notes (text TEXT)", []).unwrap();
    let problem = save(&full_store(), &other.0).unwrap_err();
    assert!(problem.contains("another program"), "got: {problem}");
    assert!(load(&other.0).unwrap_err().contains("not a timetable database"));
    let notes: i64 = other
        .sql()
        .query_row("SELECT count(*) FROM sqlite_master WHERE name = 'teachers'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(notes, 0, "the other program's file was not touched");

    let not_sqlite = TempDb::new("not_sqlite");
    fs::write(&not_sqlite.0, "this is not a database").unwrap();
    assert!(load(&not_sqlite.0).is_err());
    assert!(save(&full_store(), &not_sqlite.0).is_err());
}
