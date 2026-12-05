// Step 5 of the roadmap: student numbers from the student information
// system, one timetable per teacher / room / student group, the iCalendar
// file and the room-utilization report.

use timetable::export::calendar::{self, Date, Term};
use timetable::export::{self, Audience, FileKind};
use timetable::import::{self, Kind, Mode};
use timetable::lang::Lang;
use timetable::model::{Time, Weekday};
use timetable::repository::DataStore;
use timetable::service::room_usage::{self, Window};
use timetable::service::schedule_service::add_entry;

fn at(hour: u16) -> Time {
    Time::new(hour, 0).unwrap()
}

fn import(store: &mut DataStore, kind: Kind, text: &str) {
    let report = import::import(store, kind, text, Mode::AllOrNothing).unwrap();
    assert!(report.applied, "{kind:?}: {:?}", report.problems);
}

/// One department with an English program; three rooms, one never used.
/// Lessons: 1 BLM101 Mon 9-11 D101, 2 BLM102 (program) Tue 9-11 D101,
/// 3 BLM201 Wed 13-15 D201, 4 BLM101 Sat 10-12 D201
fn store() -> DataStore {
    let mut store = DataStore::new();
    import(&mut store, Kind::Faculties, "code,name\nMUH,Muhendislik\n");
    import(&mut store, Kind::Departments, "code,name,faculty\nBLM,Bilgisayar,MUH\n");
    import(&mut store, Kind::Programs, "code,name,department\nBLM-EN,Ingilizce,BLM\n");
    import(
        &mut store,
        Kind::Teachers,
        "full_name,department,max_weekly_hours\nAyşe Yılmaz,BLM,20\nCan Demir,BLM,20\n",
    );
    import(
        &mut store,
        Kind::Classrooms,
        "code,building,floor,capacity,room_type\nD101,\"A Blok, Kuzey\",1,40,CLASSROOM\nD201,A Blok,2,30,CLASSROOM\nD301,B Blok,3,50,CLASSROOM\n",
    );
    import(
        &mut store,
        Kind::Courses,
        "code,name,department,class_year,student_count,weekly_hours,program\n\
         BLM101,Programlama,BLM,1,30,4,\n\
         BLM102,Veri Yapıları,BLM,1,30,2,BLM-EN\n\
         BLM201,Algoritmalar,BLM,2,20,2,\n",
    );
    let course = |code: &str| store.find_course_by_code(code).unwrap().id();
    let (c101, c102, c201) = (course("BLM101"), course("BLM102"), course("BLM201"));
    add_entry(&mut store, c101, 1, 1, Weekday::Monday, at(9), at(11)).unwrap();
    add_entry(&mut store, c102, 2, 1, Weekday::Tuesday, at(9), at(11)).unwrap();
    add_entry(&mut store, c201, 1, 2, Weekday::Wednesday, at(13), at(15)).unwrap();
    add_entry(&mut store, c101, 1, 2, Weekday::Saturday, at(10), at(12)).unwrap();
    store
}

fn ids(entries: &[&timetable::model::ScheduleEntry]) -> Vec<u32> {
    let mut ids: Vec<u32> = entries.iter().map(|e| e.id()).collect();
    ids.sort_unstable();
    ids
}

// ------------------------------------------------- one timetable per person

#[test]
fn there_is_a_timetable_for_each_teacher_and_each_used_room() {
    let store = store();
    let teachers = export::timetables(&store, Audience::Teachers, Lang::Tr);
    let titles: Vec<&str> = teachers.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, ["Ayşe Yılmaz", "Can Demir"]);
    assert_eq!(ids(&teachers[0].entries), [1, 3, 4]);
    assert_eq!(teachers[0].file_stem, "1-Ayşe_Yılmaz");

    let rooms = export::timetables(&store, Audience::Rooms, Lang::En);
    let stems: Vec<&str> = rooms.iter().map(|t| t.file_stem.as_str()).collect();
    assert_eq!(stems, ["D101", "D201"]); // D301 has no lessons
    assert_eq!(ids(&rooms[1].entries), [3, 4]);
}

#[test]
fn a_program_group_sees_its_own_and_the_department_wide_lessons() {
    let store = store();
    let groups = export::timetables(&store, Audience::Groups, Lang::Tr);
    let found: Vec<(&str, Vec<u32>)> = groups.iter().map(|g| (g.title.as_str(), ids(&g.entries))).collect();
    assert_eq!(
        found,
        [
            ("BLM 1. sınıf – BLM-EN", vec![1, 2, 4]),
            ("BLM 1. sınıf – ortak dersler", vec![1, 4]),
            ("BLM 2. sınıf", vec![3]),
        ]
    );
    let names: Vec<String> = export::each_file(&store, &groups, FileKind::Csv, Lang::Tr)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["BLM-EN-1.csv", "BLM-1.csv", "BLM-2.csv"]);
}

#[test]
fn the_booklet_puts_each_timetable_on_its_own_page() {
    let store = store();
    let rooms = export::timetables(&store, Audience::Rooms, Lang::En);
    let html = export::booklet_html(&store, &rooms, "Rooms <all>", Lang::En);
    assert_eq!(html.matches("<div class=\"page\">").count(), 2);
    assert!(html.contains("break-before: page"));
    assert!(html.contains("<title>Rooms &lt;all&gt;</title>"));
    assert!(html.contains("D101 (A Blok, Kuzey)"));
    assert!(html.ends_with("</html>\n"));

    let dir = std::env::temp_dir().join(format!("timetable_each_{}", std::process::id()));
    let files = export::each_file(&store, &rooms, FileKind::Html, Lang::En);
    assert_eq!(export::write_files(&dir, &files), Ok(2));
    assert!(dir.join("D201.html").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

// --------------------------------------------------------------- calendar

#[test]
fn every_lesson_becomes_a_weekly_event_from_its_first_day_in_the_term() {
    let store = store();
    let entries: Vec<_> = store.schedule().iter().collect();
    // the term starts on a Wednesday: Monday's lesson first falls 5 days later
    let term = Term { first_day: Date::new(2027, 2, 17).unwrap(), weeks: 14 };
    assert_eq!(term.last_day(), Date::new(2027, 5, 25).unwrap());
    let ics = calendar::schedule_ics(&store, &entries, "BLM, bahar", term, Lang::En);

    assert!(ics.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n"));
    assert!(ics.ends_with("END:VCALENDAR\r\n"));
    assert_eq!(ics.matches("BEGIN:VEVENT").count(), 4);
    assert_eq!(ics.matches("RRULE:FREQ=WEEKLY;COUNT=14").count(), 4);
    assert!(ics.contains("DTSTART;TZID=Europe/Istanbul:20270222T090000"));
    assert!(ics.contains("DTEND;TZID=Europe/Istanbul:20270222T110000"));
    assert!(ics.contains("DTSTART;TZID=Europe/Istanbul:20270217T130000")); // Wednesday, the first day
    assert!(ics.contains("DTSTART;TZID=Europe/Istanbul:20270220T100000")); // Saturday
    assert!(ics.contains("UID:lesson-1-20270217@timetable-planner"));
    // ',' and ';' in values are escaped, line breaks written as \n
    assert!(ics.contains("X-WR-CALNAME:BLM\\, bahar"));
    assert!(ics.contains("LOCATION:D101\\, A Blok\\, Kuzey"));
    assert!(ics.contains("DESCRIPTION:Teacher: Ayşe Yılmaz\\nDepartment: BLM\\nYear: 1"));
    // every line ends with CRLF and none is longer than 75 bytes
    assert!(!ics.replace("\r\n", "").contains('\n'));
    assert!(ics.split("\r\n").all(|line| line.len() <= 75));
}

// -------------------------------------------------------- room utilization

#[test]
fn room_use_is_counted_inside_the_teaching_week() {
    let store = store();
    let window = Window::default();
    assert_eq!(window.minutes(), 5 * 8 * 60);
    let usage = room_usage::room_usage(&store, &window);
    assert_eq!(usage.len(), 3);

    let d101 = &usage[0];
    assert_eq!((d101.lessons, d101.minutes, d101.minutes_outside), (2, 240, 0));
    assert!((d101.time_share() - 0.1).abs() < 1e-9);
    assert!((d101.seat_share() - 0.75).abs() < 1e-9); // 30 students in 40 seats

    let d201 = &usage[1];
    assert_eq!((d201.lessons, d201.minutes, d201.minutes_outside), (2, 120, 120)); // Saturday is outside
    assert!((d201.seat_share() - 25.0 / 30.0).abs() < 1e-9); // 20 and 30 students in 30 seats

    assert_eq!((usage[2].lessons, usage[2].time_share(), usage[2].seat_share()), (0, 0.0, 0.0));
    let all = room_usage::overall(&usage);
    assert_eq!((all.rooms, all.unused), (3, 1));
    assert!((all.time_share - 360.0 / 7200.0).abs() < 1e-9);

    let csv = export::room_usage_csv(&store, &window, Lang::En);
    assert_eq!(csv.lines().count(), 4);
    assert!(csv.contains("D101;A Blok, Kuzey;CLASSROOM;40;2;4;10;75;0"), "{csv}");
    assert!(csv.contains("D201;A Blok;CLASSROOM;30;2;2;5;83;2"), "{csv}"); // 2 hours in the week, 2 outside
    let html = export::room_usage_html(&store, &window, Lang::En);
    assert!(html.contains("3 rooms, 1 never used"));
    // the least used room comes first
    assert!(html.find("D301").unwrap() < html.find("D101").unwrap());
}

// ------------------------------------------- student information system

#[test]
fn student_numbers_are_set_and_rooms_that_became_too_small_are_listed() {
    let mut store = store();
    assert_eq!(import::template(Kind::Enrollments), "course,student_count\r\nBLM101,62\r\n");
    let file = "Ders Kodu;Kayıtlı\nblm101;45\nBLM201;25\n";
    let report = import::import(&mut store, Kind::Enrollments, file, Mode::AllOrNothing).unwrap();
    assert!(report.applied, "{:?}", report.problems);
    assert_eq!((report.rows, report.added), (2, 2));
    assert_eq!(store.find_course_by_code("BLM101").unwrap().student_count(), 45);
    assert_eq!(store.find_course_by_code("BLM201").unwrap().student_count(), 25);
    // BLM101 is in D101 (40 seats) and D201 (30 seats)
    assert_eq!(
        report.warnings,
        [
            "BLM101: 45 students, but room D101 on MONDAY 09:00 seats 40",
            "BLM101: 45 students, but room D201 on SATURDAY 10:00 seats 30",
        ]
    );
    assert!(report.summary(Lang::En).contains("Updated the student number of 2 course(s)"));
    assert!(report.summary(Lang::En).contains("2 lesson(s) are now in a room that is too small"));
}

#[test]
fn registrations_are_counted_once_per_student() {
    let mut store = store();
    let file = "student_no,course_code,term\n\
                1001,BLM101,2027B\n1002,BLM101,2027B\n1001,blm101,2027B\n\
                1001,BLM102,2027B\n1003,BLM999,2027B\n";
    let check = import::import(&mut store, Kind::Enrollments, file, Mode::CheckOnly).unwrap();
    assert_eq!(check.ignored_columns, ["term"]);
    assert_eq!((check.rows, check.added, check.applied), (5, 2, false));
    assert_eq!(check.problems.len(), 1);
    assert_eq!(check.problems[0].line, 6);
    assert!(check.problems[0].message.contains("BLM999"));
    assert_eq!(store.find_course_by_code("BLM101").unwrap().student_count(), 30);

    let refused = import::import(&mut store, Kind::Enrollments, file, Mode::AllOrNothing).unwrap();
    assert!(!refused.applied);
    assert_eq!(store.find_course_by_code("BLM101").unwrap().student_count(), 30);

    let done = import::import(&mut store, Kind::Enrollments, file, Mode::SkipBadRows).unwrap();
    assert!(done.applied);
    assert_eq!(store.find_course_by_code("BLM101").unwrap().student_count(), 2);
    assert_eq!(store.find_course_by_code("BLM102").unwrap().student_count(), 1);
    assert!(done.warnings.is_empty());
}

#[test]
fn a_student_number_file_must_say_how_many() {
    let mut store = store();
    let problem = import::import(&mut store, Kind::Enrollments, "course\nBLM101\n", Mode::CheckOnly).unwrap_err();
    assert!(problem.contains("student_count"), "{problem}");

    let twice = "course,student_count\nBLM101,40\nBLM101,41\nBLM201,0\n";
    let report = import::import(&mut store, Kind::Enrollments, twice, Mode::CheckOnly).unwrap();
    let lines: Vec<usize> = report.problems.iter().map(|p| p.line).collect();
    assert_eq!(lines, [3, 4], "{:?}", report.problems);
    assert!(report.problems[0].message.contains("twice"));
}
