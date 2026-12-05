// Exporting the timetable for Excel and for printing / PDF.
//
// Without outside crates the program can't write .xlsx or .pdf files itself,
// so it writes the two formats those programs open best:
//   - CSV for Excel: ';' separated with a UTF-8 BOM, which is what Excel
//     expects on a Turkish system (',' is the decimal sign there).
//   - A self-contained HTML page with a weekly grid. Open it in a browser and
//     print it, or "Save as PDF", to get the PDF.
// Besides one timetable, it writes one per teacher, room or student group
// (a booklet with a page each, or a file each), an iCalendar file for
// Google Calendar / Outlook (calendar.rs) and a room-utilization report.

pub mod calendar;

use std::fs;
use std::path::Path;

use crate::csv;
use crate::lang::Lang;
use crate::model::{ScheduleEntry, Weekday};
use crate::repository::DataStore;
use crate::service::room_usage::{self, RoomUsage, Window};

const EXCEL_SEP: char = ';';

/// The given lessons as CSV text for Excel, in the order given
pub fn schedule_csv(store: &DataStore, entries: &[&ScheduleEntry]) -> String {
    schedule_csv_in(store, entries, Lang::Tr)
}

/// `schedule_csv` with the column names in the given language
pub fn schedule_csv_in(store: &DataStore, entries: &[&ScheduleEntry], lang: Lang) -> String {
    let mut text = String::from('\u{feff}');
    let header: [&str; 10] = match lang {
        Lang::Tr => [
            "Gun",
            "Baslangic",
            "Bitis",
            "Ders kodu",
            "Ders adi",
            "Ogretim elemani",
            "Derslik",
            "Bina",
            "Bolum",
            "Sinif",
        ],
        Lang::En => [
            "Day",
            "Start",
            "End",
            "Course code",
            "Course name",
            "Teacher",
            "Classroom",
            "Building",
            "Department",
            "Year",
        ],
    };
    text.push_str(&csv::line(&header, EXCEL_SEP));
    for e in entries {
        let row = Row::of(store, e);
        text.push_str(&csv::line(
            &[
                e.day().name().to_string(),
                e.start_time().to_string(),
                e.end_time().to_string(),
                row.course_code,
                row.course_name,
                row.teacher,
                row.room,
                row.building,
                row.department,
                e.class_year().to_string(),
            ],
            EXCEL_SEP,
        ));
    }
    text
}

/// The given lessons as a printable weekly timetable, one column per day
pub fn schedule_html(store: &DataStore, entries: &[&ScheduleEntry], title: &str) -> String {
    schedule_html_in(store, entries, title, Lang::Tr)
}

/// `schedule_html` with its texts in the given language
pub fn schedule_html_in(store: &DataStore, entries: &[&ScheduleEntry], title: &str, lang: Lang) -> String {
    let mut html = page_start(title, lang);
    html.push_str(&week_html(store, entries, title, lang));
    html.push_str("</body>\n</html>\n");
    html
}

/// The top of an HTML page, up to and including `<body>`
fn page_start(title: &str, lang: Lang) -> String {
    let mut html = String::new();
    html.push_str(&format!("<!doctype html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n", lang.code()));
    html.push_str(&format!("<title>{}</title>\n", escape_html(title)));
    html.push_str(STYLE);
    html.push_str("</head>\n<body>\n");
    html
}

/// One heading and weekly grid
fn week_html(store: &DataStore, entries: &[&ScheduleEntry], title: &str, lang: Lang) -> String {
    // Monday to Friday always, the weekend only when something is on it
    let days: Vec<Weekday> = Weekday::ALL
        .into_iter()
        .filter(|d| (*d as usize) < 5 || entries.iter().any(|e| e.day() == *d))
        .collect();

    let mut html = String::new();
    html.push_str(&format!("<h1>{}</h1>\n", escape_html(title)));
    html.push_str(&format!(
        "<p class=\"meta\">{} {}</p>\n",
        entries.len(),
        lang.t(
            "ders &middot; yazdırmak veya PDF olarak kaydetmek için Ctrl+P",
            "lesson(s) &middot; Ctrl+P to print or save as PDF"
        )
    ));
    html.push_str("<div class=\"week\">\n");
    for day in days {
        html.push_str(&format!(
            "<section class=\"day\"><h2>{}</h2>\n",
            lang.day(day)
        ));
        let mut of_day: Vec<&&ScheduleEntry> = entries.iter().filter(|e| e.day() == day).collect();
        of_day.sort_by_key(|e| (e.start_time(), e.id()));
        if of_day.is_empty() {
            html.push_str(&format!("<p class=\"empty\">{}</p>\n", lang.t("Ders yok", "No lessons")));
        }
        for e in of_day {
            let row = Row::of(store, e);
            html.push_str(&format!(
                "<article class=\"lesson\"><div class=\"time\">{}&ndash;{}</div>\
                 <div class=\"course\"><b>{}</b> {}</div>\
                 <div>{}</div><div class=\"room\">{} &middot; {} &middot; {}</div></article>\n",
                e.start_time(),
                e.end_time(),
                escape_html(&row.course_code),
                escape_html(&row.course_name),
                escape_html(&row.teacher),
                escape_html(&row.room),
                escape_html(&row.department),
                lang.pick(format!("{}. sınıf", e.class_year()), format!("year {}", e.class_year()))
            ));
        }
        html.push_str("</section>\n");
    }
    html.push_str("</div>\n");
    html
}

/// Whose timetables to write one by one
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    Teachers,
    Rooms,
    /// The students of one department and year (and program)
    Groups,
}

impl Audience {
    pub const ALL: [Audience; 3] = [Audience::Teachers, Audience::Rooms, Audience::Groups];

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Audience::Teachers => lang.t("Her öğretim elemanı", "Each teacher"),
            Audience::Rooms => lang.t("Her derslik", "Each room"),
            Audience::Groups => lang.t("Her öğrenci grubu (bölüm ve sınıf)", "Each student group (department and year)"),
        }
    }

    /// "teachers", for file and folder names
    pub fn name(self) -> &'static str {
        match self {
            Audience::Teachers => "teachers",
            Audience::Rooms => "rooms",
            Audience::Groups => "groups",
        }
    }
}

/// The timetable of one teacher, room or student group
#[derive(Debug, Clone, PartialEq)]
pub struct Timetable<'a> {
    pub title: String,
    /// A file name without the extension, safe on every system
    pub file_stem: String,
    pub entries: Vec<&'a ScheduleEntry>,
}

/// One timetable for every teacher, room or student group that has lessons.
/// A department whose courses are split into programs gives one group per
/// program (its own lessons and the department-wide ones), and one more for
/// the department-wide lessons alone.
pub fn timetables(store: &DataStore, audience: Audience, lang: Lang) -> Vec<Timetable<'_>> {
    let mut out = Vec::new();
    match audience {
        Audience::Teachers => {
            for teacher in store.teachers() {
                let entries: Vec<_> = store.lessons_of_teacher(teacher.id()).collect();
                if !entries.is_empty() {
                    let name = teacher.full_name();
                    out.push(Timetable {
                        title: name.to_string(),
                        file_stem: file_stem(&format!("{}-{name}", teacher.id())),
                        entries,
                    });
                }
            }
        }
        Audience::Rooms => {
            for room in store.classrooms() {
                let entries: Vec<_> = Weekday::ALL
                    .iter()
                    .flat_map(|&day| store.lessons_in_room_on(room.id(), day))
                    .collect();
                if !entries.is_empty() {
                    out.push(Timetable {
                        title: format!("{} ({})", room.code(), room.building_name()),
                        file_stem: file_stem(room.code()),
                        entries,
                    });
                }
            }
        }
        Audience::Groups => {
            let mut groups: Vec<(String, u32, u32)> = store
                .schedule()
                .iter()
                .map(|e| {
                    let code = store.find_department(e.department_id()).map_or("?", |d| d.code());
                    (code.to_string(), e.department_id(), e.class_year())
                })
                .collect();
            groups.sort();
            groups.dedup();
            for (code, department, year) in groups {
                // with no program given, every lesson of the year
                let lessons = |program: Option<u32>| {
                    Weekday::ALL
                        .iter()
                        .flat_map(move |&day| store.lessons_of_group_on(department, year, program, day))
                };
                // a program's students: its lessons and the department-wide
                // ones; the department-wide lessons alone otherwise
                let of_year = |program: Option<u32>| -> Vec<&ScheduleEntry> {
                    lessons(program)
                        .filter(|e| program.is_some() || e.program_id().is_none())
                        .collect()
                };
                let year_label = lang.pick(format!("{year}. sınıf"), format!("year {year}"));
                let mut programs: Vec<u32> = lessons(None).filter_map(|e| e.program_id()).collect();
                programs.sort_unstable();
                programs.dedup();
                for &program in &programs {
                    let program_code = store.find_program(program).map_or("?", |p| p.code());
                    out.push(Timetable {
                        title: format!("{code} {year_label} – {program_code}"),
                        file_stem: file_stem(&format!("{program_code}-{year}")),
                        entries: of_year(Some(program)),
                    });
                }
                let common = of_year(None);
                if !common.is_empty() {
                    let title = if programs.is_empty() {
                        format!("{code} {year_label}")
                    } else {
                        format!("{code} {year_label} – {}", lang.t("ortak dersler", "common lessons"))
                    };
                    out.push(Timetable {
                        title,
                        file_stem: file_stem(&format!("{code}-{year}")),
                        entries: common,
                    });
                }
            }
        }
    }
    out
}

/// "Ayşe Yılmaz / 2" -> "Ayşe_Yılmaz_2": letters, digits and '-' kept, runs
/// of anything else become one '_'
fn file_stem(text: &str) -> String {
    let mut out = String::new();
    for c in text.trim().chars() {
        if c.is_alphanumeric() || c == '-' {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let out = out.trim_matches('_');
    if out.is_empty() { "_".to_string() } else { out.to_string() }
}

/// All the timetables in one printable page, each on its own sheet
pub fn booklet_html(store: &DataStore, timetables: &[Timetable], title: &str, lang: Lang) -> String {
    let mut html = page_start(title, lang);
    if timetables.is_empty() {
        html.push_str(&format!("<h1>{}</h1>\n", escape_html(title)));
        html.push_str(&format!("<p class=\"empty\">{}</p>\n", lang.t("Ders yok", "No lessons")));
    }
    for timetable in timetables {
        html.push_str("<div class=\"page\">\n");
        html.push_str(&week_html(store, &timetable.entries, &timetable.title, lang));
        html.push_str("</div>\n");
    }
    html.push_str("</body>\n</html>\n");
    html
}

/// What to write for each timetable in a folder
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Html,
    Csv,
    Calendar(calendar::Term),
}

impl FileKind {
    pub fn extension(self) -> &'static str {
        match self {
            FileKind::Html => "html",
            FileKind::Csv => "csv",
            FileKind::Calendar(_) => "ics",
        }
    }
}

/// (file name, contents) of one file per timetable
pub fn each_file(store: &DataStore, timetables: &[Timetable], kind: FileKind, lang: Lang) -> Vec<(String, String)> {
    timetables
        .iter()
        .map(|t| {
            let text = match kind {
                FileKind::Html => schedule_html_in(store, &t.entries, &t.title, lang),
                FileKind::Csv => schedule_csv_in(store, &t.entries, lang),
                FileKind::Calendar(term) => calendar::schedule_ics(store, &t.entries, &t.title, term, lang),
            };
            (format!("{}.{}", t.file_stem, kind.extension()), text)
        })
        .collect()
}

/// Writes `files` into `dir`; the number written
pub fn write_files(dir: &Path, files: &[(String, String)]) -> Result<usize, String> {
    for (name, text) in files {
        write_file(&dir.join(name), text)?;
    }
    Ok(files.len())
}

/// The room-utilization report for Excel
pub fn room_usage_csv(store: &DataStore, window: &Window, lang: Lang) -> String {
    let mut text = String::from('\u{feff}');
    let header: [&str; 9] = match lang {
        Lang::Tr => [
            "Derslik",
            "Bina",
            "Tur",
            "Kapasite",
            "Ders sayisi",
            "Haftalik saat",
            "Zaman kullanimi %",
            "Doluluk %",
            "Pencere disi saat",
        ],
        Lang::En => [
            "Room",
            "Building",
            "Type",
            "Capacity",
            "Lessons",
            "Hours per week",
            "Time used %",
            "Seats filled %",
            "Hours outside the window",
        ],
    };
    text.push_str(&csv::line(&header, EXCEL_SEP));
    for (room, usage) in store.classrooms().iter().zip(room_usage::room_usage(store, window)) {
        text.push_str(&csv::line(
            &[
                room.code().to_string(),
                room.building_name().to_string(),
                lang.pick(room.room_type().label(), room.room_type().name()).to_string(),
                room.capacity().to_string(),
                usage.lessons.to_string(),
                hours(usage.minutes),
                percent(usage.time_share()),
                percent(usage.seat_share()),
                hours(usage.minutes_outside),
            ],
            EXCEL_SEP,
        ));
    }
    text
}

/// The room-utilization report as a page: one line per room with a bar for
/// the share of the week it is used, the least used rooms first
pub fn room_usage_html(store: &DataStore, window: &Window, lang: Lang) -> String {
    let title = lang.t("Derslik kullanım raporu", "Room utilization report");
    let usage = room_usage::room_usage(store, window);
    let all = room_usage::overall(&usage);
    let mut html = page_start(title, lang);
    html.push_str(&format!("<h1>{title}</h1>\n"));
    let days: Vec<&str> = window.days.iter().map(|d| lang.day(*d)).collect();
    html.push_str(&format!(
        "<p class=\"meta\">{}</p>\n",
        escape_html(&lang.pick(
            format!(
                "Hafta: {}, {}–{} ({} saat). {} derslik, {} tanesi hiç kullanılmıyor. Ortalama zaman kullanımı %{}, doluluk %{}.",
                days.join(", "),
                window.start,
                window.end,
                hours(window.minutes()),
                all.rooms,
                all.unused,
                percent(all.time_share),
                percent(all.seat_share)
            ),
            format!(
                "Week: {}, {}–{} ({} hours). {} rooms, {} never used. Time used on average {}%, seats filled {}%.",
                days.join(", "),
                window.start,
                window.end,
                hours(window.minutes()),
                all.rooms,
                all.unused,
                percent(all.time_share),
                percent(all.seat_share)
            ),
        ))
    ));
    let mut rows: Vec<(&crate::model::Classroom, &RoomUsage)> = store.classrooms().iter().zip(&usage).collect();
    rows.sort_by(|a, b| {
        a.1.time_share()
            .total_cmp(&b.1.time_share())
            .then_with(|| a.0.code().cmp(b.0.code()))
    });
    let head: [&str; 8] = match lang {
        Lang::Tr => ["Derslik", "Bina", "Kapasite", "Ders", "Saat", "Zaman kullanımı", "", "Doluluk"],
        Lang::En => ["Room", "Building", "Capacity", "Lessons", "Hours", "Time used", "", "Seats filled"],
    };
    html.push_str("<table class=\"usage\">\n<tr>");
    for h in head {
        html.push_str(&format!("<th>{h}</th>"));
    }
    html.push_str("</tr>\n");
    for (room, u) in rows {
        let share = u.time_share();
        let width = (share.min(1.0) * 120.0).round();
        html.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td>\
             <td><span class=\"bar{}\" style=\"width:{width}px\"></span></td><td class=\"n\">{}%</td><td class=\"n\">{}%</td></tr>\n",
            escape_html(room.code()),
            escape_html(room.building_name()),
            room.capacity(),
            u.lessons,
            hours(u.minutes + u.minutes_outside),
            if share > 1.0 { " over" } else { "" },
            percent(share),
            percent(u.seat_share())
        ));
    }
    html.push_str("</table>\n</body>\n</html>\n");
    html
}

/// 90 -> "1.5"
fn hours(minutes: u32) -> String {
    let text = format!("{:.1}", f64::from(minutes) / 60.0);
    text.strip_suffix(".0").map_or(text.clone(), str::to_string)
}

/// 0.456 -> "46"
fn percent(share: f64) -> String {
    format!("{:.0}", share * 100.0)
}

/// Writes text to a file, with the path in the error message
pub fn write_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
    }
    fs::write(path, text).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

/// Names instead of ids for one lesson; "?" when a record is missing
struct Row {
    course_code: String,
    course_name: String,
    teacher: String,
    room: String,
    building: String,
    department: String,
}

impl Row {
    fn of(store: &DataStore, e: &ScheduleEntry) -> Row {
        let course = store.find_course(e.course_id());
        let room = store.find_classroom(e.classroom_id());
        Row {
            course_code: course.map_or("?".into(), |c| c.code().to_string()),
            course_name: course.map_or("?".into(), |c| c.name().to_string()),
            teacher: store
                .find_teacher(e.teacher_id())
                .map_or("?".into(), |t| t.full_name().to_string()),
            room: room.map_or("?".into(), |r| r.code().to_string()),
            building: room.map_or("?".into(), |r| r.building_name().to_string()),
            department: store
                .find_department(e.department_id())
                .map_or("?".into(), |d| d.code().to_string()),
        }
    }
}

/// The Turkish name of a day, e.g. "Çarşamba"
pub fn day_label(day: Weekday) -> &'static str {
    Lang::Tr.day(day)
}

/// Text that came from the user must not be read as HTML
pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

const STYLE: &str = "<style>
body { font-family: system-ui, sans-serif; margin: 24px; color: #1f2933; }
h1 { font-size: 20px; margin: 0 0 4px; }
.meta { color: #616e7c; font-size: 12px; margin: 0 0 16px; }
.week { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 8px; }
.day h2 { font-size: 14px; margin: 0 0 6px; padding-bottom: 4px; border-bottom: 2px solid #1f4e79; }
.lesson { border: 1px solid #cbd2d9; border-left: 4px solid #1f4e79; border-radius: 4px; padding: 6px; margin-bottom: 6px; font-size: 12px; break-inside: avoid; }
.time { font-weight: 600; }
.room, .empty { color: #616e7c; }
.page + .page { break-before: page; }
table.usage { border-collapse: collapse; font-size: 12px; }
.usage th, .usage td { border-bottom: 1px solid #e4e7eb; padding: 4px 8px; text-align: left; }
.usage td.n { text-align: right; }
.bar { display: inline-block; height: 8px; background: #1f4e79; vertical-align: middle; }
.bar.over { background: #c0392b; }
@media print { body { margin: 0; } @page { size: A4 landscape; margin: 10mm; } }
</style>
";
