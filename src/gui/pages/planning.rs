// Teacher availability and the automatic timetable

use std::collections::BTreeMap;

use eframe::egui::{self, DragValue, RichText, Ui};

use crate::gui::i18n::{pick, t};
use crate::gui::app::{App, Page};
use crate::gui::widgets::{self, Tr};
use crate::model::{Availability, AvailabilityKind, Permission, Weekday};
use crate::service::auto_scheduler::{self, Options, Request};
use crate::service::hierarchy;

pub struct State {
    // availability form
    teacher: Option<u32>,
    kind: AvailabilityKind,
    day: Weekday,
    start: String,
    end: String,
    // automatic timetable
    /// course id -> chosen teacher
    assignments: BTreeMap<u32, Option<u32>>,
    days: [bool; 7],
    day_start: String,
    day_end: String,
    max_block_hours: u32,
}

impl Default for State {
    fn default() -> State {
        State {
            teacher: None,
            kind: AvailabilityKind::Unavailable,
            day: Weekday::Monday,
            start: "09:00".to_string(),
            end: "12:00".to_string(),
            assignments: BTreeMap::new(),
            days: [true, true, true, true, true, false, false],
            day_start: "09:00".to_string(),
            day_end: "17:00".to_string(),
            max_block_hours: 2,
        }
    }
}

// ------------------------------------------------------------- availability

pub fn availability(app: &mut App, ui: &mut Ui) {
    widgets::heading(ui, t("Öğretim elemanı uygunluk saatleri", "Teacher availability"));
    ui.weak(t(
        "Uygun olmadığı saatlere ders konulamaz. Tercih ettiği saatler otomatik programda önce denenir.",
        "No lesson can be put in unavailable hours. Preferred hours are tried first by the automatic timetable.",
    ));
    ui.add_space(6.0);
    let editable = app.can(Permission::ManageRecords);

    if editable {
        let teachers = widgets::teachers(&app.store);
        let mut add = false;
        egui::CollapsingHeader::new(RichText::new(t("➕ Saat aralığı ekle", "➕ Add time block")).strong()).default_open(true).show(ui, |ui| {
            let f = &mut app.planning;
            ui.horizontal_wrapped(|ui| {
                ui.label(t("Öğretim elemanı", "Teacher"));
                widgets::id_combo(ui, "av_teacher", &mut f.teacher, &teachers, None);
                ui.selectable_value(&mut f.kind, AvailabilityKind::Unavailable, AvailabilityKind::Unavailable.tr());
                ui.selectable_value(&mut f.kind, AvailabilityKind::Preferred, AvailabilityKind::Preferred.tr());
                ui.label(t("Gün", "Day"));
                widgets::day_combo(ui, "av_day", &mut f.day);
                ui.label(t("Başlangıç", "Start"));
                widgets::time_field(ui, &mut f.start);
                ui.label(t("Bitiş", "End"));
                widgets::time_field(ui, &mut f.end);
                add = ui.button(t("Ekle", "Add")).clicked();
            });
        });
        if add {
            let id = app.store.next_availability_id();
            let f = &app.planning;
            let (kind, day) = (f.kind, f.day);
            let result = (|| {
                let teacher = f.teacher.ok_or(t("Bir öğretim elemanı seçin.", "Choose a teacher."))?;
                let start = widgets::parse_time(&f.start, t("Başlangıç", "Start"))?;
                let end = widgets::parse_time(&f.end, t("Bitiş", "End"))?;
                Availability::new(id, teacher, kind, day, start, end)
            })()
            .and_then(|block| {
                let action = format!(
                    "added availability [{id}]: teacher [{}] {} {} {}-{}",
                    block.teacher_id(),
                    kind.label(),
                    day,
                    block.start_time(),
                    block.end_time()
                );
                app.store.add_availability(block).map(|()| action)
            });
            match result {
                Ok(action) => app.report_logged(Ok(()), t("Saat aralığı eklendi.", "Time block added."), &action),
                Err(problem) => app.error(problem),
            }
        }
        ui.separator();
    }

    let mut remove = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("availability").striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
            for title in ["#", t("Öğretim elemanı", "Teacher"), t("Tür", "Kind"), t("Gün", "Day"), t("Saat", "Time"), ""] {
                ui.label(RichText::new(title).strong());
            }
            ui.end_row();
            for a in app.store.availability() {
                ui.label(a.id().to_string());
                ui.label(app.store.find_teacher(a.teacher_id()).map_or("?", |t| t.full_name()));
                let color = match a.kind() {
                    AvailabilityKind::Unavailable => egui::Color32::from_rgb(210, 60, 60),
                    AvailabilityKind::Preferred => egui::Color32::from_rgb(46, 150, 92),
                };
                ui.colored_label(color, a.kind().tr());
                ui.label(a.day().tr());
                ui.label(format!("{}–{}", a.start_time(), a.end_time()));
                if editable && ui.small_button(t("Sil", "Delete")).clicked() {
                    remove = Some(a.id());
                }
                ui.end_row();
            }
        });
    });
    if let Some(id) = remove {
        let result = app.store.remove_availability(id);
        app.report_logged(result, t("Saat aralığı silindi.", "Time block deleted."), &format!("removed availability [{id}]"));
    }
}

// ------------------------------------------------------------ auto schedule

pub fn auto_schedule(app: &mut App, ui: &mut Ui) {
    widgets::heading(ui, t("Otomatik program oluştur", "Build the timetable automatically"));
    if !app.can(Permission::AutoSchedule) {
        ui.weak(t(
            "Otomatik program yalnızca yönetici tarafından oluşturulabilir.",
            "Only an administrator can build the timetable automatically.",
        ));
        return;
    }
    ui.weak(t(
        "Her ders için öğretim elemanını seçin. Program, eksik saatleri tüm kurallara uyarak yerleştirir; tam bir çözüm bulamazsa hiçbir şeyi değiştirmez.",
        "Choose a teacher for each course. The missing hours are placed following every rule; if no complete solution is found, nothing changes.",
    ));
    ui.add_space(6.0);

    // the courses that still miss hours, with their missing minutes
    let missing: Vec<(u32, String, u32, u32)> = app
        .store
        .courses()
        .iter()
        .map(|c| {
            (
                c.id(),
                format!("{} - {}", c.code(), c.name()),
                auto_scheduler::remaining_minutes(&app.store, c.id()),
                c.department_id(),
            )
        })
        .filter(|(_, _, minutes, _)| *minutes > 0)
        .collect();
    if missing.is_empty() {
        ui.label(t("✔ Tüm derslerin haftalık saatleri programda.", "✔ Every course has all its weekly hours on the timetable."));
        return;
    }

    let teachers = widgets::teachers(&app.store);
    let state = &mut app.planning;
    state.assignments.retain(|course, _| missing.iter().any(|m| m.0 == *course));

    if ui
        .button(t("Boş olanlara bölümünden öğretim elemanı ata", "Assign a teacher from the course's department to the empty ones"))
        .on_hover_text(t(
            "Seçilmemiş her derse, kendi bölümünde en az ders atanmış öğretim elemanını seçer.",
            "For each course without a teacher, picks the teacher of its department with the fewest courses so far.",
        ))
        .clicked()
    {
        for (course_id, _, _, department) in &missing {
            if state.assignments.get(course_id).copied().flatten().is_some() {
                continue;
            }
            let least_busy = app
                .store
                .teachers()
                .iter()
                .filter(|t| t.department_id() == *department)
                .min_by_key(|t| state.assignments.values().filter(|v| **v == Some(t.id())).count())
                .map(|t| t.id());
            state.assignments.insert(*course_id, least_busy);
        }
    }
    ui.add_space(4.0);

    egui::Grid::new("auto_courses").striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
        for title in [t("Ders", "Course"), t("Eksik", "Missing"), t("Öğretim elemanı", "Teacher"), ""] {
            ui.label(RichText::new(title).strong());
        }
        ui.end_row();
        for (course_id, name, minutes, _) in &missing {
            ui.label(name);
            ui.label(widgets::hours_text(*minutes));
            let choice = state.assignments.entry(*course_id).or_insert(None);
            widgets::id_combo(ui, &format!("auto_{course_id}"), choice, &teachers, Some(t("— atla —", "— skip —")));
            match *choice {
                Some(teacher) if hierarchy::is_visiting(&app.store, teacher, *course_id) => {
                    let home = widgets::faculty_code(&app.store, hierarchy::home_faculty(&app.store, teacher));
                    ui.label(RichText::new(pick(format!("misafir ({home})"), format!("visiting ({home})"))).weak())
                        .on_hover_text(t(
                            "Başka bir fakülteden. Haftalık saat sınırı tüm fakültelerdeki dersleri sayar.",
                            "From another faculty. The weekly hour limit counts lessons in every faculty.",
                        ));
                }
                _ => {
                    ui.label("");
                }
            }
            ui.end_row();
        }
    });

    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(t("Günler:", "Days:"));
        for (i, day) in Weekday::ALL.into_iter().enumerate() {
            ui.checkbox(&mut state.days[i], day.tr());
        }
    });
    ui.horizontal(|ui| {
        ui.label(t("Gün başı", "Day starts"));
        widgets::time_field(ui, &mut state.day_start);
        ui.label(t("Gün sonu", "Day ends"));
        widgets::time_field(ui, &mut state.day_end);
        ui.label(t("En uzun ders (saat)", "Longest lesson (hours)"));
        ui.add(DragValue::new(&mut state.max_block_hours).range(1..=4));
    });
    ui.add_space(8.0);
    let run = ui
        .add_sized([220.0, 34.0], egui::Button::new(RichText::new(t("⚙  Programı oluştur", "⚙  Build timetable")).size(15.0)))
        .clicked();
    if !run {
        return;
    }

    let requests: Vec<Request> = state
        .assignments
        .iter()
        .filter_map(|(course_id, teacher)| teacher.map(|t| Request { course_id: *course_id, teacher_id: t }))
        .collect();
    if requests.is_empty() {
        app.error(t("En az bir ders için öğretim elemanı seçin.", "Choose a teacher for at least one course."));
        return;
    }
    let options = (|| {
        Ok::<_, String>(Options {
            days: Weekday::ALL
                .into_iter()
                .zip(state.days)
                .filter(|(_, on)| *on)
                .map(|(d, _)| d)
                .collect(),
            day_start: widgets::parse_time(&state.day_start, t("Gün başı", "Day starts"))?,
            day_end: widgets::parse_time(&state.day_end, t("Gün sonu", "Day ends"))?,
            max_block_minutes: state.max_block_hours * 60,
            ..Options::default()
        })
    })();
    let options = match options {
        Ok(o) => o,
        Err(problem) => return app.error(problem),
    };

    match auto_scheduler::auto_schedule(&mut app.store, &requests, &options) {
        Ok(outcome) => {
            let name = app.user().username().to_string();
            app.store.log(
                &name,
                &format!("auto-scheduled {} lesson(s): entries {:?}", outcome.added.len(), outcome.added),
            );
            let (n, tries) = (outcome.added.len(), outcome.attempts);
            app.ok(pick(
                format!("{n} ders yerleştirildi ({tries} deneme). Ders programı sayfasında görebilirsiniz."),
                format!("Placed {n} lesson(s) ({tries} attempts). See them on the timetable page."),
            ));
            app.page = Page::Timetable;
        }
        Err(problem) => app.error(pick(
            format!("{problem} Hiçbir şey değiştirilmedi."),
            format!("{problem} Nothing was changed."),
        )),
    }
}
