// Bulk import: many faculties, departments, programs, teachers, classrooms or
// courses at once from a CSV file (Excel: "Save as > CSV"), and the number of
// students of each course from the student information system.
//
// Unlike the saved data files (storage.rs), an import file is written by a
// person or exported from another system, so it is read loosely:
//   - the columns may come in any order and some are optional,
//   - headers may be English or Turkish ("code" or "kod", "bölüm"...),
//   - the separator may be a comma, a semicolon (Turkish Excel) or a tab,
//   - other records are named by their code ("BLM"), not by an internal id,
//     and the program gives every new record its id.
// Every row still goes through the same `new` and `add_...` checks as a
// record typed into the menu. The result is a report with the line number
// and the reason for each row that could not be taken.

use std::collections::{HashMap, HashSet};

use crate::csv;
use crate::lang::Lang;
use crate::model::{Classroom, Course, Department, Equipment, Faculty, Program, RoomType, Teacher};
use crate::repository::DataStore;

/// What one file holds
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Faculties,
    Departments,
    Programs,
    Teachers,
    Classrooms,
    Courses,
    /// Student numbers for courses already here: either a count per course,
    /// or the registrations themselves (one row per student and course) as
    /// the student information system exports them
    Enrollments,
}

/// What to do when some rows are wrong
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Only check and report; nothing changes
    CheckOnly,
    /// Take the file only when every row is right
    AllOrNothing,
    /// Take the right rows, report the others
    SkipBadRows,
}

/// One column the import understands
struct Field {
    /// The name in templates and messages
    key: &'static str,
    /// Accepted header names, after `normalize`
    names: &'static [&'static str],
    required: bool,
}

const fn field(key: &'static str, names: &'static [&'static str], required: bool) -> Field {
    Field { key, names, required }
}

const ID: Field = field("id", &["id", "no"], false);
const CODE: Field = field("code", &["code", "kod"], true);
const NAME: Field = field("name", &["name", "ad", "adi", "isim"], true);

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::Faculties,
        Kind::Departments,
        Kind::Programs,
        Kind::Teachers,
        Kind::Classrooms,
        Kind::Courses,
        Kind::Enrollments,
    ];

    /// "teachers", also the template's file name
    pub fn name(self) -> &'static str {
        match self {
            Kind::Faculties => "faculties",
            Kind::Departments => "departments",
            Kind::Programs => "programs",
            Kind::Teachers => "teachers",
            Kind::Classrooms => "classrooms",
            Kind::Courses => "courses",
            Kind::Enrollments => "enrollments",
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Kind::Faculties => lang.t("Fakülteler", "Faculties"),
            Kind::Departments => lang.t("Bölümler", "Departments"),
            Kind::Programs => lang.t("Programlar", "Programs"),
            Kind::Teachers => lang.t("Öğretim elemanları", "Teachers"),
            Kind::Classrooms => lang.t("Derslikler", "Classrooms"),
            Kind::Courses => lang.t("Dersler", "Courses"),
            Kind::Enrollments => lang.t("Öğrenci sayıları (öğrenci bilgi sistemi)", "Student numbers (student information system)"),
        }
    }

    fn fields(self) -> &'static [Field] {
        const FACULTY: Field = field("faculty", &["faculty", "faculty_code", "fakulte", "fakulte_kodu"], false);
        const DEPARTMENT: Field =
            field("department", &["department", "department_code", "bolum", "bolum_kodu"], true);
        const PROGRAM: Field = field("program", &["program", "program_code", "program_kodu"], false);
        const ROOM_TYPE: Field = field("room_type", &["room_type", "type", "derslik_turu", "tur"], true);
        const PROJECTOR: Field = field(
            "projector",
            &["projector", "has_projector", "projector_required", "projeksiyon"],
            false,
        );
        const EQUIPMENT: Field =
            field("equipment", &["equipment", "required_equipment", "ekipman"], false);
        match self {
            Kind::Faculties => &[CODE, NAME, ID],
            Kind::Departments => &[CODE, NAME, FACULTY, ID],
            Kind::Programs => &[CODE, NAME, DEPARTMENT, ID],
            Kind::Teachers => const { &[
                field("full_name", &["full_name", "name", "ad_soyad", "adi_soyadi"], true),
                DEPARTMENT,
                field(
                    "max_weekly_hours",
                    &["max_weekly_hours", "weekly_limit", "max_hours", "haftalik_limit", "max_saat"],
                    true,
                ),
                ID,
            ] },
            Kind::Classrooms => const { &[
                CODE,
                field("building", &["building", "building_name", "bina"], true),
                field("floor", &["floor", "kat"], true),
                field("capacity", &["capacity", "kapasite"], true),
                ROOM_TYPE,
                PROJECTOR,
                EQUIPMENT,
                ID,
            ] },
            Kind::Courses => const { &[
                CODE,
                NAME,
                DEPARTMENT,
                field("class_year", &["class_year", "year", "sinif"], true),
                field("student_count", &["student_count", "students", "ogrenci_sayisi"], true),
                field("weekly_hours", &["weekly_hours", "hours", "haftalik_saat"], true),
                field("room_type", &["room_type", "type", "derslik_turu", "tur"], false),
                PROJECTOR,
                EQUIPMENT,
                PROGRAM,
                ID,
            ] },
            Kind::Enrollments => const { &[
                field("course", &["course", "course_code", "code", "ders", "ders_kodu", "kod"], true),
                field("student_count", &["student_count", "students", "enrolled", "ogrenci_sayisi", "kayitli"], false),
                field(
                    "student",
                    &["student", "student_id", "student_no", "student_number", "ogrenci", "ogrenci_no", "ogrenci_numarasi"],
                    false,
                ),
            ] },
        }
    }

    /// One example row, matching `fields` without the id
    fn example(self) -> &'static [&'static str] {
        match self {
            Kind::Faculties => &["MUH", "Mühendislik Fakültesi"],
            Kind::Departments => &["BLM", "Bilgisayar Mühendisliği", "MUH"],
            Kind::Programs => &["BLM-EN", "Bilgisayar Mühendisliği (İngilizce)", "BLM"],
            Kind::Teachers => &["Ayşe Yılmaz", "BLM", "20"],
            Kind::Classrooms => &["D101", "A Blok", "1", "60", "CLASSROOM", "true", "SMARTBOARD"],
            Kind::Courses => &[
                "BLM101",
                "Programlamaya Giriş",
                "BLM",
                "1",
                "55",
                "3",
                "CLASSROOM",
                "true",
                "",
                "BLM-EN",
            ],
            Kind::Enrollments => &["BLM101", "62"],
        }
    }
}

/// A CSV file to fill in: the header and one example row. The id column is
/// left out, the program chooses the ids.
pub fn template(kind: Kind) -> String {
    let fields: Vec<&str> = kind
        .fields()
        .iter()
        .map(|f| f.key)
        .filter(|k| *k != "id")
        .take(kind.example().len())
        .collect();
    let mut text = csv::line(&fields, ',');
    text.push_str(&csv::line(kind.example(), ','));
    text
}

/// A row that could not be taken
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub kind: Kind,
    /// Data rows in the file (the header not counted)
    pub rows: usize,
    /// Rows that were (or, when only checking, would be) added; for
    /// enrollments, the courses whose student number was (would be) set
    pub added: usize,
    pub problems: Vec<Problem>,
    /// Header names the import doesn't know, so their values were not used
    pub ignored_columns: Vec<String>,
    /// True when the records are now in the store
    pub applied: bool,
    /// Things to look at that did not stop the import, e.g. a lesson whose
    /// room is now too small for the new number of students
    pub warnings: Vec<String>,
}

impl Report {
    /// One line for a status bar or the console
    pub fn summary(&self, lang: Lang) -> String {
        let kind = self.kind.label(lang).to_lowercase();
        let (rows, added, bad) = (self.rows, self.added, self.problems.len());
        if self.kind == Kind::Enrollments {
            return self.enrollment_summary(lang);
        }
        let mut text = match (self.applied, lang) {
            (true, Lang::Tr) => format!("{rows} satırdan {added} tanesi eklendi ({kind})."),
            (true, Lang::En) => format!("Added {added} of {rows} row(s) ({kind})."),
            (false, Lang::Tr) if bad == 0 => format!("{rows} satırın hepsi doğru ({kind}); henüz eklenmedi."),
            (false, Lang::En) if bad == 0 => format!("All {rows} row(s) are fine ({kind}); not added yet."),
            (false, Lang::Tr) => format!("Hiçbir şey eklenmedi: {rows} satırdan {bad} tanesinde sorun var."),
            (false, Lang::En) => format!("Nothing was added: {bad} of {rows} row(s) have a problem."),
        };
        if self.applied && bad > 0 {
            text.push_str(&lang.pick(
                format!(" {bad} satır atlandı."),
                format!(" {bad} row(s) were skipped."),
            ));
        }
        if !self.ignored_columns.is_empty() {
            text.push_str(&lang.pick(
                format!(" Kullanılmayan sütunlar: {}.", self.ignored_columns.join(", ")),
                format!(" Columns not used: {}.", self.ignored_columns.join(", ")),
            ));
        }
        text
    }

    fn enrollment_summary(&self, lang: Lang) -> String {
        let (rows, courses, bad) = (self.rows, self.added, self.problems.len());
        let mut text = match (self.applied, lang) {
            (true, Lang::Tr) => format!("{rows} satırdan {courses} dersin öğrenci sayısı güncellendi."),
            (true, Lang::En) => format!("Updated the student number of {courses} course(s) from {rows} row(s)."),
            (false, Lang::Tr) if bad == 0 => format!("{rows} satırın hepsi doğru; {courses} ders güncellenecek (henüz değil)."),
            (false, Lang::En) if bad == 0 => format!("All {rows} row(s) are fine; {courses} course(s) would be updated (not yet)."),
            (false, Lang::Tr) => format!("Hiçbir şey değişmedi: {rows} satırdan {bad} tanesinde sorun var."),
            (false, Lang::En) => format!("Nothing was changed: {bad} of {rows} row(s) have a problem."),
        };
        if self.applied && bad > 0 {
            text.push_str(&lang.pick(format!(" {bad} satır atlandı."), format!(" {bad} row(s) were skipped.")));
        }
        if !self.warnings.is_empty() {
            let n = self.warnings.len();
            text.push_str(&lang.pick(
                format!(" {n} derste derslik artık küçük kalıyor."),
                format!(" {n} lesson(s) are now in a room that is too small."),
            ));
        }
        text
    }
}

/// Reads `text` as a file of `kind` and adds its records to `store`.
/// Err only when the file as a whole can't be read (no header, a missing
/// required column, a broken quote); problems with single rows are in the
/// report. With `CheckOnly`, or with `AllOrNothing` and any problem, `store`
/// is left as it was.
pub fn import(store: &mut DataStore, kind: Kind, text: &str, mode: Mode) -> Result<Report, String> {
    let separator = detect_separator(text);
    let mut records = csv::parse(text, separator)?.into_iter();
    let (_, header) = records.next().ok_or("The file is empty.")?;

    // where each field is in the file's rows
    let fields = kind.fields();
    let mut place: Vec<Option<usize>> = vec![None; fields.len()];
    let mut ignored_columns = Vec::new();
    for (column, name) in header.iter().enumerate() {
        let clean = normalize(name);
        match fields.iter().position(|f| f.names.contains(&clean.as_str())) {
            Some(i) if place[i].is_none() => place[i] = Some(column),
            _ if clean.is_empty() => {}
            _ => ignored_columns.push(name.trim().to_string()),
        }
    }
    let missing: Vec<&str> = fields
        .iter()
        .zip(&place)
        .filter(|(f, at)| f.required && at.is_none())
        .map(|(f, _)| f.key)
        .collect();
    if !missing.is_empty() {
        let expected: Vec<&str> = fields.iter().map(|f| f.key).collect();
        return Err(format!(
            "The header lacks the column(s) {}. Expected (in any order): {}.",
            missing.join(", "),
            expected.join(", ")
        ));
    }

    let mut work = store.clone();
    let mut names = Names::of(&work);
    let mut report = Report {
        kind,
        rows: 0,
        added: 0,
        problems: Vec::new(),
        ignored_columns,
        applied: false,
        warnings: Vec::new(),
    };
    if kind == Kind::Enrollments {
        enrollments(&mut work, &mut report, fields, &place, &header, records)?;
        return Ok(finish(store, work, report, mode));
    }
    for (line, row) in records {
        report.rows += 1;
        if row.len() > header.len() && row[header.len()..].iter().any(|v| !v.trim().is_empty()) {
            report.problems.push(Problem {
                line,
                message: format!("{} fields but the header has {}", row.len(), header.len()),
            });
            continue;
        }
        let row = Row { fields, place: &place, values: &row };
        match add_row(&mut work, &mut names, kind, &row) {
            Ok(()) => report.added += 1,
            Err(message) => report.problems.push(Problem { line, message }),
        }
    }
    Ok(finish(store, work, report, mode))
}

/// Puts `work` in place of `store` when the mode and the problems allow it
fn finish(store: &mut DataStore, work: DataStore, mut report: Report, mode: Mode) -> Report {
    let take = match mode {
        Mode::CheckOnly => false,
        Mode::AllOrNothing => report.problems.is_empty(),
        Mode::SkipBadRows => true,
    };
    if take && report.added > 0 {
        *store = work;
        report.applied = true;
    } else if mode == Mode::AllOrNothing && !report.problems.is_empty() {
        report.added = 0;
    }
    report
}

/// The separator the header line uses most: ',' ';' or a tab
pub fn detect_separator(text: &str) -> char {
    let first = text.lines().next().unwrap_or("");
    [',', ';', '\t']
        .into_iter()
        .max_by_key(|&c| (first.matches(c).count(), c == ','))
        .unwrap_or(',')
}

/// "Bölüm Kodu" -> "bolum_kodu": lower case, Turkish letters without their
/// marks, spaces and dashes as underscores
fn normalize(header: &str) -> String {
    header
        .trim()
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'ı' => 'i',
            'ö' => 'o',
            'ü' => 'u',
            'ş' => 's',
            'ç' => 'c',
            'ğ' => 'g',
            ' ' | '-' => '_',
            other => other,
        })
        .filter(|c| *c != '\u{307}') // the dot left over from a lower-cased 'İ'
        .collect()
}

/// One data row, read by field key
struct Row<'a> {
    fields: &'static [Field],
    place: &'a [Option<usize>],
    values: &'a [String],
}

impl Row<'_> {
    /// The trimmed value, "" when the column is missing or the row is short
    fn get(&self, key: &str) -> &str {
        let i = self.fields.iter().position(|f| f.key == key).expect("known field");
        self.place[i]
            .and_then(|column| self.values.get(column))
            .map_or("", |v| v.trim())
    }

    fn required(&self, key: &str) -> Result<&str, String> {
        match self.get(key) {
            "" => Err(format!("{key} is empty")),
            value => Ok(value),
        }
    }

    fn number<T: std::str::FromStr>(&self, key: &str) -> Result<T, String> {
        let text = self.required(key)?;
        text.parse()
            .map_err(|_| format!("{key} [{text}] is not a valid number"))
    }

    /// The id column when given, otherwise `next`
    fn id(&self, next: u32) -> Result<u32, String> {
        match self.get("id") {
            "" => Ok(next),
            _ => self.number("id"),
        }
    }

    fn flag(&self, key: &str) -> Result<bool, String> {
        let text = self.get(key);
        match normalize(text).as_str() {
            "" | "false" | "0" | "no" | "hayir" | "h" | "yok" => Ok(false),
            "true" | "1" | "yes" | "evet" | "e" | "x" | "var" => Ok(true),
            _ => Err(format!("{key} [{text}] should be yes or no (true / false)")),
        }
    }

    fn room_type(&self, key: &str) -> Result<RoomType, String> {
        let text = self.get(key);
        if text.is_empty() {
            return Ok(RoomType::Classroom);
        }
        let clean = normalize(text);
        RoomType::parse(&clean)
            .or_else(|| RoomType::ALL.into_iter().find(|t| normalize(t.label()) == clean))
            .or(match clean.as_str() {
                "lab" => Some(RoomType::Laboratory),
                "computer_lab" | "pc_lab" => Some(RoomType::ComputerLab),
                _ => None,
            })
            .ok_or_else(|| format!("{key} [{text}] is not a room type (CLASSROOM, LABORATORY, COMPUTER_LAB)"))
    }

    fn equipment(&self) -> Result<Vec<Equipment>, String> {
        let text = self.get("equipment");
        Equipment::parse_list(text).ok_or_else(|| format!("equipment [{text}] has an unknown name"))
    }
}

/// Codes of the records that rows refer to, lower case -> id, kept up to
/// date as rows are added (a file may name a department added above it)
struct Names {
    faculties: HashMap<String, u32>,
    departments: HashMap<String, u32>,
    programs: HashMap<String, u32>,
    /// (name, department) of every teacher, to catch a second import of the
    /// same file
    teachers: HashSet<(String, u32)>,
}

impl Names {
    fn of(store: &DataStore) -> Names {
        Names {
            faculties: store.faculties().iter().map(|f| (f.code().to_lowercase(), f.id())).collect(),
            departments: store.departments().iter().map(|d| (d.code().to_lowercase(), d.id())).collect(),
            programs: store.programs().iter().map(|p| (p.code().to_lowercase(), p.id())).collect(),
            teachers: store
                .teachers()
                .iter()
                .map(|t| (t.full_name().to_lowercase(), t.department_id()))
                .collect(),
        }
    }
}

/// A record named by code, or by its id as a number
fn refer(codes: &HashMap<String, u32>, what: &str, text: &str, exists: impl Fn(u32) -> bool) -> Result<u32, String> {
    if let Some(&id) = codes.get(&text.to_lowercase()) {
        return Ok(id);
    }
    match text.parse::<u32>() {
        Ok(id) if exists(id) => Ok(id),
        _ => Err(format!("{what} [{text}] was not found")),
    }
}

fn optional_refer(
    codes: &HashMap<String, u32>,
    what: &str,
    text: &str,
    exists: impl Fn(u32) -> bool,
) -> Result<Option<u32>, String> {
    if text.is_empty() {
        return Ok(None);
    }
    refer(codes, what, text, exists).map(Some)
}

fn add_row(store: &mut DataStore, names: &mut Names, kind: Kind, row: &Row) -> Result<(), String> {
    match kind {
        Kind::Faculties => {
            let id = row.id(store.next_faculty_id())?;
            let faculty = Faculty::new(id, row.required("code")?, row.required("name")?)?;
            let code = faculty.code().to_lowercase();
            store.add_faculty(faculty)?;
            names.faculties.insert(code, id);
        }
        Kind::Departments => {
            let faculty = optional_refer(&names.faculties, "faculty", row.get("faculty"), |id| {
                store.find_faculty(id).is_some()
            })?;
            let id = row.id(store.next_department_id())?;
            let department = Department::new(id, row.required("code")?, row.required("name")?)?.in_faculty(faculty);
            let code = department.code().to_lowercase();
            store.add_department(department)?;
            names.departments.insert(code, id);
        }
        Kind::Programs => {
            let department = refer(&names.departments, "department", row.required("department")?, |id| {
                store.find_department(id).is_some()
            })?;
            let id = row.id(store.next_program_id())?;
            let program = Program::new(id, department, row.required("code")?, row.required("name")?)?;
            let code = program.code().to_lowercase();
            store.add_program(program)?;
            names.programs.insert(code, id);
        }
        Kind::Teachers => {
            let department = refer(&names.departments, "department", row.required("department")?, |id| {
                store.find_department(id).is_some()
            })?;
            let full_name = row.required("full_name")?;
            let key = (full_name.to_lowercase(), department);
            if names.teachers.contains(&key) {
                return Err(format!("{full_name} is already a teacher of this department"));
            }
            let id = row.id(store.next_teacher_id())?;
            let teacher = Teacher::new(id, department, full_name, row.number("max_weekly_hours")?)?;
            store.add_teacher(teacher)?;
            names.teachers.insert(key);
        }
        Kind::Classrooms => {
            row.required("room_type")?;
            let id = row.id(store.next_classroom_id())?;
            let room = Classroom::new(
                id,
                row.required("code")?,
                row.required("building")?,
                row.number("floor")?,
                row.number("capacity")?,
                row.room_type("room_type")?,
                row.flag("projector")?,
            )?
            .with_equipment(&row.equipment()?);
            store.add_classroom(room)?;
        }
        Kind::Courses => {
            let department = refer(&names.departments, "department", row.required("department")?, |id| {
                store.find_department(id).is_some()
            })?;
            let program = optional_refer(&names.programs, "program", row.get("program"), |id| {
                store.find_program(id).is_some()
            })?;
            let id = row.id(store.next_course_id())?;
            let course = Course::new(
                id,
                row.required("code")?,
                row.required("name")?,
                department,
                row.number("class_year")?,
                row.number("student_count")?,
                row.number("weekly_hours")?,
                row.room_type("room_type")?,
                row.flag("projector")?,
            )?
            .with_required_equipment(&row.equipment()?)
            .in_program(program);
            store.add_course(course)?;
        }
        Kind::Enrollments => unreachable!("enrollments are read by `enrollments`"),
    }
    Ok(())
}

/// The student numbers of a student-information-system file, set on the
/// courses of `store`. A file with a student_count column gives the number
/// of each course; one with only a student column lists registrations, and
/// each course gets the number of different students registered for it.
fn enrollments(
    store: &mut DataStore,
    report: &mut Report,
    fields: &'static [Field],
    place: &[Option<usize>],
    header: &[String],
    records: impl Iterator<Item = (usize, Vec<String>)>,
) -> Result<(), String> {
    let column = |key: &str| place[fields.iter().position(|f| f.key == key).expect("known field")];
    let counting = match (column("student_count"), column("student")) {
        (Some(_), _) => false,
        (None, Some(_)) => true,
        (None, None) => {
            return Err(
                "The header needs a student_count column (students per course) or a student column \
                 (one row per registration)."
                    .to_string(),
            );
        }
    };

    // (course id, first line, number), in the order the courses first appear
    let mut numbers: Vec<(u32, usize, u32)> = Vec::new();
    let mut seen: HashSet<u32> = HashSet::new();
    let mut students: HashMap<u32, HashSet<String>> = HashMap::new();
    for (line, values) in records {
        report.rows += 1;
        if values.len() > header.len() && values[header.len()..].iter().any(|v| !v.trim().is_empty()) {
            report.problems.push(Problem {
                line,
                message: format!("{} fields but the header has {}", values.len(), header.len()),
            });
            continue;
        }
        let row = Row { fields, place, values: &values };
        let read = || -> Result<(u32, Option<u32>, String), String> {
            let code = row.required("course")?;
            let course = store
                .find_course_by_code(code)
                .ok_or_else(|| format!("course [{code}] was not found"))?;
            if counting {
                Ok((course.id(), None, row.required("student")?.to_lowercase()))
            } else {
                Ok((course.id(), Some(row.number("student_count")?), String::new()))
            }
        };
        match read() {
            Ok((course, Some(number), _)) => {
                if seen.insert(course) {
                    numbers.push((course, line, number));
                } else {
                    let code = row.get("course");
                    report.problems.push(Problem { line, message: format!("course [{code}] is in the file twice") });
                }
            }
            Ok((course, None, student)) => {
                if seen.insert(course) {
                    numbers.push((course, line, 0));
                }
                students.entry(course).or_default().insert(student);
            }
            Err(message) => report.problems.push(Problem { line, message }),
        }
    }

    for (course, line, number) in numbers {
        let number = if counting { students[&course].len() as u32 } else { number };
        match store.set_course_student_count(course, number) {
            Ok(()) => {
                report.added += 1;
                let course = store.find_course(course).expect("set above");
                for lesson in store.rooms_too_small(course.id()) {
                    let room = store.find_classroom(lesson.classroom_id()).expect("checked by rooms_too_small");
                    report.warnings.push(format!(
                        "{}: {} students, but room {} on {} {} seats {}",
                        course.code(),
                        course.student_count(),
                        room.code(),
                        lesson.day().name(),
                        lesson.start_time(),
                        room.capacity()
                    ));
                }
            }
            Err(message) => {
                let code = store.find_course(course).map_or("?", |c| c.code());
                report.problems.push(Problem { line, message: format!("{code}: {message}") });
            }
        }
    }
    report.problems.sort_by_key(|p| p.line);
    Ok(())
}

/// Reads an import file. Excel in Turkish saves "CSV" in the Windows-1254
/// code page unless "CSV UTF-8" is chosen, so text that is not UTF-8 is
/// read as Windows-1254.
pub fn read_file(path: &std::path::Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    Ok(decode(bytes))
}

fn decode(bytes: Vec<u8>) -> String {
    match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(not_utf8) => not_utf8
            .into_bytes()
            .into_iter()
            .map(|b| match b {
                0xD0 => 'Ğ',
                0xDD => 'İ',
                0xDE => 'Ş',
                0xF0 => 'ğ',
                0xFD => 'ı',
                0xFE => 'ş',
                0x80 => '€',
                // the rest of the upper half matches Latin-1 where it matters
                other => char::from(other),
            })
            .collect(),
    }
}
