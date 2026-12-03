// Faculties, programs and teachers who teach outside their own faculty.

mod common;

use std::fs;
use std::path::PathBuf;

use common::{at, sample_store};
use timetable::model::{Classroom, Course, Department, Faculty, Program, RoomType, Teacher, Weekday};
use timetable::repository::DataStore;
use timetable::service::hierarchy;
use timetable::service::schedule_service::{add_entry, find_conflicts};

const MON: Weekday = Weekday::Monday;
const TUE: Weekday = Weekday::Tuesday;
const WED: Weekday = Weekday::Wednesday;

/// sample_store, plus:
///   Faculty 1 ENG holds departments 1 and 2, faculty 2 SCI holds department 3 MATH.
///   Department 1 has programs 1 SE and 2 CS.
///   Teacher 3 is a mathematician (department 3) with a 4 hour weekly limit.
///   Courses 5 SE201 (program SE) and 6 CS201 (program CS), both department 1
///   year 2, like the department-wide course 3 YZM201.
///   Course 7 MAT101 is a mathematics course of department 3.
///   Classroom 5 is one more big room.
fn university() -> DataStore {
    let mut store = sample_store();
    store.add_faculty(Faculty::new(1, "ENG", "Faculty of Engineering").unwrap()).unwrap();
    store.add_faculty(Faculty::new(2, "SCI", "Faculty of Science").unwrap()).unwrap();
    store.set_department_faculty(1, Some(1)).unwrap();
    store.set_department_faculty(2, Some(1)).unwrap();
    store
        .add_department(Department::new(3, "MATH", "Mathematics").unwrap().in_faculty(Some(2)))
        .unwrap();
    store.add_program(Program::new(1, 1, "SE", "Software Engineering").unwrap()).unwrap();
    store.add_program(Program::new(2, 1, "CS", "Computer Science").unwrap()).unwrap();
    store.add_teacher(Teacher::new(3, 3, "Selin Arslan", 4).unwrap()).unwrap();

    let course = |id, code, department, program| {
        Course::new(id, code, "Some course", department, 2, 30, 4, RoomType::Classroom, false)
            .unwrap()
            .in_program(program)
    };
    store.add_course(course(5, "SE201", 1, Some(1))).unwrap();
    store.add_course(course(6, "CS201", 1, Some(2))).unwrap();
    store.add_course(course(7, "MAT101", 3, None)).unwrap();
    store
        .add_classroom(Classroom::new(5, "A104", "A Blok", 1, 60, RoomType::Classroom, true).unwrap())
        .unwrap();
    store
}

// ------------------------------------------------------------ student groups

#[test]
fn two_programs_of_one_department_can_have_lessons_at_the_same_time() {
    let mut store = university();
    add_entry(&mut store, 5, 1, 1, MON, at(10), at(12)).unwrap();
    add_entry(&mut store, 6, 2, 4, MON, at(10), at(12)).unwrap();
    assert!(find_conflicts(&store).is_empty());
    assert_eq!(store.schedule()[0].program_id(), Some(1));
}

#[test]
fn a_department_wide_course_clashes_with_every_program() {
    let mut store = university();
    add_entry(&mut store, 5, 1, 1, MON, at(10), at(12)).unwrap();
    let problem = add_entry(&mut store, 3, 2, 4, MON, at(11), at(13)).unwrap_err();
    assert!(problem.contains("Student group conflict"), "{problem}");
}

#[test]
fn the_same_program_still_clashes() {
    let mut store = university();
    store
        .add_course(Course::new(8, "SE202", "x", 1, 2, 30, 4, RoomType::Classroom, false).unwrap().in_program(Some(1)))
        .unwrap();
    add_entry(&mut store, 5, 1, 1, MON, at(10), at(12)).unwrap();
    assert!(add_entry(&mut store, 8, 2, 4, MON, at(10), at(11)).is_err());
}

// ----------------------------------------------------------- the hierarchy

#[test]
fn a_course_program_must_exist_and_be_in_the_course_department() {
    let mut store = university();
    store.add_program(Program::new(3, 2, "CE", "Computer Engineering").unwrap()).unwrap();
    let course = |program| {
        Course::new(9, "X1", "x", 1, 1, 10, 2, RoomType::Classroom, false).unwrap().in_program(Some(program))
    };
    assert!(store.add_course(course(3)).is_err(), "program 3 is in department 2");
    assert!(store.add_course(course(99)).is_err(), "program 99 does not exist");
    assert!(store.add_course(course(1)).is_ok());
}

#[test]
fn records_in_use_cannot_be_removed() {
    let mut store = university();
    assert!(store.remove_faculty(1).is_err(), "faculty 1 has departments");
    assert!(store.remove_department(1).is_err(), "department 1 has programs");
    assert!(store.remove_program(1).is_err(), "course 5 is in program 1");

    store.remove_course(5).unwrap();
    store.remove_program(1).unwrap();
    store.set_department_faculty(3, None).unwrap();
    store.remove_teacher(3).unwrap();
    store.remove_course(7).unwrap();
    store.remove_department(3).unwrap();
    store.remove_faculty(2).unwrap();
}

#[test]
fn codes_are_unique_and_parents_must_exist() {
    let mut store = university();
    assert!(store.add_faculty(Faculty::new(3, "eng", "Again").unwrap()).is_err());
    assert!(store.add_faculty(Faculty::new(1, "NEW", "Same id").unwrap()).is_err());
    assert!(store.add_program(Program::new(3, 1, "se", "Again").unwrap()).is_err());
    assert!(store.add_program(Program::new(3, 42, "XX", "No department").unwrap()).is_err());
    assert!(store
        .add_department(Department::new(4, "PHY", "Physics").unwrap().in_faculty(Some(42)))
        .is_err());
    assert!(store.set_department_faculty(1, Some(42)).is_err());
    assert!(Faculty::new(0, "X", "x").is_err());
    assert!(Program::new(1, 1, " ", "x").is_err());
}

#[test]
fn moving_a_course_to_another_program_moves_its_lessons() {
    let mut store = university();
    add_entry(&mut store, 5, 1, 1, MON, at(10), at(12)).unwrap();
    store.set_course_program(5, Some(2)).unwrap();
    assert_eq!(store.find_course(5).unwrap().program_id(), Some(2));
    assert_eq!(store.schedule()[0].program_id(), Some(2));
}

#[test]
fn a_program_move_that_makes_students_clash_is_refused() {
    let mut store = university();
    add_entry(&mut store, 5, 1, 1, MON, at(10), at(12)).unwrap();
    add_entry(&mut store, 6, 2, 4, MON, at(10), at(12)).unwrap();
    assert!(store.set_course_program(6, Some(1)).is_err());
    assert!(store.set_course_program(6, None).is_err());
    // nothing changed
    assert_eq!(store.find_course(6).unwrap().program_id(), Some(2));
    assert!(find_conflicts(&store).is_empty());
}

// --------------------------------------------------- cross-faculty teachers

#[test]
fn a_teacher_can_teach_in_another_faculty() {
    let mut store = university();
    add_entry(&mut store, 1, 3, 1, MON, at(10), at(12)).unwrap();
    assert!(hierarchy::is_visiting(&store, 3, 1));
    assert!(!hierarchy::is_visiting(&store, 1, 1));
    assert!(hierarchy::is_outside_department(&store, 3, 1));
    assert_eq!(hierarchy::home_faculty(&store, 3), Some(2));
    assert_eq!(hierarchy::other_faculties(&store, 3), vec![1]);
    assert_eq!(hierarchy::minutes_by_faculty(&store, 3), vec![(Some(1), 120)]);
}

#[test]
fn a_department_without_a_faculty_is_never_visiting() {
    let mut store = university();
    store.set_department_faculty(1, None).unwrap();
    assert!(!hierarchy::is_visiting(&store, 3, 1));
}

#[test]
fn the_weekly_limit_counts_every_faculty() {
    let mut store = university();
    add_entry(&mut store, 7, 3, 1, TUE, at(10), at(12)).unwrap(); // own faculty
    add_entry(&mut store, 1, 3, 1, MON, at(10), at(12)).unwrap(); // engineering
    let problem = add_entry(&mut store, 2, 3, 1, WED, at(10), at(11)).unwrap_err();
    assert!(problem.contains("Weekly hour limit"), "{problem}");
    assert_eq!(
        hierarchy::minutes_by_faculty(&store, 3),
        vec![(Some(1), 120), (Some(2), 120)]
    );
}

#[test]
fn a_teacher_is_busy_in_every_faculty() {
    let mut store = university();
    add_entry(&mut store, 1, 3, 1, MON, at(10), at(12)).unwrap();
    let problem = add_entry(&mut store, 7, 3, 4, MON, at(11), at(12)).unwrap_err();
    assert!(problem.contains("Teacher conflict"), "{problem}");
}

// ------------------------------------------------------------------ saving

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("timetable_hier_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        TempDir(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The parts of a store this file is about, to compare before and after saving
fn hierarchy_of(store: &DataStore) -> String {
    format!(
        "{:?}\n{:?}\n{:?}\n{:?}\n{:?}",
        store.faculties(),
        store.departments(),
        store.programs(),
        store.courses(),
        store.schedule()
    )
}

#[test]
fn csv_keeps_the_hierarchy() {
    let mut store = university();
    add_entry(&mut store, 5, 1, 1, MON, at(10), at(12)).unwrap();
    add_entry(&mut store, 6, 3, 4, MON, at(10), at(12)).unwrap();
    let dir = TempDir::new("csv");
    timetable::storage::save(&store, &dir.0).unwrap();
    let loaded = timetable::storage::load(&dir.0).unwrap();
    assert_eq!(hierarchy_of(&loaded), hierarchy_of(&store));
    assert!(find_conflicts(&loaded).is_empty());
}

#[test]
fn a_csv_folder_from_before_faculties_still_loads() {
    let dir = TempDir::new("old_csv");
    fs::create_dir_all(&dir.0).unwrap();
    fs::write(dir.0.join("departments.csv"), "id,code,name\n1,YZM,Yazilim\n").unwrap();
    fs::write(
        dir.0.join("courses.csv"),
        "id,code,name,department_id,class_year,student_count,weekly_hours,required_room_type,projector_required,required_equipment\n\
         1,YZM101,Giris,1,1,30,3,CLASSROOM,true,\n",
    )
    .unwrap();
    let loaded = timetable::storage::load(&dir.0).unwrap();
    assert!(loaded.faculties().is_empty());
    assert_eq!(loaded.find_department(1).unwrap().faculty_id(), None);
    assert_eq!(loaded.find_course(1).unwrap().program_id(), None);
}

#[cfg(feature = "sqlite")]
mod sqlite {
    use super::*;
    use rusqlite::Connection;
    use timetable::storage::sqlite::{load, save};

    struct TempDb(PathBuf);

    impl TempDb {
        fn new(name: &str) -> TempDb {
            let path = std::env::temp_dir().join(format!("timetable_hier_{name}_{}.db", std::process::id()));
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
    fn sqlite_keeps_the_hierarchy() {
        let mut store = university();
        add_entry(&mut store, 5, 1, 1, MON, at(10), at(12)).unwrap();
        add_entry(&mut store, 6, 3, 4, MON, at(10), at(12)).unwrap();
        let db = TempDb::new("roundtrip");
        save(&store, &db.0).unwrap();
        let loaded = load(&db.0).unwrap();
        assert_eq!(hierarchy_of(&loaded), hierarchy_of(&store));
    }

    #[test]
    fn a_version_2_database_loads_and_is_upgraded_by_saving() {
        let db = TempDb::new("v2");
        Connection::open(&db.0)
            .unwrap()
            .execute_batch(
                "CREATE TABLE users (username TEXT PRIMARY KEY, role TEXT NOT NULL, password_hash TEXT NOT NULL DEFAULT '');
                 INSERT INTO users VALUES ('admin', 'ADMIN', '');
                 CREATE TABLE departments (id INTEGER PRIMARY KEY, code TEXT NOT NULL, name TEXT NOT NULL);
                 INSERT INTO departments VALUES (1, 'YZM', 'Yazilim');
                 CREATE TABLE teachers (id INTEGER PRIMARY KEY, department_id INTEGER, full_name TEXT, max_weekly_hours INTEGER);
                 CREATE TABLE classrooms (id INTEGER PRIMARY KEY, code TEXT, building_name TEXT, floor INTEGER, capacity INTEGER, room_type TEXT, has_projector INTEGER, equipment TEXT);
                 CREATE TABLE courses (id INTEGER PRIMARY KEY, code TEXT, name TEXT, department_id INTEGER, class_year INTEGER, student_count INTEGER, weekly_hours INTEGER, required_room_type TEXT, projector_required INTEGER, required_equipment TEXT);
                 INSERT INTO courses VALUES (1, 'YZM101', 'Giris', 1, 1, 30, 3, 'CLASSROOM', 1, '');
                 CREATE TABLE availability (id INTEGER PRIMARY KEY, teacher_id INTEGER, kind TEXT, day TEXT, start_time TEXT, end_time TEXT);
                 CREATE TABLE schedule (id INTEGER PRIMARY KEY, course_id INTEGER, teacher_id INTEGER, classroom_id INTEGER, day TEXT, start_time TEXT, end_time TEXT);
                 CREATE TABLE pending (id INTEGER PRIMARY KEY, requested_by TEXT, kind TEXT, course_id INTEGER, teacher_id INTEGER, classroom_id INTEGER, day TEXT, start_time TEXT, end_time TEXT, entry_id INTEGER);
                 CREATE TABLE history (seq INTEGER PRIMARY KEY, timestamp INTEGER, username TEXT, action TEXT);
                 PRAGMA user_version = 2;",
            )
            .unwrap();

        let mut loaded = load(&db.0).unwrap();
        assert!(loaded.faculties().is_empty());
        assert_eq!(loaded.find_course(1).unwrap().program_id(), None);

        // put the old department in a faculty and give it a program
        loaded.add_faculty(Faculty::new(1, "ENG", "Engineering").unwrap()).unwrap();
        loaded.set_department_faculty(1, Some(1)).unwrap();
        loaded.add_program(Program::new(1, 1, "SE", "Software").unwrap()).unwrap();
        loaded.set_course_program(1, Some(1)).unwrap();
        save(&loaded, &db.0).unwrap();

        let version: i64 = Connection::open(&db.0)
            .unwrap()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert!(version >= 3, "upgraded to version {version}");
        let again = load(&db.0).unwrap();
        assert_eq!(again.find_department(1).unwrap().faculty_id(), Some(1));
        assert_eq!(again.find_course(1).unwrap().program_id(), Some(1));
    }
}
