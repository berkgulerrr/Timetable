// Step 6 of the roadmap: moving a lesson (what dragging it in the week grid
// does), the lessons behind each conflict, and the dashboard's numbers.

mod common;

use common::{at, sample_store};
use timetable::model::{ChangeRequest, Faculty, Role, ScheduleEntry, User, Weekday};
use timetable::repository::DataStore;
use timetable::service::dashboard;
use timetable::service::schedule_service::{add_entry, check_move, conflicts, move_entry};
use timetable::service::workflow::{self, Outcome};

/// Lesson 1: YZM101 (year 1) Monday 9-11 in A101 by teacher 1;
/// lesson 2: YZM102 (year 1) Monday 11-13 in A103 by teacher 2
fn two_lessons() -> DataStore {
    let mut store = sample_store();
    add_entry(&mut store, 1, 1, 1, Weekday::Monday, at(9), at(11)).unwrap();
    add_entry(&mut store, 2, 2, 4, Weekday::Monday, at(11), at(13)).unwrap();
    store
}

fn place(store: &DataStore, id: u32) -> (Weekday, u16, u16, u32) {
    let e = store.find_schedule_entry(id).unwrap();
    (e.day(), e.start_time().hour(), e.end_time().hour(), e.classroom_id())
}

#[test]
fn a_moved_lesson_keeps_its_id_and_its_course() {
    let mut store = two_lessons();
    move_entry(&mut store, 1, 4, Weekday::Tuesday, at(14), at(16)).unwrap();
    assert_eq!(place(&store, 1), (Weekday::Tuesday, 14, 16, 4));
    let moved = store.find_schedule_entry(1).unwrap();
    assert_eq!((moved.course_id(), moved.teacher_id()), (1, 1));
    assert_eq!(store.schedule().len(), 2);
    // the index follows the move
    assert_eq!(store.lessons_of_teacher_on(1, Weekday::Monday).count(), 0);
    assert_eq!(store.lessons_in_room_on(4, Weekday::Tuesday).count(), 1);
}

#[test]
fn a_lesson_may_move_over_its_own_old_place() {
    let mut store = two_lessons();
    // 8-10 overlaps its old 9-11, which is free once it moves
    move_entry(&mut store, 1, 1, Weekday::Monday, at(8), at(10)).unwrap();
    assert_eq!(place(&store, 1), (Weekday::Monday, 8, 10, 1));
}

#[test]
fn a_move_that_breaks_a_rule_changes_nothing() {
    let mut store = two_lessons();
    // the same students have lesson 2 at 11-13
    let problem = check_move(&store, 1, 1, Weekday::Monday, at(11), at(13)).unwrap_err();
    assert!(problem.contains("Student group"), "{problem}");
    assert_eq!(move_entry(&mut store, 1, 1, Weekday::Monday, at(11), at(13)).unwrap_err(), problem);
    assert_eq!(place(&store, 1), (Weekday::Monday, 9, 11, 1));
    // A102 seats 10, the course has 30 students
    assert!(check_move(&store, 1, 2, Weekday::Friday, at(9), at(11)).unwrap_err().to_lowercase().contains("capacity"));
    assert!(check_move(&store, 99, 1, Weekday::Friday, at(9), at(11)).is_err());
}

#[test]
fn a_course_with_all_its_hours_placed_can_still_move() {
    let mut store = two_lessons();
    // YZM101 has 6 weekly hours: 2 already, 4 more
    add_entry(&mut store, 1, 1, 1, Weekday::Wednesday, at(9), at(11)).unwrap();
    add_entry(&mut store, 1, 1, 1, Weekday::Thursday, at(9), at(11)).unwrap();
    assert!(add_entry(&mut store, 1, 1, 1, Weekday::Friday, at(9), at(11)).is_err());
    // the lesson being moved is not counted twice
    check_move(&store, 1, 1, Weekday::Friday, at(9), at(11)).unwrap();
}

#[test]
fn an_editors_move_waits_for_approval() {
    let mut store = two_lessons();
    let editor = User::new("editor", Role::Editor).unwrap();
    let admin = User::new("admin", Role::Admin).unwrap();
    let request = ChangeRequest::MoveEntry {
        entry_id: 1,
        classroom_id: 1,
        day: Weekday::Friday,
        start: at(9),
        end: at(11),
    };
    let Outcome::Pending(id) = workflow::request_change(&mut store, &editor, request.clone()).unwrap() else {
        panic!("an editor's change should wait");
    };
    assert_eq!(place(&store, 1), (Weekday::Monday, 9, 11, 1));
    assert!(store.history().last().unwrap().action().contains("move schedule entry [1]"));
    workflow::approve(&mut store, &admin, id).unwrap();
    assert_eq!(place(&store, 1), (Weekday::Friday, 9, 11, 1));

    // a move into a clash is refused before it is queued
    let clash = ChangeRequest::MoveEntry { entry_id: 1, classroom_id: 1, day: Weekday::Monday, start: at(11), end: at(13) };
    assert!(workflow::request_change(&mut store, &editor, clash).is_err());
    assert!(store.pending().is_empty());
}

#[test]
fn a_queued_move_survives_saving_as_csv() {
    let mut store = two_lessons();
    let request = ChangeRequest::MoveEntry { entry_id: 2, classroom_id: 4, day: Weekday::Friday, start: at(13), end: at(15) };
    store.add_pending("editor", request.clone()).unwrap();
    let dir = std::env::temp_dir().join(format!("timetable_move_csv_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    timetable::storage::save(&store, &dir).unwrap();
    let loaded = timetable::storage::load(&dir).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(loaded.pending()[0].request(), &request);
}

#[cfg(feature = "sqlite")]
#[test]
fn a_version_4_database_takes_a_queued_move_after_the_upgrade() {
    use rusqlite::Connection;
    use timetable::storage::sqlite::{load, save};

    let path = std::env::temp_dir().join(format!("timetable_move_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut store = two_lessons();
    store.add_pending("editor", ChangeRequest::RemoveEntry { entry_id: 1 }).unwrap();
    save(&store, &path).unwrap();
    // turn it back into a version 4 file: the old pending table, which
    // allowed only ADD and REMOVE, and no locked column (version 6)
    Connection::open(&path)
        .unwrap()
        .execute_batch(
            "CREATE TABLE pending_old (
                 id INTEGER PRIMARY KEY CHECK (id >= 1), requested_by TEXT NOT NULL,
                 kind TEXT NOT NULL CHECK (kind IN ('ADD', 'REMOVE')),
                 course_id INTEGER, teacher_id INTEGER, classroom_id INTEGER,
                 day TEXT, start_time TEXT, end_time TEXT, entry_id INTEGER);
             INSERT INTO pending_old SELECT * FROM pending;
             DROP TABLE pending;
             ALTER TABLE pending_old RENAME TO pending;
             ALTER TABLE schedule DROP COLUMN locked;
             PRAGMA user_version = 4;",
        )
        .unwrap();

    let mut loaded = load(&path).unwrap();
    assert_eq!(loaded.pending().len(), 1);
    let request = ChangeRequest::MoveEntry { entry_id: 2, classroom_id: 1, day: Weekday::Friday, start: at(9), end: at(11) };
    loaded.add_pending("editor", request.clone()).unwrap();
    save(&loaded, &path).unwrap();
    let again = load(&path).unwrap();
    let version: i64 = Connection::open(&path)
        .unwrap()
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(version, 6);
    assert_eq!(again.pending().len(), 2);
    assert_eq!(again.pending()[1].request(), &request);
}

#[test]
fn each_conflict_names_its_lessons() {
    let mut store = two_lessons();
    // a lesson loaded from a file is not checked: teacher 1 twice at once
    let entry = ScheduleEntry::new(3, 3, 1, 3, 1, 2, Weekday::Monday, at(10), at(12)).unwrap();
    store.add_schedule_entry(entry);
    let found = conflicts(&store);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].entries, [1, 3]);
    assert!(found[0].text.contains("Teacher conflict"));
}

#[test]
fn the_dashboard_counts_per_faculty() {
    let mut store = two_lessons();
    store.add_faculty(Faculty::new(1, "MUH", "Muhendislik").unwrap()).unwrap();
    store.set_department_faculty(1, Some(1)).unwrap();
    // YZM201 (6 hours) fully placed
    for day in [Weekday::Tuesday, Weekday::Wednesday, Weekday::Thursday] {
        add_entry(&mut store, 3, 2, 4, day, at(14), at(16)).unwrap();
    }
    // and a conflict inside the faculty
    store.add_schedule_entry(ScheduleEntry::new(9, 4, 1, 1, 1, 3, Weekday::Monday, at(9), at(10)).unwrap());

    let board = dashboard::dashboard(&store);
    assert_eq!(board.lessons, 6);
    assert_eq!(board.conflicts, 2); // teacher 1 and room A101, both with lesson 1
    let muh = board.faculties[0];
    assert_eq!(muh.faculty_id, Some(1));
    // courses 1 and 2 have 2 of 6 hours, 3 is complete, 4 has its 1 hour of 6
    assert_eq!((muh.departments, muh.courses, muh.complete, muh.partial, muh.unscheduled), (1, 4, 1, 3, 0));
    assert_eq!((muh.lessons, muh.conflicts), (6, 2));
    // department 2 is in no faculty and has no courses
    assert_eq!(board.faculties[1].faculty_id, None);
    assert_eq!(board.faculties[1].departments, 1);

    let yzm101 = board.courses.iter().find(|c| c.course_id == 1).unwrap();
    assert_eq!((yzm101.scheduled_minutes, yzm101.missing_minutes()), (120, 240));
    let teacher2 = board.teachers.iter().find(|t| t.teacher_id == 2).unwrap();
    assert_eq!(teacher2.minutes, 8 * 60);
    assert!((teacher2.share() - 8.0 / 20.0).abs() < 1e-9);
    assert_eq!(board.rooms.len(), 4);
    assert_eq!(board.rooms_overall.unused, 2);
}
