// Saving, loading and exporting, with the native Windows file dialogs (rfd).
//
// The window always works on a data file: the one saved or loaded last, or
// at the very first start a new one in %APPDATA%\timetable with the sample
// data. Every change (a lesson, a record, a password...) is saved to it at
// once, and it is opened again at the next start, so nothing is lost when
// the window is closed and the passwords asked at login are the saved ones.

use std::path::{Path, PathBuf};
#[cfg(feature = "sqlite")]
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText, Ui};

use crate::app::sample_data;
use crate::export;
use crate::import::{self, Kind, Mode};
use crate::gui::app::{App, Status};
use crate::gui::i18n::{lang, pick, t};
use crate::gui::{settings, widgets};
use crate::model::Permission;
use crate::repository::DataStore;
use crate::service::schedule_service;
use crate::storage;
#[cfg(feature = "sqlite")]
use crate::storage::sqlite::shared::{Saved, Session};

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
    /// Where every change is saved; None when the data file could not be
    /// opened at start (then nothing is overwritten until the user chooses)
    current: Option<(Format, String)>,
    /// How long the change history was at the last save: every change adds a
    /// line to it, so a longer history means something is not saved yet
    saved_len: usize,
    pub import: ImportState,
    /// For a SQLite file: the link that saves only the changed rows and
    /// notices other windows' saves (storage/sqlite/shared.rs)
    #[cfg(feature = "sqlite")]
    session: Option<Session>,
    /// When the file was last checked for other people's saves
    #[cfg(feature = "sqlite")]
    last_check: Option<Instant>,
}

impl Default for State {
    fn default() -> State {
        State {
            csv_dir: "data".to_string(),
            #[cfg(feature = "sqlite")]
            db_path: "ders_programi.db".to_string(),
            confirm_load: None,
            last_html: None,
            current: None,
            saved_len: 0,
            import: ImportState::default(),
            #[cfg(feature = "sqlite")]
            session: None,
            #[cfg(feature = "sqlite")]
            last_check: None,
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
        match open(&mut state, format, &path) {
            Ok(store) => {
                state.current = Some((format, path.clone()));
                state.saved_len = store.history().len();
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
                // `current` stays None: the file that failed is not overwritten
                return (store, state, status);
            }
        }
    }

    // The very first start: the sample data, kept in a new file from now on
    let mut store = DataStore::new();
    sample_data::load(&mut store);
    let mut status = Status {
        ok: true,
        text: t("Örnek veriler yüklendi.", "Sample data loaded.").to_string(),
    };
    if let Some((format, path)) = default_location() {
        state.set_path(format, &path);
        match write_all(&mut state, &store, format, &path) {
            Ok(()) => {
                remember(format, &path);
                state.current = Some((format, path.clone()));
                state.saved_len = store.history().len();
                status.text.push_str(&pick(
                    format!(" Değişiklikler otomatik olarak {path} dosyasına kaydedilir."),
                    format!(" Changes are saved automatically to {path}."),
                ));
            }
            Err(problem) => {
                status.ok = false;
                status.text.push_str(&format!(" {problem}"));
            }
        }
    }
    (store, state, status)
}

/// Where the data goes when no place was chosen
fn default_location() -> Option<(Format, String)> {
    let dir = settings::dir()?;
    std::fs::create_dir_all(&dir).ok()?;
    #[cfg(feature = "sqlite")]
    let found = (Format::Sqlite, dir.join("timetable.db"));
    #[cfg(not(feature = "sqlite"))]
    let found = (Format::CsvFolder, dir.join("data"));
    Some((found.0, found.1.display().to_string()))
}

/// Called after every frame: saves to the current data file when something
/// changed since the last save. A failure is shown once, not every frame.
pub fn autosave(app: &mut App) {
    let Some((format, path)) = app.files.current.clone() else {
        return;
    };
    let len = app.store.history().len();
    if len == app.files.saved_len {
        return;
    }
    app.files.saved_len = len;
    let result = match format {
        Format::CsvFolder => storage::save(&app.store, Path::new(&path)),
        #[cfg(feature = "sqlite")]
        Format::Sqlite => match app.files.session.as_mut() {
            Some(session) => match session.save(&app.store) {
                Ok(Saved::Merged { store, notes }) => {
                    take_new_data(app, *store);
                    if notes.is_empty() {
                        app.ok(t(
                            "Başka bir kullanıcının aynı anda kaydettiği değişiklikler sizinkilerle birleştirildi.",
                            "Changes another user saved at the same time were combined with yours.",
                        ));
                    } else {
                        app.error(pick(
                            format!("Başka bir kullanıcı aynı anda kaydetti. {}", notes.join(" ")),
                            format!("Another user saved at the same time. {}", notes.join(" ")),
                        ));
                    }
                    Ok(())
                }
                Ok(_) => Ok(()),
                Err(problem) => Err(problem),
            },
            None => storage::sqlite::save(&app.store, Path::new(&path)),
        },
    };
    if let Err(problem) = result {
        app.error(pick(
            format!("Otomatik kayıt başarısız: {problem}"),
            format!("Automatic save failed: {problem}"),
        ));
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| page(app, ui));
}

fn page(app: &mut App, ui: &mut Ui) {
    widgets::heading(ui, t("Kaydet / Yükle / Dışa aktar", "Save / Load / Export"));
    let can_save = app.can(Permission::SaveData);
    let can_load = app.can(Permission::LoadData);
    match &app.files.current {
        Some((_, path)) => ui.label(pick(
            format!("✔ Her değişiklik otomatik olarak kaydedilir: {path}"),
            format!("✔ Every change is saved automatically to: {path}"),
        )),
        None => ui.colored_label(
            egui::Color32::from_rgb(214, 140, 40),
            t(
                "Otomatik kayıt kapalı: veri dosyası açılamadı. Aşağıdan kaydedin veya yükleyin.",
                "Automatic saving is off: the data file could not be opened. Save or load below.",
            ),
        ),
    };
    ui.weak(t(
        "Başka bir dosyaya kaydettiğinizde veya yüklediğinizde, otomatik kayıt o dosyaya devam eder.",
        "After you save to or load another file, automatic saving continues in that file.",
    ));
    ui.add_space(8.0);

    #[cfg(feature = "sqlite")]
    {
        section(
            ui,
            t("SQLite veritabanı", "SQLite database"),
            t(
                "Tüm veriler tek bir .db dosyasında. Birden fazla kişi aynı dosyayı (ör. paylaşılan bir ağ klasöründe) açabilir: yalnızca değişen kayıtlar yazılır, diğer pencereler birkaç saniye içinde güncellenir ve aynı anda yapılan değişiklikler birleştirilir.",
                "All the data in one .db file. Several people can open the same file (for example in a shared network folder): only the changed records are written, other windows update within a few seconds, and changes made at the same time are combined.",
            ),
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

    import_section(app, ui);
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
    let result = write_all(&mut app.files, &app.store, format, &path);
    if result.is_ok() {
        remember(format, &path);
        app.files.current = Some((format, path.clone()));
        app.files.saved_len = app.store.history().len();
    }
    app.report(result, &pick(format!("Kaydedildi: {path}"), format!("Saved: {path}")));
}

#[cfg_attr(not(feature = "sqlite"), allow(unused_variables))]
/// Writes all the data to a (new) place. A SQLite file then gets a session,
/// so later changes are saved row by row; a CSV folder is rewritten each time.
fn write_all(state: &mut State, store: &DataStore, format: Format, path: &str) -> Result<(), String> {
    match format {
        Format::CsvFolder => {
            storage::save(store, Path::new(path))?;
            #[cfg(feature = "sqlite")]
            {
                state.session = None;
            }
        }
        #[cfg(feature = "sqlite")]
        Format::Sqlite => state.session = Some(Session::create(Path::new(path), store)?),
    }
    Ok(())
}

/// Reads the data from a place; a SQLite file gets a session as above
#[cfg_attr(not(feature = "sqlite"), allow(unused_variables))]
fn open(state: &mut State, format: Format, path: &str) -> Result<DataStore, String> {
    match format {
        Format::CsvFolder => {
            let store = storage::load(Path::new(path))?;
            #[cfg(feature = "sqlite")]
            {
                state.session = None;
            }
            Ok(store)
        }
        #[cfg(feature = "sqlite")]
        Format::Sqlite => {
            let (session, store) = Session::open(Path::new(path))?;
            state.session = Some(session);
            Ok(store)
        }
    }
}

#[cfg(feature = "sqlite")]
/// The data changed under the window (someone else saved): show the new
/// data, keeping the user logged in if they still exist
fn take_new_data(app: &mut App, store: DataStore) {
    app.store = store;
    app.files.saved_len = app.store.history().len();
    let Some(name) = app.user.as_ref().map(|u| u.username().to_string()) else {
        return;
    };
    match app.store.find_user(&name) {
        Some(user) => app.user = Some(user.clone()),
        None => {
            app.log_out();
            app.error(pick(
                format!("{name} kullanıcısı başka bir kullanıcı tarafından silindi."),
                format!("The user {name} was removed by another user."),
            ));
        }
    }
}

/// Called before every frame: with a SQLite file, looks every few seconds
/// whether someone else saved it, and if so shows their data. When this
/// window has a change not saved yet, the save merges instead (autosave).
#[cfg(feature = "sqlite")]
pub fn sync(app: &mut App, ctx: &egui::Context) {
    const EVERY: Duration = Duration::from_secs(3);
    let Some(session) = &app.files.session else {
        return;
    };
    // wake up even when nobody moves the mouse
    ctx.request_repaint_after(EVERY);
    if app.files.last_check.is_some_and(|at| at.elapsed() < EVERY)
        || app.store.history().len() != app.files.saved_len
    {
        return;
    }
    app.files.last_check = Some(Instant::now());
    // a file that can't be reached now (a network folder) is tried again
    // at the next check; saving reports real problems
    if !session.remote_changed().unwrap_or(false) {
        return;
    }
    let reloaded = app.files.session.as_mut().map(Session::reload);
    match reloaded {
        Some(Ok(store)) => {
            take_new_data(app, store);
            if app.user.is_some() {
                app.ok(t(
                    "Başka bir kullanıcı verileri değiştirdi; ekran güncellendi.",
                    "Another user changed the data; the window was updated.",
                ));
            }
        }
        Some(Err(problem)) => app.error(problem),
        None => {}
    }
}

/// Without SQLite there is no shared file to watch
#[cfg(not(feature = "sqlite"))]
pub fn sync(_app: &mut App, _ctx: &egui::Context) {}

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

    match open(&mut app.files, format, &path) {
        Ok(mut loaded) => {
            let name = app.user().username().to_string();
            loaded.log(&name, &format!("loaded the data from {path}"));
            app.store = loaded;
            remember(format, &path);
            app.files.current = Some((format, path.clone()));
            // the "loaded" line is new, so the next autosave writes it down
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

/// What the import section remembers between frames
pub struct ImportState {
    kind: Kind,
    path: String,
    /// Take the right rows even when others have problems
    skip_bad_rows: bool,
    /// The last check or import, shown under the buttons
    report: Option<import::Report>,
}

impl Default for ImportState {
    fn default() -> ImportState {
        ImportState {
            kind: Kind::Teachers,
            path: String::new(),
            skip_bad_rows: false,
            report: None,
        }
    }
}

/// Bulk import from CSV: choose the kind and the file, check it, add it
fn import_section(app: &mut App, ui: &mut Ui) {
    section(
        ui,
        t("Toplu içe aktar (CSV)", "Bulk import (CSV)"),
        t(
            "Excel'de \"CSV\" olarak kaydedilmiş bir dosyadan çok sayıda kayıt ekler. Sütunlar herhangi bir sırada olabilir; bölüm, fakülte ve program kodlarıyla belirtilir. Önce şablonu kaydedip doldurun.",
            "Adds many records from a file saved as \"CSV\" in Excel. The columns may come in any order; departments, faculties and programs are named by their codes. Save the template first and fill it in.",
        ),
    );
    let can = app.can(Permission::ManageRecords);
    let state = &mut app.files.import;
    let mut action = None;
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("import_kind")
            .selected_text(state.kind.label(lang()))
            .show_ui(ui, |ui| {
                for kind in Kind::ALL {
                    if ui.selectable_value(&mut state.kind, kind, kind.label(lang())).changed() {
                        state.report = None;
                    }
                }
            });
        if ui.button(t("📄 Şablonu kaydet…", "📄 Save template…")).clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("CSV", &["csv"])
                .set_file_name(format!("{}.csv", state.kind.name()))
                .save_file()
        {
            action = Some(ImportAction::Template(path));
        }
    });
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut state.path).desired_width(420.0));
        if ui.button(t("Dosya seç…", "Choose file…")).clicked()
            && let Some(path) = rfd::FileDialog::new().add_filter("CSV", &["csv", "txt"]).pick_file()
        {
            state.path = path.display().to_string();
            state.report = None;
        }
    });
    ui.checkbox(
        &mut state.skip_bad_rows,
        t(
            "Hatalı satırları atla, doğru olanları ekle",
            "Skip the rows with problems and add the others",
        ),
    );
    ui.horizontal(|ui| {
        let has_file = !state.path.trim().is_empty();
        if ui.add_enabled(has_file, egui::Button::new(t("🔍 Kontrol et", "🔍 Check"))).clicked() {
            action = Some(ImportAction::Run(Mode::CheckOnly));
        }
        let mode = if state.skip_bad_rows { Mode::SkipBadRows } else { Mode::AllOrNothing };
        if ui
            .add_enabled(can && has_file, egui::Button::new(t("📥 İçe aktar", "📥 Import")))
            .clicked()
        {
            action = Some(ImportAction::Run(mode));
        }
    });
    if !can {
        ui.weak(t(
            "İçe aktarma kayıt yönetme yetkisi gerektirir.",
            "Importing needs the right to manage records.",
        ));
    }

    match action {
        Some(ImportAction::Template(path)) => {
            let kind = app.files.import.kind;
            let result = export::write_file(&path, &import::template(kind));
            app.report(
                result,
                &pick(format!("Şablon yazıldı: {}", path.display()), format!("Template written: {}", path.display())),
            );
        }
        Some(ImportAction::Run(mode)) => run_import(app, mode),
        None => {}
    }

    if let Some(report) = &app.files.import.report {
        let color = if report.problems.is_empty() {
            egui::Color32::from_rgb(46, 150, 92)
        } else {
            egui::Color32::from_rgb(214, 140, 40)
        };
        ui.colored_label(color, report.summary(lang()));
        if !report.problems.is_empty() {
            egui::ScrollArea::vertical()
                .id_salt("import_problems")
                .max_height(150.0)
                .show(ui, |ui| {
                    for problem in &report.problems {
                        ui.label(pick(
                            format!("Satır {}: {}", problem.line, problem.message),
                            format!("Line {}: {}", problem.line, problem.message),
                        ));
                    }
                });
        }
    }
}

enum ImportAction {
    Template(PathBuf),
    Run(Mode),
}

fn run_import(app: &mut App, mode: Mode) {
    let (kind, path) = (app.files.import.kind, app.files.import.path.trim().to_string());
    let result = import::read_file(Path::new(&path))
        .and_then(|text| import::import(&mut app.store, kind, &text, mode));
    match result {
        Ok(report) => {
            if report.applied {
                let name = app.user().username().to_string();
                app.store
                    .log(&name, &format!("imported {} {} from {path}", report.added, kind.name()));
            }
            if report.problems.is_empty() {
                app.ok(report.summary(lang()));
            } else {
                app.error(report.summary(lang()));
            }
            app.files.import.report = Some(report);
        }
        Err(problem) => {
            app.files.import.report = None;
            app.error(problem);
        }
    }
}
