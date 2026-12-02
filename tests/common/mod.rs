// Shared test helpers. Each file in tests/ is compiled on its own and not every
// file uses every helper, hence the allow.
#![allow(dead_code)]

use timetable::model::{Classroom, Course, Department, RoomType, ScheduleEntry, Teacher, Time};
use timetable::repository::DataStore;

/// Short helper so tests read `at(10)` instead of `Time::new(10, 0).unwrap()`
pub fn at(hour: u16) -> Time {
    Time::new(hour, 0).unwrap()
}

/// Java: sampleTeachers() in TeacherTest / TeacherServiceTest
pub fn sample_teachers() -> Vec<Teacher> {
    vec![
        Teacher::new(1, 250, "o.a", 25).unwrap(),
        Teacher::new(2, 250, "b.g", 20).unwrap(),
        Teacher::new(3, 300, "e.r", 34).unwrap(),
    ]
}

pub fn sample_departments() -> Vec<Department> {
    vec![
        Department::new(250, "YZM", "Yazilim Muhendisligi").unwrap(),
        Department::new(300, "BLM", "Bilgisayar Muhendisligi").unwrap(),
    ]
}

/// Shortcut for building schedule entries in tests
#[allow(clippy::too_many_arguments)]
pub fn entry(
    id: u32,
    course_id: u32,
    teacher_id: u32,
    classroom_id: u32,
    department_id: u32,
    class_year: u32,
    day: timetable::model::Weekday,
    start: Time,
    end: Time,
) -> ScheduleEntry {
    ScheduleEntry::new(
        id,
        course_id,
        teacher_id,
        classroom_id,
        department_id,
        class_year,
        day,
        start,
        end,
    )
    .unwrap()
}

/// Java: ScheduleServiceTest.sampleStore(). A fresh store for every test.
///   Departments 1 and 2. Teachers 1 and 2. Classrooms:
///     1 A101 classroom,    capacity 60, projector
///     2 A102 classroom,    capacity 10, no projector   (too small on purpose)
///     3 B105 computer lab, capacity 40, projector
///     4 A103 classroom,    capacity 60, projector      (a free big room)
///   Courses:
///     1 YZM101 dept 1 year 1, 30 students, 6 weekly hours, classroom, projector
///     2 YZM102 dept 1 year 1, 30 students, 6 weekly hours, classroom, no projector
///     3 YZM201 dept 1 year 2, 30 students, 6 weekly hours, classroom, no projector
///     4 YZM301 dept 1 year 3, 50 students, 6 weekly hours, computer lab, no projector
pub fn sample_store() -> DataStore {
    let mut store = DataStore::new();
    store
        .add_department(Department::new(1, "YZM", "Yazilim Muhendisligi").unwrap())
        .unwrap();
    store
        .add_department(Department::new(2, "BLM", "Bilgisayar Muhendisligi").unwrap())
        .unwrap();

    store
        .add_teacher(Teacher::new(1, 1, "Ahmet Yilmaz", 20).unwrap())
        .unwrap();
    store
        .add_teacher(Teacher::new(2, 1, "Elif Kaya", 20).unwrap())
        .unwrap();

    use RoomType as R;
    for (id, code, floor, capacity, room_type, projector) in [
        (1, "A101", 1, 60, R::Classroom, true),
        (2, "A102", 1, 10, R::Classroom, false),
        (3, "B105", 1, 40, R::ComputerLab, true),
        (4, "A103", 2, 60, R::Classroom, true),
    ] {
        let building = if code.starts_with('A') {
            "A Blok"
        } else {
            "B Blok"
        };
        let room =
            Classroom::new(id, code, building, floor, capacity, room_type, projector).unwrap();
        store.add_classroom(room).unwrap();
    }

    for (id, code, name, year, students, room_type, projector) in [
        (
            1,
            "YZM101",
            "Programlamaya Giris",
            1,
            30,
            R::Classroom,
            true,
        ),
        (2, "YZM102", "Ayrik Matematik", 1, 30, R::Classroom, false),
        (3, "YZM201", "Veri Yapilari", 2, 30, R::Classroom, false),
        (
            4,
            "YZM301",
            "Yazilim Mimarisi",
            3,
            50,
            R::ComputerLab,
            false,
        ),
    ] {
        let course =
            Course::new(id, code, name, 1, year, students, 6, room_type, projector).unwrap();
        store.add_course(course).unwrap();
    }
    store
}
