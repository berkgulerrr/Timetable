// New after v1.0: saving to and loading from CSV files, and the Excel / HTML
// export (plan section 10.1).

mod common;

use std::fs;
use std::path::PathBuf;

use common::{at, sample_store};
use timetable::export::{schedule_csv, schedule_html};
use timetable::model::{
    Availability, AvailabilityKind, ChangeRequest, Classroom, Course, Equipment, Role, RoomType,
    User, Weekday,
};
use timetable::repository::DataStore;
use timetable::service::schedule_service::{add_entry, find_conflicts, list_sorted};
use timetable::storage::{load, save};

/// A fresh, empty folder for one test, removed when the guard is dropped
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("timetable_test_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        TempDir(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// sample_store plus one of every new kind of record
fn full_store() -> DataStore {
    let mut store = sample_store();
    store.add_user(User::new("admin", Role::Admin).unwrap()).unwrap();
    store.add_user(User::new("editor", Role::Editor).unwrap()).unwrap();

    // text with a comma, quotes and Turkish letters must survive the round trip
    let course = Course::new(5, "YZM302", "Veri \"Bilimi\", Giriş", 2, 3, 20, 3, RoomType::Classroom, true)
        .unwrap()
        .with_required_equipment(&[Equipment::Smartboard]);
    store.add_course(course).unwrap();
    let room = Classroom::new(5, "A301", "A Blok, Ek Bina", -1, 45, RoomType::Classroom, true)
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
    store.log_at(1_700_000_000, "admin", "did something, with \"quotes\"");
    store
}

#[test]
fn everything_survives_a_save_and_load() {
    let dir = TempDir::new("round_trip");
    let store = full_store();
    save(&store, &dir.0).unwrap();
    let loaded = load(&dir.0).unwrap();

    assert_eq!(loaded.departments(), store.departments());
    assert_eq!(loaded.teachers(), store.teachers());
    assert_eq!(loaded.classrooms(), store.classrooms());
    assert_eq!(loaded.courses(), store.courses());
    assert_eq!(loaded.schedule(), store.schedule());
    assert_eq!(loaded.availability(), store.availability());
    assert_eq!(loaded.users(), store.users());
    assert_eq!(loaded.pending(), store.pending());
    assert_eq!(loaded.history(), store.history());
    assert_eq!(loaded.courses()[4].name(), "Veri \"Bilimi\", Giriş");
}

#[test]
fn a_bad_value_names_the_file_and_line() {
    let dir = TempDir::new("bad_value");
    save(&full_store(), &dir.0).unwrap();
    let path = dir.0.join("teachers.csv");
    let text = fs::read_to_string(&path).unwrap().replace("Elif Kaya,20", "Elif Kaya,99");
    fs::write(&path, text).unwrap();

    let problem = load(&dir.0).unwrap_err();
    assert!(problem.starts_with("teachers.csv line 3:"), "got: {problem}");
    assert!(problem.contains("hours"), "got: {problem}");
}

#[test]
fn broken_files_are_refused() {
    let dir = TempDir::new("broken");
    assert!(load(&dir.0).unwrap_err().contains("was not found"), "missing folder");

    fs::create_dir_all(&dir.0).unwrap();
    fs::write(dir.0.join("departments.csv"), "id,code\r\n1,YZM\r\n").unwrap();
    assert!(load(&dir.0).unwrap_err().contains("expected the header"));

    fs::write(dir.0.join("departments.csv"), "id,code,name\r\n1,YZM\r\n").unwrap();
    assert!(load(&dir.0).unwrap_err().contains("expected 3 fields but found 2"));

    fs::write(dir.0.join("departments.csv"), "id,code,name\r\n1,YZM,\"open\r\n").unwrap();
    assert!(load(&dir.0).unwrap_err().contains("never closed"));

    fs::write(dir.0.join("departments.csv"), "id,code,name\r\n1,YZM,Yazilim\r\n").unwrap();
    fs::write(dir.0.join("schedule.csv"), "id,course_id,teacher_id,classroom_id,day,start_time,end_time\r\n1,9,1,1,MONDAY,10:00,12:00\r\n").unwrap();
    assert!(load(&dir.0).unwrap_err().contains("course [9] was not found"));
}

#[test]
fn a_folder_without_users_gets_an_admin() {
    let dir = TempDir::new("no_users");
    fs::create_dir_all(&dir.0).unwrap();
    fs::write(dir.0.join("departments.csv"), "id,code,name\n1,YZM,Yazilim\n").unwrap();

    let loaded = load(&dir.0).unwrap();
    assert_eq!(loaded.departments().len(), 1, "a file with plain \\n line ends loads too");
    assert_eq!(loaded.find_user("admin").map(|u| u.role()), Some(Role::Admin));
}

#[test]
fn a_loaded_lesson_in_unavailable_hours_shows_in_the_conflict_report() {
    let dir = TempDir::new("unavailable");
    let store = full_store();
    save(&store, &dir.0).unwrap();
    // hand edit: teacher 1 is now unavailable when entry 1 takes place
    fs::write(
        dir.0.join("availability.csv"),
        "id,teacher_id,kind,day,start_time,end_time\r\n1,1,UNAVAILABLE,MONDAY,11:00,12:00\r\n",
    )
    .unwrap();

    let loaded = load(&dir.0).unwrap();
    let problems = find_conflicts(&loaded);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("Entry [1]: Availability problem"), "{problems:?}");
}

#[test]
fn excel_export_uses_semicolons_and_names() {
    let store = full_store();
    let csv = schedule_csv(&store, &list_sorted(&store));
    let lines: Vec<&str> = csv.lines().collect();

    assert!(csv.starts_with('\u{feff}'), "BOM so Excel reads UTF-8");
    assert!(lines[0].contains("Gun;Baslangic;Bitis"));
    assert_eq!(lines.len(), 3, "header and two lessons");
    assert!(lines[1].starts_with("MONDAY;10:00;12:00;YZM101;Programlamaya Giris;Ahmet Yilmaz;A101"));
    assert!(
        lines[2].contains(";\"Veri \"\"Bilimi\"\", Giriş\";"),
        "a field with quotes is quoted and its quotes doubled: {}",
        lines[2]
    );
}

#[test]
fn html_export_is_a_weekly_grid_with_escaped_text() {
    let mut store = full_store();
    let course = Course::new(6, "<b>X</b>", "a & b", 2, 4, 10, 2, RoomType::Classroom, false).unwrap();
    store.add_course(course).unwrap();
    add_entry(&mut store, 6, 1, 4, Weekday::Saturday, at(9), at(10)).unwrap();

    let html = schedule_html(&store, &list_sorted(&store), "Güz <2026>");
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains("<title>Güz &lt;2026&gt;</title>"));
    assert!(html.contains("&lt;b&gt;X&lt;/b&gt;") && html.contains("a &amp; b"), "user text is escaped");
    assert!(!html.contains("<b>X</b>"));
    for day in ["Pazartesi", "Salı", "Çarşamba", "Perşembe", "Cuma", "Cumartesi"] {
        assert!(html.contains(day), "column for {day}");
    }
    assert!(!html.contains("Pazar<"), "Sunday is left out when empty");
    assert!(html.contains("10:00&ndash;12:00"));
}
