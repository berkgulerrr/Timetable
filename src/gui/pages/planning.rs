// Teacher availability and the automatic timetable

use std::collections::BTreeMap;

use eframe::egui::{self, DragValue, RichText, Ui};

use crate::gui::i18n::{pick, t};
use crate::gui::app::{App, Page};
use crate::gui::widgets::{self, Tr};
use crate::model::{Availability, AvailabilityKind, Permission, Weekday};
use crate::service::auto_scheduler::{self, Failure, Options, Request};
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
    /// Back-to-back lessons
    keep_together: bool,
    all_or_nothing: bool,
    /// Place the chosen courses' unlocked lessons again too
    rebuild: bool,
    report: Option<Report>,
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
            keep_together: true,
            all_or_nothing: false,
            rebuild: false,
            report: None,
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

/// What the last run did, shown on the page until the next run
pub struct Report {
    placed: usize,
    removed: usize,
    failed: Vec<Failure>,
    split: Vec<u32>,
}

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
        "Her ders için öğretim elemanını seçin. Eksik saatler tüm kurallara uyarak yerleştirilir; sığmayanlar nedeniyle birlikte aşağıda listelenir. Kilitli (🔒) derslere dokunulmaz.",
        "Choose a teacher for each course. The missing hours are placed following every rule; what doesn't fit is listed below with the reason. Locked (🔒) lessons are never touched.",
    ));
    ui.add_space(6.0);
    last_report(app, ui);

    // the courses with hours to place (in a rebuild also their unlocked
    // lessons), with those minutes
    let rebuild = app.planning.rebuild;
    let todo: Vec<(u32, String, u32, u32)> = app
        .store
        .courses()
        .iter()
        .map(|c| {
            let again = if rebuild { auto_scheduler::unlocked_minutes(&app.store, c.id()) } else { 0 };
            (
                c.id(),
                format!("{} - {}", c.code(), c.name()),
                auto_scheduler::remaining_minutes(&app.store, c.id()) + again,
                c.department_id(),
            )
        })
        .filter(|(_, _, minutes, _)| *minutes > 0)
        .collect();

    options(&mut app.planning, ui);
    ui.add_space(6.0);
    if todo.is_empty() {
        ui.label(t("✔ Tüm derslerin haftalık saatleri programda.", "✔ Every course has all its weekly hours on the timetable."));
        return;
    }

    let teachers = widgets::teachers(&app.store);
    let state = &mut app.planning;
    state.assignments.retain(|course, _| todo.iter().any(|m| m.0 == *course));

    if ui
        .button(t("Boş olanlara bölümünden öğretim elemanı ata", "Assign a teacher from the course's department to the empty ones"))
        .on_hover_text(t(
            "Seçilmemiş her derse, kendi bölümünde en az ders atanmış öğretim elemanını seçer.",
            "For each course without a teacher, picks the teacher of its department with the fewest courses so far.",
        ))
        .clicked()
    {
        for (course_id, _, _, department) in &todo {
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
        let to_place = if rebuild { t("Yerleştirilecek", "To place") } else { t("Eksik", "Missing") };
        for title in [t("Ders", "Course"), to_place, t("Öğretim elemanı", "Teacher"), ""] {
            ui.label(RichText::new(title).strong());
        }
        ui.end_row();
        for (course_id, name, minutes, _) in &todo {
            ui.label(name);
            ui.label(widgets::hours_text(*minutes));
            // a course already on the timetable keeps its teacher unless another is chosen
            let current = app.store.lessons_of_course(*course_id).next().map(|e| e.teacher_id());
            let choice = state.assignments.entry(*course_id).or_insert(current);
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
    let run = ui
        .add_sized([220.0, 34.0], egui::Button::new(RichText::new(t("⚙  Programı oluştur", "⚙  Build timetable")).size(15.0)))
        .clicked();
    if run {
        run_scheduler(app);
    }
}

/// Days, hours and how the lessons are laid out
fn options(state: &mut State, ui: &mut Ui) {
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
    });
    ui.checkbox(
        &mut state.keep_together,
        t(
            "Bir dersin saatlerini tek günde arka arkaya yerleştir (ör. Pazartesi 09:00–13:00)",
            "Keep a course's hours together, back to back on one day (e.g. Monday 09:00–13:00)",
        ),
    )
    .on_hover_text(t(
        "Bir gün içine sığmayan veya o şekilde yerleşemeyen ders, aşağıdaki uzunlukta parçalara bölünür.",
        "A course that doesn't fit in one day, or can't be placed that way, is split into lessons of the length below.",
    ));
    ui.horizontal(|ui| {
        let label = if state.keep_together {
            t("Bölünmesi gerekirse en uzun ders (saat)", "Longest lesson when it has to be split (hours)")
        } else {
            t("En uzun ders (saat)", "Longest lesson (hours)")
        };
        ui.label(label);
        ui.add(DragValue::new(&mut state.max_block_hours).range(1..=4));
    });
    ui.checkbox(
        &mut state.rebuild,
        t(
            "Yeniden kur: seçilen derslerin kilitsiz derslerini de kaldırıp yeniden yerleştir",
            "Rebuild: also take the chosen courses' unlocked lessons off and place them again",
        ),
    )
    .on_hover_text(t(
        "Kilitli (🔒) dersler yerinde kalır. Yeniden kurma ancak her ders yeniden yer bulursa uygulanır; yoksa hiçbir şey değişmez.",
        "Locked (🔒) lessons stay where they are. A rebuild is only kept when every lesson finds a place again; otherwise nothing changes.",
    ));
    ui.add_enabled_ui(!state.rebuild, |ui| {
        ui.checkbox(
            &mut state.all_or_nothing,
            t(
                "Yalnızca her ders yerleşirse uygula (yoksa hiçbir şeyi değiştirme)",
                "Only keep the result when every lesson fits (otherwise change nothing)",
            ),
        );
    });
}

fn run_scheduler(app: &mut App) {
    let state = &app.planning;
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
            days: Weekday::ALL.into_iter().zip(state.days).filter(|(_, on)| *on).map(|(d, _)| d).collect(),
            day_start: widgets::parse_time(&state.day_start, t("Gün başı", "Day starts"))?,
            day_end: widgets::parse_time(&state.day_end, t("Gün sonu", "Day ends"))?,
            max_block_minutes: state.max_block_hours * 60,
            keep_together: state.keep_together,
            all_or_nothing: state.all_or_nothing,
            replace_unlocked: state.rebuild,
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
            let missing: u32 = outcome.failed.iter().map(|f| f.minutes).sum();
            let mut action = format!("auto-scheduled {} lesson(s): entries {:?}", outcome.added.len(), outcome.added);
            if !outcome.removed.is_empty() {
                action.push_str(&format!("; first took off unlocked entries {:?}", outcome.removed));
            }
            if missing > 0 {
                action.push_str(&format!("; {} could not be placed", widgets::hours_text(missing)));
            }
            app.store.log(&name, &action);
            let n = outcome.added.len();
            if outcome.failed.is_empty() {
                app.ok(pick(
                    format!("{n} ders yerleştirildi. Ders programı sayfasında görebilirsiniz."),
                    format!("Placed {n} lesson(s). See them on the timetable page."),
                ));
                if outcome.split.is_empty() {
                    app.page = Page::Timetable;
                }
            } else {
                let missing = widgets::hours_text(missing);
                app.error(pick(
                    format!("{n} ders yerleştirildi; {missing} yerleştirilemedi. Nedenleri aşağıda."),
                    format!("Placed {n} lesson(s); {missing} could not be placed. The reasons are listed below."),
                ));
            }
            app.planning.report = Some(Report {
                placed: n,
                removed: outcome.removed.len(),
                failed: outcome.failed,
                split: outcome.split,
            });
        }
        Err(problem) => {
            app.planning.report = None;
            app.error(pick(format!("{problem} Hiçbir şey değiştirilmedi."), format!("{problem} Nothing was changed.")));
        }
    }
}

/// What the last run could not do, and why
fn last_report(app: &mut App, ui: &mut Ui) {
    let Some(report) = &app.planning.report else {
        return;
    };
    if report.failed.is_empty() && report.split.is_empty() {
        return;
    }
    let store = &app.store;
    let course = |id: u32| store.find_course(id).map_or("?".to_string(), |c| format!("{} - {}", c.code(), c.name()));
    let mut close = false;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            let replaced = if report.removed > 0 {
                pick(format!(" ({} ders yeniden yerleşti)", report.removed), format!(" ({} placed again)", report.removed))
            } else {
                String::new()
            };
            ui.label(RichText::new(pick(
                format!("Son çalıştırma: {} ders yerleştirildi{replaced}.", report.placed),
                format!("Last run: {} lesson(s) placed{replaced}.", report.placed),
            )).strong());
            close = ui.small_button(t("Kapat", "Close")).clicked();
        });
        if !report.failed.is_empty() {
            ui.colored_label(egui::Color32::from_rgb(210, 60, 60), t("Yerleştirilemeyenler:", "Could not be placed:"));
            egui::Grid::new("auto_failed").striped(true).spacing([18.0, 4.0]).show(ui, |ui| {
                for title in [t("Ders", "Course"), t("Öğretim elemanı", "Teacher"), t("Saat", "Hours"), t("Neden", "Reason")] {
                    ui.label(RichText::new(title).strong());
                }
                ui.end_row();
                for f in &report.failed {
                    ui.label(course(f.course_id));
                    ui.label(store.find_teacher(f.teacher_id).map_or("?", |t| t.full_name()));
                    ui.label(widgets::hours_text(f.minutes));
                    ui.label(&f.reason);
                    ui.end_row();
                }
            });
            ui.weak(t(
                "Daha fazla gün veya daha uzun günler seçmeyi, başka bir öğretim elemanını ya da dersliği denemeyi düşünün.",
                "Try more days or longer days, another teacher, or another classroom.",
            ));
        }
        if !report.split.is_empty() {
            let names: Vec<String> = report.split.iter().map(|id| course(*id)).collect();
            ui.weak(pick(
                format!("Tek blokta yerleşemediği için bölünen dersler: {}", names.join(", ")),
                format!("Split because they couldn't stay in one block: {}", names.join(", ")),
            ));
        }
    });
    if close {
        app.planning.report = None;
    }
    ui.add_space(6.0);
}
