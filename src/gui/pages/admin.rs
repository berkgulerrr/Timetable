// Approvals, the change history and the users

use eframe::egui::{self, Color32, RichText, Ui};

use crate::gui::app::{App, translate_password_error};
use crate::gui::i18n::{pick, t};
use crate::gui::widgets::{self, Tr};
use crate::model::{Permission, Role, User, format_utc};
use crate::service::{auth, workflow};

pub struct State {
    username: String,
    role: Role,
    password: String,
    repeat: String,
    /// The user whose password the admin is resetting, and the new one twice
    reset: Option<(String, String, String)>,
}

impl Default for State {
    fn default() -> State {
        State {
            username: String::new(),
            role: Role::Editor,
            password: String::new(),
            repeat: String::new(),
            reset: None,
        }
    }
}

pub fn approvals(app: &mut App, ui: &mut Ui) {
    widgets::heading(ui, t("Onay bekleyen değişiklikler", "Changes waiting for approval"));
    if app.store.pending().is_empty() {
        ui.weak(t("Onay bekleyen değişiklik yok.", "Nothing is waiting for approval."));
        return;
    }
    let can_approve = app.can(Permission::ApproveChanges);
    if !can_approve {
        ui.weak(t(
            "Değişiklikleri yalnızca bir yönetici onaylayabilir.",
            "Only an administrator can approve changes.",
        ));
    }

    enum Action {
        Approve(u32),
        Reject(u32),
    }
    let mut action = None;
    egui::Grid::new("pending").striped(true).spacing([24.0, 8.0]).show(ui, |ui| {
        for title in ["#", t("İsteyen", "Requested by"), t("Değişiklik", "Change"), ""] {
            ui.label(RichText::new(title).strong());
        }
        ui.end_row();
        for p in app.store.pending() {
            ui.label(p.id().to_string());
            ui.label(p.requested_by());
            ui.label(p.request().to_string());
            ui.horizontal(|ui| {
                if can_approve {
                    if ui.button(t("✔ Onayla", "✔ Approve")).clicked() {
                        action = Some(Action::Approve(p.id()));
                    }
                    if ui.button(t("✖ Reddet", "✖ Reject")).clicked() {
                        action = Some(Action::Reject(p.id()));
                    }
                }
            });
            ui.end_row();
        }
    });

    let user = app.user().clone();
    match action {
        Some(Action::Approve(id)) => {
            let result = workflow::approve(&mut app.store, &user, id);
            app.report(result, t("Onaylandı ve uygulandı.", "Approved and applied."));
        }
        Some(Action::Reject(id)) => {
            let result = workflow::reject(&mut app.store, &user, id);
            app.report(result, t("Reddedildi.", "Rejected."));
        }
        None => {}
    }
}

pub fn history(app: &mut App, ui: &mut Ui) {
    widgets::heading(ui, t("Değişiklik geçmişi", "Change history"));
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        egui::Grid::new("history").striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
            for title in ["#", t("Zaman", "Time"), t("Kullanıcı", "User"), t("İşlem", "Action")] {
                ui.label(RichText::new(title).strong());
            }
            ui.end_row();
            // newest first
            for record in app.store.history().iter().rev() {
                ui.label(record.seq().to_string());
                ui.label(format_utc(record.timestamp()));
                ui.label(record.username());
                ui.label(record.action());
                ui.end_row();
            }
        });
    });
}

pub fn users(app: &mut App, ui: &mut Ui) {
    widgets::heading(ui, t("Kullanıcılar", "Users"));
    let editable = app.can(Permission::ManageUsers);

    if editable {
        add_user_form(app, ui);
        ui.separator();
    } else {
        ui.weak(t(
            "Kullanıcıları yalnızca bir yönetici yönetebilir.",
            "Only an administrator can manage users.",
        ));
    }

    let me = app.user().username().to_string();
    let mut remove = None;
    let mut start_reset = None;
    egui::Grid::new("users").striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
        for title in [t("Kullanıcı", "User"), t("Rol", "Role"), t("Şifre", "Password"), "", ""] {
            ui.label(RichText::new(title).strong());
        }
        ui.end_row();
        for u in app.store.users() {
            ui.label(u.username());
            ui.label(u.role().tr());
            if u.has_password() {
                ui.label(t("var", "set"));
            } else {
                ui.colored_label(
                    Color32::from_rgb(214, 140, 40),
                    t("yok: ilk girişte belirlenecek", "none: chosen at the first login"),
                );
            }
            if editable && ui.small_button(t("Şifre sıfırla", "Reset password")).clicked() {
                start_reset = Some(u.username().to_string());
            }
            if editable && u.username() != me && ui.small_button(t("Sil", "Delete")).clicked() {
                remove = Some(u.username().to_string());
            }
            ui.end_row();
        }
    });
    if let Some(name) = start_reset {
        app.admin.reset = Some((name, String::new(), String::new()));
    }
    if let Some(name) = remove {
        let result = app.store.remove_user(&name);
        app.report_logged(result, t("Kullanıcı silindi.", "User deleted."), &format!("removed user {name}"));
    }
    reset_window(app, ui);
}

fn add_user_form(app: &mut App, ui: &mut Ui) {
    let mut add = false;
    egui::CollapsingHeader::new(RichText::new(t("➕ Kullanıcı ekle", "➕ Add user")).strong())
        .default_open(true)
        .show(ui, |ui| {
            let f = &mut app.admin;
            ui.horizontal_wrapped(|ui| {
                widgets::labeled_text(ui, t("Kullanıcı adı", "Username"), &mut f.username, 140.0);
                for role in Role::ALL {
                    ui.selectable_value(&mut f.role, role, role.tr());
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(t("Şifre", "Password"));
                widgets::password_field(ui, &mut f.password, 150.0);
                ui.label(t("Tekrar", "Repeat"));
                widgets::password_field(ui, &mut f.repeat, 150.0);
                add = ui.button(t("Ekle", "Add")).clicked();
            });
        });
    if !add {
        return;
    }
    let f = &app.admin;
    if f.password != f.repeat {
        return app.error(t("İki şifre aynı değil.", "The two passwords are different."));
    }
    let (name, role) = (f.username.clone(), f.role);
    let result = User::with_password(&name, role, &f.password)
        .and_then(|u| app.store.add_user(u))
        .map_err(translate_password_error);
    if result.is_ok() {
        app.admin.username.clear();
        app.admin.password.clear();
        app.admin.repeat.clear();
    }
    app.report_logged(
        result,
        t("Kullanıcı eklendi.", "User added."),
        &format!("added user {name} as {}", role.label()),
    );
}

/// The admin types a new password for someone who forgot theirs
fn reset_window(app: &mut App, ui: &mut Ui) {
    let Some((name, new, repeat)) = &mut app.admin.reset else {
        return;
    };
    let mut save = false;
    let mut close = false;
    egui::Window::new(t("Şifre sıfırla", "Reset password"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ui.ctx(), |ui| {
            ui.label(pick(
                format!("{name} için yeni bir şifre girin."),
                format!("Enter a new password for {name}."),
            ));
            egui::Grid::new("reset_password").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label(t("Yeni şifre", "New password"));
                widgets::password_field(ui, new, 200.0);
                ui.end_row();
                ui.label(t("Tekrar", "Repeat"));
                widgets::password_field(ui, repeat, 200.0);
                ui.end_row();
            });
            ui.horizontal(|ui| {
                save = ui.button(t("Kaydet", "Save")).clicked();
                close = ui.button(t("Vazgeç", "Cancel")).clicked();
            });
        });
    if close {
        app.admin.reset = None;
        return;
    }
    if !save {
        return;
    }
    if new != repeat {
        return app.error(t("İki şifre aynı değil.", "The two passwords are different."));
    }
    let (name, new) = (name.clone(), new.clone());
    let admin = app.user().clone();
    match auth::reset_password(&mut app.store, &admin, &name, &new) {
        Ok(()) => {
            app.admin.reset = None;
            app.ok(pick(
                format!("{name} kullanıcısının şifresi değiştirildi. Kalıcı olması için verileri kaydedin."),
                format!("The password of {name} was changed. Save the data to keep it."),
            ));
        }
        Err(problem) => app.error(translate_password_error(problem)),
    }
}
