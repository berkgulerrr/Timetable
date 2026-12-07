// A locked lesson stays where it is: it can't be moved or deleted until it is
// unlocked, and the lock is saved with the timetable.

mod common;

use common::{at, sample_store};
use timetable::model::{ChangeRequest, Role, User, Weekday};
use timetable::repository::DataStore;
use timetable::service::schedule_service::{add_entry, check_move, move_entry, remove_entry, set_locked};
use timetable::service::workflow;

fn one_locked_lesson() -> DataStore {
    let mut store = sample_store();
    add_entry(&mut store, 1, 1, 1, Weekday::Monday, at(9), at(11)).unwrap();
    add_entry(&mut store, 2, 2, 4, Weekday::Monday, at(11), at(13)).unwrap();
    set_locked(&mut store, 1, true).unwrap();
    store
}

#[test]
fn a_locked_lesson_can_t_be_moved_or_deleted_until_unlocked() {
    let mut store = one_locked_lesson();
    let problem = move_entry(&mut store, 1, 1, Weekday::Friday, at(9), at(11)).unwrap_err();
    assert!(problem.contains("locked"), "{problem}");
    assert!(check_move(&store, 1, 1, Weekday::Friday, at(9), at(11)).is_err());
    assert!(remove_entry(&mut store, 1).unwrap_err().contains("locked"));
    let admin = User::new("admin", Role::Admin).unwrap();
    assert!(workflow::request_change(&mut store, &admin, ChangeRequest::RemoveEntry { entry_id: 1 }).is_err());
    assert_eq!(store.schedule().len(), 2);

    // the other lesson is not locked
    move_entry(&mut store, 2, 4, Weekday::Friday, at(9), at(11)).unwrap();

    set_locked(&mut store, 1, false).unwrap();
    move_entry(&mut store, 1, 1, Weekday::Friday, at(13), at(15)).unwrap();
    remove_entry(&mut store, 1).unwrap();
    assert!(set_locked(&mut store, 99, true).is_err());
}

#[test]
fn the_lock_is_saved_as_csv() {
    let store = one_locked_lesson();
    let dir = std::env::temp_dir().join(format!("timetable_locked_csv_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    timetable::storage::save(&store, &dir).unwrap();
    let loaded = timetable::storage::load(&dir).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(loaded.find_schedule_entry(1).unwrap().is_locked());
    assert!(!loaded.find_schedule_entry(2).unwrap().is_locked());
}

#[cfg(feature = "sqlite")]
#[test]
fn the_lock_is_saved_in_sqlite_and_old_files_load_unlocked() {
    use rusqlite::Connection;
    use timetable::storage::sqlite::{load, save};

    let path = std::env::temp_dir().join(format!("timetable_locked_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    save(&one_locked_lesson(), &path).unwrap();
    let loaded = load(&path).unwrap();
    assert!(loaded.find_schedule_entry(1).unwrap().is_locked());
    assert!(!loaded.find_schedule_entry(2).unwrap().is_locked());

    // turn it into a version 5 file, from before lessons could be locked
    Connection::open(&path)
        .unwrap()
        .execute_batch("ALTER TABLE schedule DROP COLUMN locked; PRAGMA user_version = 5;")
        .unwrap();
    let mut old = load(&path).unwrap();
    assert_eq!(old.schedule().len(), 2);
    assert!(old.schedule().iter().all(|e| !e.is_locked()));
    set_locked(&mut old, 2, true).unwrap();
    save(&old, &path).unwrap();
    let again = load(&path).unwrap();
    let version: i64 = Connection::open(&path)
        .unwrap()
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(version, 6);
    assert!(again.find_schedule_entry(2).unwrap().is_locked());
}
