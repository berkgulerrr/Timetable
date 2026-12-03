// Example records so the menu has something to work with as soon as it opens.
// Two faculties, three departments, two programs, six teachers, seven
// classrooms and nine courses. The mathematics teacher belongs to the Faculty
// of Science and can be given engineering courses as a visiting teacher.

use crate::model::{
    Availability, AvailabilityKind, Classroom, Course, Department, Equipment, Faculty, Program, Role,
    RoomType, Teacher, Time, User, Weekday,
};
use crate::repository::DataStore;

/// Fills an empty DataStore with the example records.
///
/// Each `add...` returns a Result, and each one is unwrapped with `expect`.
/// If the sample data were ever wrong, the program would stop right here with
/// a clear message instead of silently starting with missing records.
pub fn load(store: &mut DataStore) {
    load_faculties(store);
    load_departments(store);
    load_programs(store);
    load_teachers(store);
    load_classrooms(store);
    load_courses(store);
    load_users(store);
    load_availability(store);
    store.log("system", "loaded the sample data");

    println!(
        "Loaded {} faculties, {} departments, {} programs, {} teachers, {} classrooms, {} courses, {} users and {} availability blocks.",
        store.faculties().len(),
        store.departments().len(),
        store.programs().len(),
        store.teachers().len(),
        store.classrooms().len(),
        store.courses().len(),
        store.users().len(),
        store.availability().len()
    );
}

/// One user per role, so every part of the menu can be tried
fn load_users(store: &mut DataStore) {
    for (name, role) in [
        ("admin", Role::Admin),
        ("editor", Role::Editor),
        ("viewer", Role::Viewer),
    ] {
        let user = User::new(name, role).expect("sample user is valid");
        store.add_user(user).expect("sample user is unique");
    }
}

fn load_availability(store: &mut DataStore) {
    use AvailabilityKind::{Preferred, Unavailable};
    let at = |hour| Time::new(hour, 0).expect("valid hour");

    for (id, teacher_id, kind, day, start, end) in [
        (1, 1, Unavailable, Weekday::Friday, 13, 17), // Ahmet Yilmaz
        (2, 2, Preferred, Weekday::Tuesday, 9, 12),   // Elif Kaya
        (3, 4, Unavailable, Weekday::Monday, 9, 12),  // Zeynep Sahin
    ] {
        let block = Availability::new(id, teacher_id, kind, day, at(start), at(end))
            .expect("sample availability is valid");
        store
            .add_availability(block)
            .expect("sample availability fits");
    }
}

fn load_faculties(store: &mut DataStore) {
    for (id, code, name) in [(1, "MUH", "Muhendislik Fakultesi"), (2, "FEN", "Fen Fakultesi")] {
        let faculty = Faculty::new(id, code, name).expect("sample faculty is valid");
        store.add_faculty(faculty).expect("sample faculty is unique");
    }
}

fn load_departments(store: &mut DataStore) {
    for (id, code, name, faculty) in [
        (1, "YZM", "Yazilim Muhendisligi", 1),
        (2, "BLM", "Bilgisayar Muhendisligi", 1),
        (3, "MAT", "Matematik", 2),
    ] {
        let department = Department::new(id, code, name)
            .expect("sample department is valid")
            .in_faculty(Some(faculty));
        store
            .add_department(department)
            .expect("sample department is unique");
    }
}

/// Computer Engineering is taught in Turkish and in English
fn load_programs(store: &mut DataStore) {
    for (id, code, name) in [
        (1, "BLM-TR", "Bilgisayar Muhendisligi (Turkce)"),
        (2, "BLM-EN", "Computer Engineering (English)"),
    ] {
        let program = Program::new(id, 2, code, name).expect("sample program is valid");
        store.add_program(program).expect("sample program is unique");
    }
}

fn load_teachers(store: &mut DataStore) {
    for (id, department_id, name, hours) in [
        (1, 1, "Ahmet Yilmaz", 20),
        (2, 1, "Elif Kaya", 16),
        (3, 1, "Mert Demir", 12),
        (4, 2, "Zeynep Sahin", 18),
        (5, 2, "Burak Aydin", 10),
        (6, 3, "Selin Arslan", 14), // Faculty of Science
    ] {
        let teacher =
            Teacher::new(id, department_id, name, hours).expect("sample teacher is valid");
        store
            .add_teacher(teacher)
            .expect("sample teacher is unique");
    }
}

fn load_classrooms(store: &mut DataStore) {
    use RoomType as R; // short alias, so the table below stays readable

    for (id, code, building, floor, capacity, room_type, projector) in [
        (1, "A101", "A Blok", 1, 60, R::Classroom, true),
        (2, "A102", "A Blok", 1, 40, R::Classroom, false),
        (3, "A201", "A Blok", 2, 90, R::Classroom, true),
        (4, "B105", "B Blok", 1, 30, R::ComputerLab, true),
        (5, "B106", "B Blok", 1, 25, R::ComputerLab, false),
        (6, "C001", "C Blok", 0, 35, R::Laboratory, true),
        (7, "C002", "C Blok", 0, 20, R::Laboratory, false),
    ] {
        let room = Classroom::new(id, code, building, floor, capacity, room_type, projector)
            .expect("sample classroom is valid")
            .with_equipment(sample_equipment(code));
        store
            .add_classroom(room)
            .expect("sample classroom is unique");
    }
}

/// The extra equipment of each sample classroom
fn sample_equipment(code: &str) -> &'static [Equipment] {
    match code {
        "A101" => &[Equipment::WheelchairAccess],
        "A201" => &[Equipment::Smartboard, Equipment::SoundSystem],
        "B105" => &[Equipment::Smartboard],
        "C001" => &[Equipment::VideoConference],
        _ => &[],
    }
}

fn load_courses(store: &mut DataStore) {
    use RoomType as R;

    // The lab courses are taught in sections, so their student count fits a lab
    for (id, code, name, department_id, year, students, hours, room_type, projector) in [
        // Yazilim Muhendisligi
        (
            1,
            "YZM101",
            "Programlamaya Giris",
            1,
            1,
            28,
            4,
            R::ComputerLab,
            true,
        ),
        (
            2,
            "YZM102",
            "Ayrik Matematik",
            1,
            1,
            55,
            3,
            R::Classroom,
            false,
        ),
        (
            3,
            "YZM201",
            "Nesne Yonelimli Programlama",
            1,
            2,
            28,
            4,
            R::ComputerLab,
            true,
        ),
        (
            4,
            "YZM202",
            "Veri Yapilari",
            1,
            2,
            28,
            3,
            R::Classroom,
            true,
        ),
        (
            5,
            "YZM301",
            "Yazilim Mimarisi",
            1,
            3,
            24,
            3,
            R::Classroom,
            true,
        ),
        // Bilgisayar Muhendisligi
        (
            6,
            "BLM101",
            "Bilgisayar Mimarisi",
            2,
            1,
            30,
            3,
            R::Classroom,
            false,
        ),
        (
            7,
            "BLM201",
            "Isletim Sistemleri",
            2,
            2,
            26,
            4,
            R::Laboratory,
            true,
        ),
        (
            8,
            "BLM202",
            "Bilgisayar Aglari",
            2,
            2,
            18,
            3,
            R::Laboratory,
            false,
        ),
    ] {
        let course = Course::new(
            id,
            code,
            name,
            department_id,
            year,
            students,
            hours,
            room_type,
            projector,
        )
        .expect("sample course is valid");
        // Yazilim Mimarisi needs a smartboard, which only A201 and B105 have
        let course = if code == "YZM301" {
            course.with_required_equipment(&[Equipment::Smartboard])
        } else {
            course
        };
        store.add_course(course).expect("sample course is unique");
    }

    // Only for the English program, so its students are a group of their own
    let english = Course::new(9, "BLM203E", "Technical Writing", 2, 2, 24, 3, R::Classroom, true)
        .expect("sample course is valid")
        .in_program(Some(2));
    store.add_course(english).expect("sample course is unique");
}
