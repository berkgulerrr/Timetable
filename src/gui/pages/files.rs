// Saving, loading and exporting, with the native Windows file dialogs (rfd).
// The window remembers the data it saved or loaded last and opens it again at
// the next start, so the passwords in it are the ones asked at login.

use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText, Ui};

use crate::app::sample_data;
use crate::export;
use crate::gui::app::{App, Status};
use crate::gui::i18n::{lang, pick, t};
use crate::gui::{settings, widgets};
use crate::model::Permission;
use crate::repository::DataStore;
use crate::service::schedule_service;
use crate::storage;

#[derive(Clone, Copy, PartialEq)]
enum Format {
    CsvFolder,
    #[cfg(feature = "sqlite")]
    Sqlite,
}

impl Format {
    /// For the settings file: "csv" / "sqlite"
    fn key(self) -> &'static str {
        match self {
            Format::CsvFolder => "csv",
            #[cfg(feature = "sqlite")]
            Format::Sqlite => "sqlite",
        }
    }

    fn from_key(key: &str) -> Option<Format> {
        match key {
            "csv" => Some(Format::CsvFolder),
            #[cfg(feature = "sqlite")]
            "sqlite" => Some(Format::Sqlite),
            _ => None,
        }
    }
}

pub struct State {
    csv_dir: String,
    #[cfg(feature = "sqlite")]
    db_path: String,
    /// A load waiting for "Yes" in the confirmation window
    confirm_load: Option<(Format, String)>,
    /// The last exported HTML page, so it can be opened in the browser
    last_html: Option<PathBuf>,
}

impl Default for State {
    fn default() -> State {
        State {
            csv_dir: "data".to_string(),
            #[cfg(feature = "sqlite")]
            db_path: "ders_programi.db".to_string(),
            confirm_load: None,
            last_html: None,
        }
    }
}

impl State {
    fn set_path(&mut self, format: Format, path: &str) {
        match format {
            Format::CsvFolder => self.csv_dir = path.to_string(),
            #[cfg(feature = "sqlite")]
            Format::Sqlite => self.db_path = path.to_string(),
        }
    }
}

/// The data to start with: what was saved or loaded last time, or the sample
/// data when there is nothing (yet) or it can't be read
pub fn open_at_start() -> (DataStore, State, Status) {
    let mut state = State::default();
    let remembered = settings::get("data").and_then(|value| {
        let (key, path) = value.split_once(':')?;
        Some((Format::from_key(key)?, path.to_string()))
    });
    if let Some((format, path)) = remembered {
        state.set_path(format, &path);
        match load(format, &path) {
            Ok(store) => {
                let status = Status {
                    ok: true,
                    text: pick(format!("{path} açıldı."), format!("Opened {path}.")),
                };
                return (store, state, status);
            }
            Err(problem) => {
                let mut store = DataStore::new();
                sample_data::load(&mut store);
                let status = Status {
                    ok: false,
                    text: pick(
                        format!("{path} açılamadı ({problem}); örnek veriler yüklendi."),
                        format!("Could not open {path} ({problem}); the sample data is loaded."),
                    ),
                };
                return (store, state, status);
            }
        }
    }
    let mut store = DataStore::new();
    sample_data::load(&mut store);
    let status = Status {
        ok: true,
        text: t(
            "Örnek veriler yüklendi. Kendi verileriniz için: Kaydet / Yükle.",
            "Sample data loaded. For your own data: Save / Load.",
        )
        .to_string(),
    };
    (store, state, status)
}

pub fn show(app: &mut App, ui: &mut Ui) {
    widgets::heading(ui, t("Kaydet / Yükle / Dışa aktar", "Save / Load / Export"));
    let can_save = app.can(Permission::SaveData);
    let can_load = app.can(Permission::LoadData);

    #[cfg(feature = "sqlite")]
    {
        section(
            ui,
            t("SQLite veritabanı", "SQLite database"),
            t("Tüm veriler tek bir .db dosyasında.", "All the data in one .db file."),
        );
        let mut action = None;
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut app.files.db_path).desired_width(420.0));
            if ui.button(t("Var olanı seç…", "Open existing…")).clicked()
                && let Some(path) = rfd::FileDialog::new().add_filter("SQLite", &["db", "sqlite"]).pick_file()
            {
                app.files.db_path = path.display().to_string();
            }
            if ui.button(t("Yeni dosya…", "New file…")).clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("SQLite", &["db"])
                    .set_file_name("ders_programi.db")
                    .save_file()
            {
                app.files.db_path = path.display().to_string();
            }
        });
        save_load_buttons(ui, can_save, can_load, &mut action);
        match action {
            Some(true) => save(app, Format::Sqlite, app.files.db_path.clone()),
            Some(false) => app.files.confirm_load = Some((Format::Sqlite, app.files.db_path.clone())),
            None => {}
        }
        ui.add_space(12.0);
    }

    section(
        ui,
        t("CSV klasörü", "CSV folder"),
        t(
            "Her kayıt türü için bir CSV dosyası; Excel veya bir metin düzenleyiciyle açılabilir.",
            "One CSV file per kind of record; opens in Excel or a text editor.",
        ),
    );
    let mut action = None;
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut app.files.csv_dir).desired_width(420.0));
        if ui.button(t("Klasör seç…", "Choose folder…")).clicked()
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            app.files.csv_dir = dir.display().to_string();
        }
    });
    save_load_buttons(ui, can_save, can_load, &mut action);
    match action {
        Some(true) => save(app, Format::CsvFolder, app.files.csv_dir.clone()),
        Some(false) => app.files.confirm_load = Some((Format::CsvFolder, app.files.csv_dir.clone())),
        None => {}
    }
    if !can_load {
        ui.weak(t(
            "Yükleme tüm verileri değiştirdiği için yalnızca yöneticiye açıktır.",
            "Only an administrator can load, because it replaces all the data.",
        ));
    }
    ui.add_space(12.0);

    section(
        ui,
        t("Dışa aktar", "Export"),
        t(
            "Ders programı sayfasındaki filtreler uygulanır. PDF için HTML sayfasını açıp yazdırın veya \"PDF olarak kaydet\"i seçin.",
            "The filters of the timetable page apply. For a PDF, open the HTML page and print it or choose \"Save as PDF\".",
        ),
    );
    let count = app.timetable.filter.apply(&app.store).len();
    ui.label(pick(
        format!("{count} ders dışa aktarılacak."),
        format!("{count} lesson(s) will be exported."),
    ));
    ui.horizontal(|ui| {
        if ui.add_enabled(count > 0, egui::Button::new("📊 Excel (CSV)…")).clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("CSV", &["csv"])
                .set_file_name(t("ders_programi.csv", "timetable.csv"))
                .save_file()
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
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("HTML", &["html"])
                .set_file_name(t("ders_programi.html", "timetable.html"))
                .save_file()
        {
            let entries = app.timetable.filter.apply(&app.store);
            let text = export::schedule_html_in(&app.store, &entries, t("Ders Programı", "Timetable"), lang());
            match export::write_file(&path, &text) {
                Ok(()) => {
                    open_in_browser(&path);
                    app.ok(pick(
                        format!("{} yazıldı ve tarayıcıda açıldı.", path.display()),
                        format!("Wrote {} and opened it in the browser.", path.display()),
                    ));
                    app.files.last_html = Some(path);
                }
                Err(problem) => app.error(problem),
            }
        }
        if let Some(path) = app.files.last_html.clone()
            && ui.button(t("Son sayfayı tekrar aç", "Open the last page again")).clicked()
        {
            open_in_browser(&path);
        }
    });
}

fn section(ui: &mut Ui, title: &str, note: &str) {
    ui.label(RichText::new(title).size(16.0).strong());
    ui.weak(note);
}

/// "Kaydet" and "Yükle"; `action` becomes Some(true) for save, Some(false) for load
fn save_load_buttons(ui: &mut Ui, can_save: bool, can_load: bool, action: &mut Option<bool>) {
    ui.horizontal(|ui| {
        if ui.add_enabled(can_save, egui::Button::new(t("💾 Kaydet", "💾 Save"))).clicked() {
            *action = Some(true);
        }
        if ui.add_enabled(can_load, egui::Button::new(t("📂 Yükle", "📂 Load"))).clicked() {
            *action = Some(false);
        }
    });
}

fn save(app: &mut App, format: Format, path: String) {
    let name = app.user().username().to_string();
    // logged first, so the saved history includes the save itself
    app.store.log(&name, &format!("saved the data to {path}"));
    let result = match format {
        Format::CsvFolder => storage::save(&app.store, Path::new(&path)),
        #[cfg(feature = "sqlite")]
        Format::Sqlite => storage::sqlite::save(&app.store, Path::new(&path)),
    };
    if result.is_ok() {
        remember(format, &path);
    }
    app.report(result, &pick(format!("Kaydedildi: {path}"), format!("Saved: {path}")));
}

fn load(format: Format, path: &str) -> Result<DataStore, String> {
    match format {
        Format::CsvFolder => storage::load(Path::new(path)),
        #[cfg(feature = "sqlite")]
        Format::Sqlite => storage::sqlite::load(Path::new(path)),
    }
}

/// Opened again at the next start
fn remember(format: Format, path: &str) {
    let full = std::fs::canonicalize(path).map_or_else(|_| path.to_string(), |p| {
        // canonicalize gives \\?\C:\... on Windows; the plain form reads better
        p.display().to_string().trim_start_matches(r"\\?\").to_string()
    });
    settings::set("data", &format!("{}:{full}", format.key()));
}

/// "Loading replaces everything in memory" - shown on top of every page
pub fn confirm_load_window(app: &mut App, ui: &mut Ui) {
    let Some((format, path)) = app.files.confirm_load.clone() else {
        return;
    };
    let mut answer = None;
    egui::Window::new(t("Verileri yükle", "Load data"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ui.ctx(), |ui| {
            ui.label(pick(format!("{path} yüklenecek."), format!("{path} will be loaded.")));
            ui.label(t(
                "Bellekteki tüm veriler bununla değiştirilecek ve yüklenen verilerdeki bir kullanıcıyla yeniden giriş yapmanız gerekecek. Devam edilsin mi?",
                "All the data in memory will be replaced, and you will log in again with a user of the loaded data. Continue?",
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(t("Evet, yükle", "Yes, load")).clicked() {
                    answer = Some(true);
                }
                if ui.button(t("Vazgeç", "Cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
    let Some(yes) = answer else { return };
    app.files.confirm_load = None;
    if !yes {
        return;
    }

    match load(format, &path) {
        Ok(mut loaded) => {
            let name = app.user().username().to_string();
            loaded.log(&name, &format!("loaded the data from {path}"));
            app.store = loaded;
            remember(format, &path);
            let conflicts = schedule_service::find_conflicts(&app.store).len();
            let s = &app.store;
            let (d, te, c, co, sc) = (
                s.departments().len(),
                s.teachers().len(),
                s.classrooms().len(),
                s.courses().len(),
                s.schedule().len(),
            );
            let mut text = pick(
                format!("Yüklendi: {d} bölüm, {te} öğretim elemanı, {c} derslik, {co} ders, {sc} program kaydı."),
                format!("Loaded: {d} departments, {te} teachers, {c} classrooms, {co} courses, {sc} lessons."),
            );
            if conflicts > 0 {
                text.push_str(&pick(
                    format!(" Dikkat: {conflicts} çakışma var."),
                    format!(" Note: {conflicts} conflict(s)."),
                ));
            }
            text.push_str(t(" Lütfen giriş yapın.", " Please log in."));
            // the users and passwords are the loaded ones now
            app.log_out();
            app.ok(text);
        }
        Err(problem) => app.error(pick(
            format!("{problem} Hiçbir şey değiştirilmedi."),
            format!("{problem} Nothing was changed."),
        )),
    }
}

/// Opens a file with its default program (the browser for .html)
fn open_in_browser(path: &Path) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}
