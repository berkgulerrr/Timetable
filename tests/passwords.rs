// Passwords: hashing, logging in, the first login, changing and resetting,
// and that saved data keeps the hashes (and older saves without them load).

use std::fs;
use std::path::PathBuf;

use timetable::model::{Role, User, password};
use timetable::repository::DataStore;
use timetable::service::auth::{self, Login};
use timetable::storage;

fn store_with_users() -> DataStore {
    let mut store = DataStore::new();
    store
        .add_user(User::with_password("admin", Role::Admin, "admin-secret").unwrap())
        .unwrap();
    store
        .add_user(User::with_password("editor", Role::Editor, "editor-secret").unwrap())
        .unwrap();
    store.add_user(User::new("newbie", Role::Viewer).unwrap()).unwrap();
    store
}

#[test]
fn a_password_is_stored_only_as_a_salted_hash() {
    let user = User::with_password("admin", Role::Admin, "correct horse").unwrap();
    assert!(user.password_hash().starts_with("$argon2id$"));
    assert!(!user.password_hash().contains("correct horse"));
    assert!(user.check_password("correct horse"));
    assert!(!user.check_password("correct hors"));

    // the same password twice gives two different hashes (random salt)
    let again = User::with_password("admin", Role::Admin, "correct horse").unwrap();
    assert_ne!(user.password_hash(), again.password_hash());
    // and the hash never shows up in a debug print
    assert!(!format!("{user:?}").contains("argon2"));
}

#[test]
fn weak_passwords_are_refused() {
    assert!(User::with_password("a", Role::Viewer, "short").is_err());
    assert!(User::with_password("a", Role::Viewer, "        ").is_err());
    assert!(password::check_strength("eight ch").is_ok());
}

#[test]
fn login_needs_the_right_password() {
    let store = store_with_users();
    assert!(matches!(auth::login(&store, "admin", "admin-secret"), Login::Success(u) if u.role() == Role::Admin));
    assert!(matches!(auth::login(&store, "ADMIN ", "admin-secret"), Login::Success(_)));
    assert!(matches!(auth::login(&store, "admin", "editor-secret"), Login::Failed));
    assert!(matches!(auth::login(&store, "nobody", "admin-secret"), Login::Failed));
}

#[test]
fn a_user_without_a_password_chooses_one_at_the_first_login() {
    let mut store = store_with_users();
    assert!(matches!(auth::login(&store, "newbie", "anything"), Login::FirstLogin(_)));
    assert!(auth::first_password(&mut store, "newbie", "short").is_err());
    auth::first_password(&mut store, "newbie", "newbie-secret").unwrap();
    assert!(matches!(auth::login(&store, "newbie", "newbie-secret"), Login::Success(_)));
    assert!(matches!(auth::login(&store, "newbie", "anything"), Login::Failed));
    // only once: a user with a password can't be given one this way
    assert!(auth::first_password(&mut store, "admin", "taken-over!").is_err());
    assert!(store.history().iter().any(|r| r.username() == "newbie"));
}

#[test]
fn changing_needs_the_current_password() {
    let mut store = store_with_users();
    assert!(auth::change_password(&mut store, "editor", "wrong-one", "brand-new-1").is_err());
    auth::change_password(&mut store, "editor", "editor-secret", "brand-new-1").unwrap();
    assert!(matches!(auth::login(&store, "editor", "brand-new-1"), Login::Success(_)));
    assert!(matches!(auth::login(&store, "editor", "editor-secret"), Login::Failed));
}

#[test]
fn only_an_admin_resets_passwords() {
    let mut store = store_with_users();
    let admin = store.find_user("admin").unwrap().clone();
    let editor = store.find_user("editor").unwrap().clone();
    assert!(auth::reset_password(&mut store, &editor, "admin", "hijacked-1").is_err());
    assert!(matches!(auth::login(&store, "admin", "admin-secret"), Login::Success(_)));

    auth::reset_password(&mut store, &admin, "editor", "reset-by-admin").unwrap();
    assert!(matches!(auth::login(&store, "editor", "reset-by-admin"), Login::Success(_)));
    let last = store.history().last().unwrap();
    assert_eq!(last.action(), "reset the password of editor");
    assert!(!last.action().contains("reset-by-admin"), "the password itself is never logged");
}

/// A folder for one test, removed when the guard is dropped
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("timetable_pw_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        TempDir(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn csv_keeps_the_hashes() {
    let dir = TempDir::new("csv");
    let store = store_with_users();
    storage::save(&store, &dir.0).unwrap();
    let text = fs::read_to_string(dir.0.join("users.csv")).unwrap();
    assert!(text.starts_with("username,role,password_hash"));
    assert!(!text.contains("admin-secret"));

    let loaded = storage::load(&dir.0).unwrap();
    assert!(matches!(auth::login(&loaded, "admin", "admin-secret"), Login::Success(_)));
    assert!(matches!(auth::login(&loaded, "newbie", "x"), Login::FirstLogin(_)));
}

#[test]
fn an_older_users_csv_without_passwords_still_loads() {
    let dir = TempDir::new("old_csv");
    fs::create_dir_all(&dir.0).unwrap();
    fs::write(dir.0.join("users.csv"), "username,role\nadmin,ADMIN\nayse,EDITOR\n").unwrap();
    let loaded = storage::load(&dir.0).unwrap();
    assert_eq!(loaded.users().len(), 2);
    assert!(loaded.users().iter().all(|u| !u.has_password()));
    assert!(matches!(auth::login(&loaded, "ayse", ""), Login::FirstLogin(_)));
}

#[test]
fn a_broken_hash_is_refused_when_loading() {
    let dir = TempDir::new("bad_hash");
    fs::create_dir_all(&dir.0).unwrap();
    fs::write(dir.0.join("users.csv"), "username,role,password_hash\nadmin,ADMIN,plain-text\n").unwrap();
    let problem = storage::load(&dir.0).unwrap_err();
    assert!(problem.contains("users.csv line 2"), "got: {problem}");
}

#[cfg(feature = "sqlite")]
mod sqlite {
    use super::*;
    use rusqlite::Connection;
    use timetable::storage::sqlite::{load, save};

    struct TempDb(PathBuf);

    impl TempDb {
        fn new(name: &str) -> TempDb {
            let path = std::env::temp_dir().join(format!("timetable_pw_{name}_{}.db", std::process::id()));
            let _ = fs::remove_file(&path);
            TempDb(path)
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    #[test]
    fn sqlite_keeps_the_hashes() {
        let db = TempDb::new("roundtrip");
        save(&store_with_users(), &db.0).unwrap();
        let loaded = load(&db.0).unwrap();
        assert!(matches!(auth::login(&loaded, "editor", "editor-secret"), Login::Success(_)));
        assert!(matches!(auth::login(&loaded, "newbie", "x"), Login::FirstLogin(_)));
    }

    /// A file written by the first version (schema 1, no password column)
    fn old_database(db: &TempDb) {
        let sql = Connection::open(&db.0).unwrap();
        sql.execute_batch(
            "CREATE TABLE users (username TEXT PRIMARY KEY, role TEXT NOT NULL);
             INSERT INTO users VALUES ('admin', 'ADMIN');
             CREATE TABLE departments (id INTEGER PRIMARY KEY, code TEXT NOT NULL, name TEXT NOT NULL);
             CREATE TABLE teachers (id INTEGER PRIMARY KEY, department_id INTEGER, full_name TEXT, max_weekly_hours INTEGER);
             CREATE TABLE classrooms (id INTEGER PRIMARY KEY, code TEXT, building_name TEXT, floor INTEGER, capacity INTEGER, room_type TEXT, has_projector INTEGER, equipment TEXT);
             CREATE TABLE courses (id INTEGER PRIMARY KEY, code TEXT, name TEXT, department_id INTEGER, class_year INTEGER, student_count INTEGER, weekly_hours INTEGER, required_room_type TEXT, projector_required INTEGER, required_equipment TEXT);
             CREATE TABLE availability (id INTEGER PRIMARY KEY, teacher_id INTEGER, kind TEXT, day TEXT, start_time TEXT, end_time TEXT);
             CREATE TABLE schedule (id INTEGER PRIMARY KEY, course_id INTEGER, teacher_id INTEGER, classroom_id INTEGER, day TEXT, start_time TEXT, end_time TEXT);
             CREATE TABLE pending (id INTEGER PRIMARY KEY, requested_by TEXT, kind TEXT, course_id INTEGER, teacher_id INTEGER, classroom_id INTEGER, day TEXT, start_time TEXT, end_time TEXT, entry_id INTEGER);
             CREATE TABLE history (seq INTEGER PRIMARY KEY, timestamp INTEGER, username TEXT, action TEXT);
             PRAGMA user_version = 1;",
        )
        .unwrap();
    }

    #[test]
    fn a_version_1_database_loads_and_is_upgraded_by_saving() {
        let db = TempDb::new("v1");
        old_database(&db);

        let mut loaded = load(&db.0).unwrap();
        assert!(matches!(auth::login(&loaded, "admin", ""), Login::FirstLogin(_)));

        auth::first_password(&mut loaded, "admin", "upgraded-pw").unwrap();
        save(&loaded, &db.0).unwrap();
        let version: i64 = Connection::open(&db.0)
            .unwrap()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert!(version >= 2, "upgraded to version {version}");
        let again = load(&db.0).unwrap();
        assert!(matches!(auth::login(&again, "admin", "upgraded-pw"), Login::Success(_)));
    }
}
