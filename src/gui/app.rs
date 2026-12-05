// The window's state and its frame: login screen, side menu, status bar.
// Each page lives in pages/ and gets `&mut App` to read and change.

use eframe::egui::{self, Color32, RichText, Ui};

use super::i18n::{self, Lang, pick, t};
use super::pages;
use super::widgets::{self, Tr};
use crate::model::{Permission, User, password};
use crate::repository::DataStore;
use crate::service::auth::{self, Login};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Timetable,
    Dashboard,
    Records,
    Availability,
    AutoSchedule,
    Approvals,
    History,
    Users,
    Files,
}

impl Page {
    const ALL: [Page; 9] = [
        Page::Timetable,
        Page::Dashboard,
        Page::Records,
        Page::Availability,
        Page::AutoSchedule,
        Page::Approvals,
        Page::History,
        Page::Users,
        Page::Files,
    ];

    fn label(self) -> &'static str {
        match self {
            Page::Timetable => t("📅  Ders programı", "📅  Timetable"),
            Page::Dashboard => t("📊  Pano", "📊  Dashboard"),
            Page::Records => t("📋  Kayıtlar", "📋  Records"),
            Page::Availability => t("🕘  Uygunluk saatleri", "🕘  Availability"),
            Page::AutoSchedule => t("⚙  Otomatik program", "⚙  Automatic timetable"),
            Page::Approvals => t("✔  Onay bekleyenler", "✔  Pending approvals"),
            Page::History => t("📜  Değişiklik geçmişi", "📜  Change history"),
            Page::Users => t("👤  Kullanıcılar", "👤  Users"),
            Page::Files => t("💾  Kaydet / Yükle / Dışa aktar", "💾  Save / Load / Export"),
        }
    }
}

/// The window's title in the current language
pub fn window_title() -> &'static str {
    t("Ders Programı", "Timetable")
}

/// The line at the bottom of the window: what the last action did
pub struct Status {
    pub ok: bool,
    pub text: String,
}

/// The login screen's fields
#[derive(Default)]
struct LoginForm {
    username: String,
    password: String,
    /// Set when the user has no password yet and must choose one
    first_login: Option<String>,
    new_password: String,
    repeat: String,
    error: Option<String>,
}

/// The "change my password" window's fields
#[derive(Default)]
struct PasswordDialog {
    current: String,
    new_password: String,
    repeat: String,
    error: Option<String>,
}

pub struct App {
    pub store: DataStore,
    pub user: Option<User>,
    pub page: Page,
    pub status: Option<Status>,
    pub timetable: pages::timetable::State,
    pub records: pages::records::State,
    pub dashboard: pages::dashboard::State,
    pub planning: pages::planning::State,
    pub admin: pages::admin::State,
    pub files: pages::files::State,
    login: LoginForm,
    password_dialog: Option<PasswordDialog>,
}

impl App {
    /// Opens the data saved or loaded last time; the sample data when there is none
    pub fn new() -> App {
        let (store, files, status) = pages::files::open_at_start();
        App {
            store,
            user: None,
            page: Page::Timetable,
            status: Some(status),
            timetable: Default::default(),
            records: Default::default(),
            dashboard: Default::default(),
            planning: Default::default(),
            admin: Default::default(),
            files,
            login: LoginForm::default(),
            password_dialog: None,
        }
    }

    /// The logged-in user. Pages are only shown after login, so this is set.
    pub fn user(&self) -> &User {
        self.user.as_ref().expect("pages are shown only after login")
    }

    pub fn can(&self, permission: Permission) -> bool {
        self.user.as_ref().is_some_and(|u| u.can(permission))
    }

    pub fn ok(&mut self, text: impl Into<String>) {
        self.status = Some(Status {
            ok: true,
            text: text.into(),
        });
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.status = Some(Status {
            ok: false,
            text: text.into(),
        });
    }

    /// Shows the result of an action in the status bar
    pub fn report(&mut self, result: Result<(), String>, success: &str) {
        match result {
            Ok(()) => self.ok(success),
            Err(problem) => self.error(problem),
        }
    }

    /// Like `report`, and on success also writes `action` to the change history
    pub fn report_logged(&mut self, result: Result<(), String>, success: &str, action: &str) {
        if result.is_ok() {
            let name = self.user().username().to_string();
            self.store.log(&name, action);
        }
        self.report(result, success);
    }

    /// Back to the login screen (also after loading other data)
    pub fn log_out(&mut self) {
        self.user = None;
        self.password_dialog = None;
        self.login = LoginForm::default();
    }

    fn welcome(&mut self, user: User) {
        self.ok(pick(
            format!("Hoş geldiniz, {}.", user.username()),
            format!("Welcome, {}.", user.username()),
        ));
        self.user = Some(user);
        self.page = Page::Timetable;
        self.login = LoginForm::default();
    }

    /// The Türkçe / English buttons. Messages already on screen were written
    /// in the old language, so they are cleared on a switch.
    fn language_switch(&mut self, ui: &mut Ui) {
        let current = i18n::lang();
        for lang in Lang::ALL {
            if ui.selectable_label(current == lang, lang.name()).clicked() && current != lang {
                i18n::set(lang);
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Title(window_title().to_string()));
                self.status = None;
                self.login.error = None;
            }
        }
    }

    fn login_screen(&mut self, ui: &mut Ui) {
        self.status_bar(ui);
        egui::CentralPanel::default_margins().show(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                ui.horizontal(|ui| self.language_switch(ui));
            });
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.15);
                ui.label(RichText::new(window_title()).size(30.0).strong());
                ui.add_space(18.0);
                if self.login.first_login.is_some() {
                    self.first_password_form(ui);
                } else {
                    self.login_form(ui);
                }
                if let Some(problem) = &self.login.error {
                    ui.add_space(8.0);
                    ui.colored_label(Color32::from_rgb(210, 60, 60), problem);
                }
            });
        });
    }

    /// Two labelled fields side by side, centred on the screen
    fn centered_grid(ui: &mut Ui, id: &str, add_rows: impl FnOnce(&mut Ui)) {
        let width = 360.0;
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - width).max(0.0) / 2.0);
            egui::Grid::new(id).num_columns(2).spacing([12.0, 10.0]).show(ui, add_rows);
        });
    }

    fn login_form(&mut self, ui: &mut Ui) {
        let form = &mut self.login;
        let mut submit = false;
        Self::centered_grid(ui, "login", |ui| {
            ui.label(t("Kullanıcı adı", "Username"));
            ui.add(egui::TextEdit::singleline(&mut form.username).desired_width(220.0));
            ui.end_row();
            ui.label(t("Şifre", "Password"));
            let pass = widgets::password_field(ui, &mut form.password, 220.0);
            submit |= pass.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.end_row();
        });
        ui.add_space(10.0);
        submit |= ui
            .add_sized([220.0, 34.0], egui::Button::new(RichText::new(t("Giriş yap", "Log in")).size(15.0)))
            .clicked();

        // A brand new installation: nobody has a password yet
        if !self.store.users().iter().any(User::has_password) {
            ui.add_space(14.0);
            ui.weak(t(
                "İlk çalıştırma: \"admin\" ile giriş yapın ve kendinize bir şifre belirleyin.",
                "First start: log in as \"admin\" and choose a password.",
            ));
        }

        if !submit {
            return;
        }
        let form = &mut self.login;
        match auth::login(&self.store, &form.username, &form.password) {
            Login::Success(user) => self.welcome(user),
            Login::FirstLogin(user) => {
                form.first_login = Some(user.username().to_string());
                form.password.clear();
                form.error = None;
            }
            Login::Failed => {
                form.password.clear();
                form.error = Some(t("Kullanıcı adı veya şifre yanlış.", auth::LOGIN_FAILED).to_string());
            }
        }
    }

    fn first_password_form(&mut self, ui: &mut Ui) {
        let form = &mut self.login;
        let name = form.first_login.clone().unwrap_or_default();
        ui.label(pick(
            format!("{name} için henüz bir şifre yok. Lütfen bir şifre belirleyin (en az {} karakter).", password::MIN_LENGTH),
            format!("{name} has no password yet. Please choose one (at least {} characters).", password::MIN_LENGTH),
        ));
        ui.add_space(10.0);
        let mut submit = false;
        Self::centered_grid(ui, "first_password", |ui| {
            ui.label(t("Yeni şifre", "New password"));
            widgets::password_field(ui, &mut form.new_password, 220.0);
            ui.end_row();
            ui.label(t("Tekrar", "Repeat"));
            let again = widgets::password_field(ui, &mut form.repeat, 220.0);
            submit |= again.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.end_row();
        });
        ui.add_space(10.0);
        submit |= ui
            .add_sized([220.0, 34.0], egui::Button::new(t("Şifreyi kaydet ve gir", "Save password and log in")))
            .clicked();
        if ui.button(t("Geri", "Back")).clicked() {
            self.login = LoginForm::default();
            return;
        }
        if !submit {
            return;
        }
        let form = &mut self.login;
        if form.new_password != form.repeat {
            form.error = Some(t("İki şifre aynı değil.", "The two passwords are different.").to_string());
            return;
        }
        match auth::first_password(&mut self.store, &name, &form.new_password) {
            Ok(user) => self.welcome(user),
            Err(problem) => {
                let form = &mut self.login;
                form.new_password.clear();
                form.repeat.clear();
                form.error = Some(translate_password_error(problem));
            }
        }
    }

    fn side_menu(&mut self, ui: &mut Ui) {
        egui::Panel::left("menu")
            .resizable(false)
            .exact_size(250.0)
            .show(ui, |ui| {
                ui.add_space(10.0);
                ui.label(RichText::new(window_title()).size(20.0).strong());
                ui.add_space(10.0);
                // full-width buttons with the text on the left
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                    for page in Page::ALL {
                        let mut text = page.label().to_string();
                        if page == Page::Approvals && !self.store.pending().is_empty() {
                            text.push_str(&format!("  ({})", self.store.pending().len()));
                        }
                        let selected = self.page == page;
                        let button = egui::Button::selectable(selected, RichText::new(text).size(14.5))
                            .min_size(egui::vec2(0.0, 30.0));
                        if ui.add(button).clicked() {
                            self.page = page;
                        }
                    }
                });
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| self.language_switch(ui));
                    ui.add_space(6.0);
                    let mut log_out = false;
                    ui.horizontal(|ui| {
                        log_out = ui.button(t("Çıkış yap", "Log out")).clicked();
                        if ui.button(t("🔑 Şifre değiştir", "🔑 Change password")).clicked() {
                            self.password_dialog = Some(PasswordDialog::default());
                        }
                    });
                    let user = self.user();
                    ui.label(RichText::new(format!("{} · {}", user.username(), user.role().tr())).strong());
                    if log_out {
                        self.log_out();
                    }
                });
            });
    }

    fn password_window(&mut self, ui: &mut Ui) {
        let Some(dialog) = &mut self.password_dialog else {
            return;
        };
        let mut save = false;
        let mut close = false;
        egui::Window::new(t("Şifre değiştir", "Change password"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ui.ctx(), |ui| {
                egui::Grid::new("change_password").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label(t("Şu anki şifre", "Current password"));
                    widgets::password_field(ui, &mut dialog.current, 200.0);
                    ui.end_row();
                    ui.label(t("Yeni şifre", "New password"));
                    widgets::password_field(ui, &mut dialog.new_password, 200.0);
                    ui.end_row();
                    ui.label(t("Tekrar", "Repeat"));
                    widgets::password_field(ui, &mut dialog.repeat, 200.0);
                    ui.end_row();
                });
                if let Some(problem) = &dialog.error {
                    ui.colored_label(Color32::from_rgb(210, 60, 60), problem);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    save = ui.button(t("Kaydet", "Save")).clicked();
                    close = ui.button(t("Vazgeç", "Cancel")).clicked();
                });
            });
        if close {
            self.password_dialog = None;
            return;
        }
        if !save {
            return;
        }
        if dialog.new_password != dialog.repeat {
            dialog.error = Some(t("İki yeni şifre aynı değil.", "The two new passwords are different.").to_string());
            return;
        }
        let (current, new) = (dialog.current.clone(), dialog.new_password.clone());
        let name = self.user().username().to_string();
        match auth::change_password(&mut self.store, &name, &current, &new) {
            Ok(()) => {
                self.password_dialog = None;
                self.ok(t(
                    "Şifre değiştirildi. Kalıcı olması için verileri kaydedin.",
                    "Password changed. Save the data to keep it.",
                ));
            }
            Err(problem) => {
                if let Some(dialog) = &mut self.password_dialog {
                    dialog.error = Some(translate_password_error(problem));
                }
            }
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                // the version goes in first from the right, so a long message
                // on the left can never push it out of sight
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak(concat!("v", env!("CARGO_PKG_VERSION")));
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if let Some(status) = &self.status {
                            let color = if status.ok {
                                Color32::from_rgb(46, 150, 92)
                            } else {
                                Color32::from_rgb(210, 60, 60)
                            };
                            ui.colored_label(color, if status.ok { "●" } else { "▲" });
                            ui.label(&status.text);
                        }
                    });
                });
            });
        });
    }
}

/// The password rules answer in English (they are shared with the console);
/// in Turkish mode the window shows them in Turkish.
pub fn translate_password_error(problem: String) -> String {
    if i18n::lang() == Lang::En {
        return problem;
    }
    if problem.starts_with("The password must be at least") {
        format!("Şifre en az {} karakter olmalı.", password::MIN_LENGTH)
    } else if problem.starts_with("The password cannot be only spaces") {
        "Şifre yalnızca boşluklardan oluşamaz.".to_string()
    } else if problem.starts_with("The current password is wrong") {
        "Şu anki şifre yanlış.".to_string()
    } else {
        problem
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        // other windows on the same database file
        pages::files::sync(self, ui.ctx());
        self.frame(ui);
        // whatever this frame changed (a password on the login screen too)
        pages::files::autosave(self);
    }
}

impl App {
    fn frame(&mut self, ui: &mut Ui) {
        if self.user.is_none() {
            self.login_screen(ui);
            return;
        }
        self.side_menu(ui);
        if self.user.is_none() {
            return; // "log out" was clicked
        }
        self.status_bar(ui);
        egui::CentralPanel::default_margins().show(ui, |ui| match self.page {
            Page::Timetable => pages::timetable::show(self, ui),
            Page::Dashboard => pages::dashboard::show(self, ui),
            Page::Records => pages::records::show(self, ui),
            Page::Availability => pages::planning::availability(self, ui),
            Page::AutoSchedule => pages::planning::auto_schedule(self, ui),
            Page::Approvals => pages::admin::approvals(self, ui),
            Page::History => pages::admin::history(self, ui),
            Page::Users => pages::admin::users(self, ui),
            Page::Files => pages::files::show(self, ui),
        });
        self.password_window(ui);
        pages::files::confirm_load_window(self, ui);
    }
}
