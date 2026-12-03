// Bulk import from CSV: templates, loose headers, the report, and the three
// modes (check only, all or nothing, skip bad rows).

use timetable::import::{self, Kind, Mode};
use timetable::lang::Lang;
use timetable::repository::DataStore;

fn run(store: &mut DataStore, kind: Kind, text: &str, mode: Mode) -> import::Report {
    import::import(store, kind, text, mode).unwrap()
}

/// A store with one faculty, two departments and a program, by import
fn base() -> DataStore {
    let mut store = DataStore::new();
    run(&mut store, Kind::Faculties, "code,name\nMUH,Muhendislik\nFEN,Fen\n", Mode::AllOrNothing);
    run(
        &mut store,
        Kind::Departments,
        "code,name,faculty\nBLM,Bilgisayar,MUH\nMAT,Matematik,FEN\nYDL,Yabanci Diller,\n",
        Mode::AllOrNothing,
    );
    run(&mut store, Kind::Programs, "code,name,department\nBLM-EN,Ingilizce,BLM\n", Mode::AllOrNothing);
    store
}

#[test]
fn every_template_imports_into_an_empty_store() {
    let mut store = DataStore::new();
    for kind in Kind::ALL {
        let report = run(&mut store, kind, &import::template(kind), Mode::AllOrNothing);
        assert!(report.problems.is_empty(), "{kind:?}: {:?}", report.problems);
        assert_eq!((report.rows, report.added, report.applied), (1, 1, true), "{kind:?}");
    }
    let course = &store.courses()[0];
    let program = store.find_program(course.program_id().unwrap()).unwrap();
    assert_eq!(program.code(), "BLM-EN");
    assert_eq!(store.departments()[0].faculty_id(), Some(store.faculties()[0].id()));
}

#[test]
fn turkish_headers_semicolons_and_any_column_order_are_understood() {
    let mut store = base();
    let text = "Bölüm;Haftalık Limit;Ad Soyad;Not\nBLM;20;Ayşe Yılmaz;x\nmat;12;Can Demir;\n";
    let report = run(&mut store, Kind::Teachers, text, Mode::AllOrNothing);
    assert_eq!(report.added, 2, "{:?}", report.problems);
    assert_eq!(report.ignored_columns, vec!["Not".to_string()]);
    let can = store.teachers().iter().find(|t| t.full_name() == "Can Demir").unwrap();
    assert_eq!(store.find_department(can.department_id()).unwrap().code(), "MAT");
    assert_eq!(can.max_weekly_hours(), 12);
}

#[test]
fn a_missing_required_column_stops_the_whole_file() {
    let mut store = base();
    let problem = import::import(&mut store, Kind::Teachers, "full_name,department\nA,BLM\n", Mode::AllOrNothing)
        .unwrap_err();
    assert!(problem.contains("max_weekly_hours"), "{problem}");
    assert!(import::import(&mut store, Kind::Teachers, "", Mode::AllOrNothing).is_err());
}

const MIXED: &str = "code,name,department,class_year,student_count,weekly_hours,room_type,projector,program
BLM101,Programlama,BLM,1,50,3,CLASSROOM,evet,
BLM102,Yanlis Bolum,XYZ,1,50,3,,,
BLM103,Sayi Degil,BLM,bir,50,3,,,
BLM104,Baska Program,MAT,1,50,3,,,BLM-EN
BLM105,Ingilizce Ders,BLM,2,30,2,lab,no,blm-en
";

#[test]
fn problems_are_reported_by_line_and_all_or_nothing_adds_nothing() {
    let mut store = base();
    let report = run(&mut store, Kind::Courses, MIXED, Mode::AllOrNothing);
    assert!(!report.applied);
    assert_eq!(report.added, 0);
    assert!(store.courses().is_empty());
    let lines: Vec<usize> = report.problems.iter().map(|p| p.line).collect();
    assert_eq!(lines, vec![3, 4, 5]);
    assert!(report.problems[0].message.contains("department [XYZ] was not found"));
    assert!(report.problems[1].message.contains("class_year [bir]"));
    assert!(report.problems[2].message.contains("belongs to department"));
    assert!(report.summary(Lang::En).contains("3 of 5"));
}

#[test]
fn checking_changes_nothing_and_skipping_keeps_the_good_rows() {
    let mut store = base();
    let check = run(&mut store, Kind::Courses, MIXED, Mode::CheckOnly);
    assert_eq!((check.added, check.applied), (2, false));
    assert!(store.courses().is_empty());

    let done = run(&mut store, Kind::Courses, MIXED, Mode::SkipBadRows);
    assert!(done.applied);
    assert_eq!(done.added, 2);
    assert_eq!(done.problems.len(), 3);
    let english = store.courses().iter().find(|c| c.code() == "BLM105").unwrap();
    assert!(english.program_id().is_some());
    assert!(!english.projector_required());
    let first = store.courses().iter().find(|c| c.code() == "BLM101").unwrap();
    assert!(first.projector_required());
}

#[test]
fn importing_the_same_file_twice_adds_nothing_new() {
    let mut store = base();
    let teachers = "full_name,department,max_weekly_hours\nAyse Yilmaz,BLM,20\n";
    let rooms = "code,building,floor,capacity,room_type\nD101,A,1,40,Derslik\n";
    assert_eq!(run(&mut store, Kind::Teachers, teachers, Mode::AllOrNothing).added, 1);
    assert_eq!(run(&mut store, Kind::Classrooms, rooms, Mode::AllOrNothing).added, 1);

    let again = run(&mut store, Kind::Teachers, teachers, Mode::AllOrNothing);
    assert!(!again.applied);
    assert!(again.problems[0].message.contains("already a teacher"));
    let again = run(&mut store, Kind::Classrooms, rooms, Mode::AllOrNothing);
    assert!(!again.applied);
    assert_eq!(store.teachers().len(), 1);
    assert_eq!(store.classrooms().len(), 1);
}

#[test]
fn a_file_may_use_records_added_above_it_and_give_its_own_ids() {
    let mut store = DataStore::new();
    let report = run(&mut store, Kind::Faculties, "id,code,name\n40,ITF,Iletisim\n7,EGT,Egitim\n", Mode::AllOrNothing);
    assert_eq!(report.added, 2);
    assert_eq!(store.find_faculty(40).unwrap().code(), "ITF");
    // the next free id is still 1
    let report = run(&mut store, Kind::Faculties, "code,name\nHUK,Hukuk\n", Mode::AllOrNothing);
    assert!(report.applied);
    assert_eq!(store.find_faculty(1).unwrap().code(), "HUK");
    // a used id is refused
    let report = run(&mut store, Kind::Faculties, "id,code,name\n7,TIP,Tip\n", Mode::AllOrNothing);
    assert!(report.problems[0].message.contains("already exists"));
}

#[test]
fn a_windows_turkish_file_is_read() {
    let path = std::env::temp_dir().join(format!("timetable_import_{}.csv", std::process::id()));
    // "Işık Dağı" in Windows-1254: ş = 0xFE, ı = 0xFD, ğ = 0xF0
    let mut bytes = b"full_name;department;max_weekly_hours\n".to_vec();
    bytes.extend_from_slice(b"I\xFE\xFDk Da\xF0\xFD;BLM;10\n");
    std::fs::write(&path, bytes).unwrap();
    let text = import::read_file(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert!(text.contains("Işık Dağı"));

    let mut store = base();
    let report = run(&mut store, Kind::Teachers, &text, Mode::AllOrNothing);
    assert_eq!(report.added, 1, "{:?}", report.problems);
}
