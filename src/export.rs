// New after v1.0 (plan section 10.1: "PDF/Excel ders programi ciktisi").
//
// Without outside crates the program can't write .xlsx or .pdf files itself,
// so it writes the two formats those programs open best:
//   - CSV for Excel: ';' separated with a UTF-8 BOM, which is what Excel
//     expects on a Turkish system (',' is the decimal sign there).
//   - A self-contained HTML page with a weekly grid. Open it in a browser and
//     print it, or "Save as PDF", to get the PDF.

use std::fs;
use std::path::Path;

use crate::csv;
use crate::lang::Lang;
use crate::model::{ScheduleEntry, Weekday};
use crate::repository::DataStore;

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
    // Monday to Friday always, the weekend only when something is on it
    let days: Vec<Weekday> = Weekday::ALL
        .into_iter()
        .filter(|d| (*d as usize) < 5 || entries.iter().any(|e| e.day() == *d))
        .collect();

    let mut html = String::new();
    html.push_str(&format!("<!doctype html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n", lang.code()));
    html.push_str(&format!("<title>{}</title>\n", escape_html(title)));
    html.push_str(STYLE);
    html.push_str("</head>\n<body>\n");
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
    html.push_str("</div>\n</body>\n</html>\n");
    html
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
@media print { body { margin: 0; } @page { size: A4 landscape; margin: 10mm; } }
</style>
";
