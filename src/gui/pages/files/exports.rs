// The Export part of the files page: the timetable as filtered on the
// timetable page, one timetable per teacher / room / student group, a
// calendar file for Google Calendar or Outlook, and the room-utilization
// report.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Ui};

use super::{open_in_browser, section};
use crate::export::calendar::{Date, Term};
use crate::export::{self, Audience, FileKind};
use crate::gui::app::App;
use crate::gui::i18n::{lang, pick, t};
use crate::service::room_usage::{self, Window};

/// What the export part remembers between frames
pub struct ExportState {
    audience: Audience,
    each_format: EachFormat,
    /// The first day of the term as typed, e.g. "2027-02-15"
    term_start: String,
    weeks: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum EachFormat {
    Html,
    Csv,
    Calendar,
}

impl Default for ExportState {
    fn default() -> ExportState {
        ExportState {
            audience: Audience::Teachers,
            each_format: EachFormat::Html,
            term_start: Date::today().next(crate::model::Weekday::Monday).to_string(),
            weeks: 14,
        }
    }
}

impl ExportState {
    fn term(&self) -> Result<Term, String> {
        let first_day = Date::parse(&self.term_start).ok_or_else(|| {
            pick(
                format!("Dönem başlangıcı [{}] bir tarih değil (ör. 2027-02-15).", self.term_start.trim()),
                format!("The term start [{}] is not a date (e.g. 2027-02-15).", self.term_start.trim()),
            )
        })?;
        Ok(Term { first_day, weeks: self.weeks })
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    section(
        ui,
        t("Dışa aktar", "Export"),
        t(
            "PDF için HTML sayfasını açıp yazdırın veya \"PDF olarak kaydet\"i seçin. Takvim (.ics) dosyası Google Takvim'e (Ayarlar > İçe aktar) veya Outlook'a eklenir; bir web adresine konduğunda abone olunabilir.",
            "For a PDF, open the HTML page and print it or choose \"Save as PDF\". A calendar (.ics) file goes into Google Calendar (Settings > Import) or Outlook; put on a web address, it can be subscribed to.",
        ),
    );
    term_fields(app, ui);
    ui.add_space(6.0);
    current_view(app, ui);
    ui.add_space(10.0);
    one_each(app, ui);
    ui.add_space(10.0);
    room_report(app, ui);
}

/// The term the calendar files repeat over
fn term_fields(app: &mut App, ui: &mut Ui) {
    let state = &mut app.files.exports;
    ui.horizontal(|ui| {
        ui.label(t("Takvim için dönem başlangıcı:", "Term starts (for calendars):"));
        ui.add(egui::TextEdit::singleline(&mut state.term_start).desired_width(100.0));
        ui.add(egui::DragValue::new(&mut state.weeks).range(1..=52));
        ui.label(t("hafta", "weeks"));
        match state.term() {
            Ok(term) => ui.weak(pick(
                format!("(son gün {})", term.last_day()),
                format!("(last day {})", term.last_day()),
            )),
            Err(_) => ui.colored_label(egui::Color32::from_rgb(214, 140, 40), t("tarih değil", "not a date")),
        };
    });
}

/// The timetable as filtered on the timetable page
fn current_view(app: &mut App, ui: &mut Ui) {
    let count = app.timetable.filter.apply(&app.store).len();
    ui.label(pick(
        format!("Ders programı sayfasındaki görünüm ({count} ders, filtreler uygulanır):"),
        format!("The view on the timetable page ({count} lesson(s), its filters apply):"),
    ));
    ui.horizontal(|ui| {
        if ui.add_enabled(count > 0, egui::Button::new("📊 Excel (CSV)…")).clicked()
            && let Some(path) = save_dialog("CSV", "csv", t("ders_programi.csv", "timetable.csv"))
        {
            let entries = app.timetable.filter.apply(&app.store);
            let text = export::schedule_csv_in(&app.store, &entries, lang());
            let result = export::write_file(&path, &text);
            app.report(
                result,
                &pick(
                    format!("{count} ders {} dosyasına yazıldı.", path.display()),
                    format!("Wrote {count} lesson(s) to {}.", path.display()),
                ),
            );
        }
        if ui
            .add_enabled(count > 0, egui::Button::new(t("🖨 Yazdırılabilir sayfa / PDF…", "🖨 Printable page / PDF…")))
            .clicked()
            && let Some(path) = save_dialog("HTML", "html", t("ders_programi.html", "timetable.html"))
        {
            let entries = app.timetable.filter.apply(&app.store);
            let text = export::schedule_html_in(&app.store, &entries, t("Ders Programı", "Timetable"), lang());
            write_page(app, &path, &text);
        }
        if ui.add_enabled(count > 0, egui::Button::new(t("📅 Takvim (.ics)…", "📅 Calendar (.ics)…"))).clicked() {
            match app.files.exports.term() {
                Err(problem) => app.error(problem),
                Ok(term) => {
                    if let Some(path) = save_dialog("iCalendar", "ics", t("ders_programi.ics", "timetable.ics")) {
                        let entries = app.timetable.filter.apply(&app.store);
                        let text = export::calendar::schedule_ics(
                            &app.store,
                            &entries,
                            t("Ders Programı", "Timetable"),
                            term,
                            lang(),
                        );
                        let result = export::write_file(&path, &text);
                        app.report(
                            result,
                            &pick(
                                format!("{count} ders {} haftalık takvim olarak {} dosyasına yazıldı.", term.weeks, path.display()),
                                format!("Wrote {count} lesson(s) as a {}-week calendar to {}.", term.weeks, path.display()),
                            ),
                        );
                    }
                }
            }
        }
        if let Some(path) = app.files.last_html.clone()
            && ui.button(t("Son sayfayı tekrar aç", "Open the last page again")).clicked()
        {
            open_in_browser(&path);
        }
    });
}

/// One timetable per teacher, room or student group
fn one_each(app: &mut App, ui: &mut Ui) {
    let audience = app.files.exports.audience;
    let timetables = export::timetables(&app.store, audience, lang()).len();
    ui.horizontal(|ui| {
        let state = &mut app.files.exports;
        egui::ComboBox::from_id_salt("export_audience")
            .selected_text(state.audience.label(lang()))
            .show_ui(ui, |ui| {
                for audience in Audience::ALL {
                    ui.selectable_value(&mut state.audience, audience, audience.label(lang()));
                }
            });
        ui.label(pick(format!("{timetables} ayrı program"), format!("{timetables} timetable(s)")));
    });
    let mut action = None;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(timetables > 0, egui::Button::new(t("🖨 Tek kitapçık (her biri ayrı sayfada)…", "🖨 One booklet (a page each)…")))
            .clicked()
        {
            action = Some(Each::Booklet);
        }
        ui.separator();
        let state = &mut app.files.exports;
        egui::ComboBox::from_id_salt("export_each_format")
            .selected_text(format_label(state.each_format))
            .show_ui(ui, |ui| {
                for format in [EachFormat::Html, EachFormat::Csv, EachFormat::Calendar] {
                    ui.selectable_value(&mut state.each_format, format, format_label(format));
                }
            });
        if ui
            .add_enabled(timetables > 0, egui::Button::new(t("📁 Her biri ayrı dosya…", "📁 A file each…")))
            .clicked()
        {
            action = Some(Each::Folder);
        }
    });
    match action {
        Some(Each::Booklet) => {
            let name = format!("{}.html", audience.name());
            if let Some(path) = save_dialog("HTML", "html", &name) {
                let sets = export::timetables(&app.store, audience, lang());
                let text = export::booklet_html(&app.store, &sets, audience.label(lang()), lang());
                write_page(app, &path, &text);
            }
        }
        Some(Each::Folder) => {
            let kind = match app.files.exports.each_format {
                EachFormat::Html => Ok(FileKind::Html),
                EachFormat::Csv => Ok(FileKind::Csv),
                EachFormat::Calendar => app.files.exports.term().map(FileKind::Calendar),
            };
            match kind {
                Err(problem) => app.error(problem),
                Ok(kind) => {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        let sets = export::timetables(&app.store, audience, lang());
                        let files = export::each_file(&app.store, &sets, kind, lang());
                        match export::write_files(&dir, &files) {
                            Ok(n) => app.ok(pick(
                                format!("{n} dosya {} klasörüne yazıldı.", dir.display()),
                                format!("Wrote {n} file(s) to {}.", dir.display()),
                            )),
                            Err(problem) => app.error(problem),
                        }
                    }
                }
            }
        }
        None => {}
    }
}

enum Each {
    Booklet,
    Folder,
}

fn format_label(format: EachFormat) -> &'static str {
    match format {
        EachFormat::Html => t("Yazdırılabilir sayfa (HTML)", "Printable page (HTML)"),
        EachFormat::Csv => "Excel (CSV)",
        EachFormat::Calendar => t("Takvim (.ics)", "Calendar (.ics)"),
    }
}

/// How much each classroom is used
fn room_report(app: &mut App, ui: &mut Ui) {
    let window = Window::default();
    ui.label(pick(
        format!(
            "Derslik kullanımı: her dersliğin {}–{} arası hafta içi zamanın ne kadarında ders olduğu ve ne kadar dolu olduğu.",
            window.start, window.end
        ),
        format!(
            "Room utilization: how much of the weekdays {}–{} each room holds lessons, and how full it is.",
            window.start, window.end
        ),
    ));
    let rooms = app.store.classrooms().len();
    ui.horizontal(|ui| {
        if ui.add_enabled(rooms > 0, egui::Button::new(t("🖨 Rapor sayfası…", "🖨 Report page…"))).clicked()
            && let Some(path) = save_dialog("HTML", "html", t("derslik_kullanimi.html", "room_utilization.html"))
        {
            let text = export::room_usage_html(&app.store, &window, lang());
            write_page(app, &path, &text);
        }
        if ui.add_enabled(rooms > 0, egui::Button::new("📊 Excel (CSV)…")).clicked()
            && let Some(path) = save_dialog("CSV", "csv", t("derslik_kullanimi.csv", "room_utilization.csv"))
        {
            let text = export::room_usage_csv(&app.store, &window, lang());
            let usage = room_usage::overall(&room_usage::room_usage(&app.store, &window));
            let result = export::write_file(&path, &text);
            app.report(
                result,
                &pick(
                    format!(
                        "{} derslik yazıldı (ortalama zaman kullanımı %{:.0}): {}",
                        usage.rooms,
                        usage.time_share * 100.0,
                        path.display()
                    ),
                    format!(
                        "Wrote {} room(s) (time used on average {:.0}%): {}",
                        usage.rooms,
                        usage.time_share * 100.0,
                        path.display()
                    ),
                ),
            );
        }
    });
}

fn save_dialog(filter: &str, extension: &str, name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(filter, &[extension])
        .set_file_name(name)
        .save_file()
}

/// Writes an HTML page and opens it in the browser
fn write_page(app: &mut App, path: &Path, text: &str) {
    match export::write_file(path, text) {
        Ok(()) => {
            open_in_browser(path);
            app.ok(pick(
                format!("{} yazıldı ve tarayıcıda açıldı.", path.display()),
                format!("Wrote {} and opened it in the browser.", path.display()),
            ));
            app.files.last_html = Some(path.to_path_buf());
        }
        Err(problem) => app.error(problem),
    }
}
