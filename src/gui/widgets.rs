// Small building blocks the pages share: drop-down lists, time fields, colours.

use eframe::egui::{self, Color32, ComboBox, TextEdit, Ui};

use crate::gui::i18n::{lang, pick, t};
use crate::model::{AvailabilityKind, Equipment, Role, RoomType, Time, Weekday};
use crate::repository::DataStore;

/// Names in the window's language. The model's `label()`s are plain ASCII
/// Turkish for the console; the window shows "Yönetici" or "Administrator".
pub trait Tr: Copy {
    fn tr(self) -> &'static str;
}

impl Tr for Role {
    fn tr(self) -> &'static str {
        match self {
            Role::Admin => t("Yönetici", "Administrator"),
            Role::Editor => t("Düzenleyici", "Editor"),
            Role::Viewer => t("Görüntüleyici", "Viewer"),
        }
    }
}

impl Tr for AvailabilityKind {
    fn tr(self) -> &'static str {
        match self {
            AvailabilityKind::Unavailable => t("Uygun değil", "Unavailable"),
            AvailabilityKind::Preferred => t("Tercih edilen", "Preferred"),
        }
    }
}

impl Tr for Equipment {
    fn tr(self) -> &'static str {
        match self {
            Equipment::Smartboard => t("Akıllı tahta", "Smartboard"),
            Equipment::SoundSystem => t("Ses sistemi", "Sound system"),
            Equipment::VideoConference => t("Video konferans", "Video conference"),
            Equipment::WheelchairAccess => t("Engelli erişimi", "Wheelchair access"),
        }
    }
}

impl Tr for RoomType {
    fn tr(self) -> &'static str {
        match self {
            RoomType::Classroom => t("Derslik", "Classroom"),
            RoomType::Laboratory => t("Laboratuvar", "Laboratory"),
            RoomType::ComputerLab => t("Bilgisayar laboratuvarı", "Computer lab"),
        }
    }
}

impl Tr for Weekday {
    fn tr(self) -> &'static str {
        lang().day(self)
    }
}

/// "Akıllı tahta, Ses sistemi", or "-" for none
pub fn equipment_text(list: &[Equipment]) -> String {
    if list.is_empty() {
        return "-".to_string();
    }
    list.iter().map(|e| e.tr()).collect::<Vec<_>>().join(", ")
}

/// "3s 20dk" / "3h 20m"
pub fn hours_text(minutes: u32) -> String {
    pick(
        format!("{}s {}dk", minutes / 60, minutes % 60),
        format!("{}h {}m", minutes / 60, minutes % 60),
    )
}

/// (id, text) pairs for a drop-down list
pub type Items = Vec<(u32, String)>;

pub fn faculties(store: &DataStore) -> Items {
    store
        .faculties()
        .iter()
        .map(|f| (f.id(), format!("{} - {}", f.code(), f.name())))
        .collect()
}

pub fn departments(store: &DataStore) -> Items {
    store
        .departments()
        .iter()
        .map(|d| (d.id(), format!("{} - {}", d.code(), d.name())))
        .collect()
}

/// The programs of one department
pub fn programs_of(store: &DataStore, department_id: u32) -> Items {
    store
        .programs_of(department_id)
        .into_iter()
        .map(|p| (p.id(), format!("{} - {}", p.code(), p.name())))
        .collect()
}

/// The code of a faculty, "-" for none
pub fn faculty_code(store: &DataStore, faculty_id: Option<u32>) -> String {
    faculty_id
        .and_then(|id| store.find_faculty(id))
        .map_or_else(|| "-".to_string(), |f| f.code().to_string())
}

/// Each teacher with their home department, since any teacher can be given
/// a course of any department: "Selin Arslan (MAT)"
pub fn teachers(store: &DataStore) -> Items {
    store
        .teachers()
        .iter()
        .map(|t| {
            let home = store.find_department(t.department_id()).map_or("?", |d| d.code());
            (t.id(), format!("{} ({home})", t.full_name()))
        })
        .collect()
}

pub fn courses(store: &DataStore) -> Items {
    store
        .courses()
        .iter()
        .map(|c| (c.id(), format!("{} - {}", c.code(), c.name())))
        .collect()
}

pub fn classrooms(store: &DataStore) -> Items {
    store
        .classrooms()
        .iter()
        .map(|c| {
            let seats = pick(format!("{} kişi", c.capacity()), format!("{} seats", c.capacity()));
            (c.id(), format!("{} ({}, {seats})", c.code(), c.room_type().tr()))
        })
        .collect()
}

/// "Tümü" / "All", for filters
pub fn all() -> &'static str {
    t("Tümü", "All")
}

/// A drop-down list of records. With `none_label` the list also offers
/// "nothing chosen" (for filters: "Tümü").
pub fn id_combo(ui: &mut Ui, salt: &str, value: &mut Option<u32>, items: &Items, none_label: Option<&str>) {
    let selected = value
        .and_then(|v| items.iter().find(|(id, _)| *id == v))
        .map_or_else(|| none_label.unwrap_or(t("Seçiniz…", "Choose…")).to_string(), |(_, text)| text.clone());
    ComboBox::from_id_salt(salt)
        .width(230.0)
        .selected_text(selected)
        .show_ui(ui, |ui| {
            if let Some(label) = none_label {
                ui.selectable_value(value, None, label);
            }
            for (id, text) in items {
                ui.selectable_value(value, Some(*id), text);
            }
        });
}

pub fn day_combo(ui: &mut Ui, salt: &str, value: &mut Weekday) {
    ComboBox::from_id_salt(salt)
        .width(110.0)
        .selected_text(value.tr())
        .show_ui(ui, |ui| {
            for day in Weekday::ALL {
                ui.selectable_value(value, day, day.tr());
            }
        });
}

pub fn optional_day_combo(ui: &mut Ui, salt: &str, value: &mut Option<Weekday>) {
    ComboBox::from_id_salt(salt)
        .width(110.0)
        .selected_text(value.map_or(all(), Weekday::tr))
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, all());
            for day in Weekday::ALL {
                ui.selectable_value(value, Some(day), day.tr());
            }
        });
}

pub fn room_type_combo(ui: &mut Ui, salt: &str, value: &mut RoomType) {
    ComboBox::from_id_salt(salt)
        .width(190.0)
        .selected_text(value.tr())
        .show_ui(ui, |ui| {
            for room_type in RoomType::ALL {
                ui.selectable_value(value, room_type, room_type.tr());
            }
        });
}

/// One tick box per kind of equipment
pub fn equipment_boxes(ui: &mut Ui, chosen: &mut Vec<Equipment>) {
    ui.horizontal_wrapped(|ui| {
        for item in Equipment::ALL {
            let mut on = chosen.contains(&item);
            if ui.checkbox(&mut on, item.tr()).changed() {
                if on {
                    chosen.push(item);
                } else {
                    chosen.retain(|e| *e != item);
                }
            }
        }
    });
}

/// A short text field for "10:00"
pub fn time_field(ui: &mut Ui, text: &mut String) {
    ui.add(TextEdit::singleline(text).desired_width(48.0).hint_text(t("SS:DD", "HH:MM")));
}

pub fn parse_time(text: &str, what: &str) -> Result<Time, String> {
    Time::parse(text).ok_or_else(|| {
        pick(
            format!("{what} [{text}] 10:00 gibi bir saat değil."),
            format!("{what} [{text}] is not a time like 10:00."),
        )
    })
}

/// Text field followed by a label, on one line
pub fn labeled_text(ui: &mut Ui, label: &str, text: &mut String, width: f32) {
    ui.label(label);
    ui.add(TextEdit::singleline(text).desired_width(width));
}

/// A password field: the text shows as dots
pub fn password_field(ui: &mut Ui, text: &mut String, width: f32) -> egui::Response {
    ui.add(TextEdit::singleline(text).password(true).desired_width(width))
}

/// A colour per course, so the same course is easy to spot in the week grid
pub fn color_for(id: u32) -> Color32 {
    const PALETTE: [Color32; 8] = [
        Color32::from_rgb(52, 120, 198),
        Color32::from_rgb(214, 104, 52),
        Color32::from_rgb(46, 150, 92),
        Color32::from_rgb(160, 82, 190),
        Color32::from_rgb(196, 64, 92),
        Color32::from_rgb(30, 150, 160),
        Color32::from_rgb(176, 140, 30),
        Color32::from_rgb(110, 110, 200),
    ];
    PALETTE[id as usize % PALETTE.len()]
}

/// A section title
pub fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(text).size(18.0).strong());
    ui.add_space(4.0);
}
