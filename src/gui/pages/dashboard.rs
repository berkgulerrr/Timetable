// The dashboard: the state of the whole timetable at a glance. Per faculty
// how many courses are fully, partly or not at all on the timetable and how
// many conflicts there are; the courses still missing hours; the most
// loaded teachers; the most and least used rooms.
//
// Working it out goes over every lesson, so it is kept and only worked out
// again when the data changes (or "Refresh" is clicked).

use eframe::egui::{self, Color32, ProgressBar, RichText, Ui};

use crate::gui::app::App;
use crate::gui::i18n::{pick, t};
use crate::gui::widgets;
use crate::repository::DataStore;
use crate::service::dashboard::{self, Dashboard};

/// How many rows the long lists show
const SHOWN: usize = 15;

#[derive(Default)]
pub struct State {
    cached: Option<(Fingerprint, Dashboard)>,
}

/// Changes whenever a record or a lesson is added, removed or changed (each
/// change is written to the history) or other data is loaded
#[derive(Clone, Copy, PartialEq, Eq)]
struct Fingerprint([usize; 8]);

impl Fingerprint {
    fn of(store: &DataStore) -> Fingerprint {
        Fingerprint([
            store.schedule().len(),
            store.history().len(),
            store.courses().len(),
            store.teachers().len(),
            store.classrooms().len(),
            store.departments().len(),
            store.faculties().len(),
            store.history().last().map_or(0, |h| h.seq() as usize),
        ])
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    widgets::heading(ui, t("Pano", "Dashboard"));
    let now = Fingerprint::of(&app.store);
    let mut refresh = false;
    ui.horizontal(|ui| {
        ui.weak(t(
            "Veriler değiştikçe kendiliğinden güncellenir.",
            "Updates by itself whenever the data changes.",
        ));
        refresh = ui.small_button(t("⟳ Yenile", "⟳ Refresh")).clicked();
    });
    if refresh || app.dashboard.cached.as_ref().is_none_or(|(seen, _)| *seen != now) {
        app.dashboard.cached = Some((now, dashboard::dashboard(&app.store)));
    }
    let Some((_, board)) = &app.dashboard.cached else {
        return;
    };
    let store = &app.store;
    ui.separator();
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        tiles(ui, board);
        ui.add_space(12.0);
        faculties(ui, store, board);
        ui.add_space(12.0);
        unscheduled(ui, store, board);
        ui.add_space(12.0);
        ui.columns(2, |columns| {
            teachers(&mut columns[0], store, board);
            rooms(&mut columns[1], store, board);
        });
    });
}

fn section(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).size(16.0).strong());
}

/// The headline numbers
fn tiles(ui: &mut Ui, board: &Dashboard) {
    let complete = board.courses.iter().filter(|c| c.is_complete()).count();
    let overloaded = board.teachers.iter().filter(|t| t.share() > 1.0).count();
    let red = Color32::from_rgb(210, 60, 60);
    let green = Color32::from_rgb(46, 150, 92);
    ui.horizontal_wrapped(|ui| {
        tile(ui, &board.lessons.to_string(), t("ders programda", "lessons on the timetable"), None);
        tile(
            ui,
            &board.conflicts.to_string(),
            t("çakışma", "conflicts"),
            Some(if board.conflicts == 0 { green } else { red }),
        );
        tile(
            ui,
            &format!("{complete} / {}", board.courses.len()),
            t("ders tüm saatleriyle programda", "courses with all their hours placed"),
            Some(if complete == board.courses.len() { green } else { Color32::from_rgb(214, 140, 40) }),
        );
        tile(
            ui,
            &overloaded.to_string(),
            t("öğretim elemanı sınırını aşıyor", "teachers over their limit"),
            (overloaded > 0).then_some(red),
        );
        tile(
            ui,
            &format!("%{:.0}", board.rooms_overall.time_share * 100.0),
            t("derslik zamanı kullanılıyor", "of room time in use"),
            None,
        );
        tile(
            ui,
            &board.rooms_overall.unused.to_string(),
            t("derslik hiç kullanılmıyor", "rooms never used"),
            None,
        );
    });
}

fn tile(ui: &mut Ui, number: &str, label: &str, color: Option<Color32>) {
    egui::Frame::group(ui.style()).inner_margin(10.0).show(ui, |ui| {
        ui.set_min_width(150.0);
        ui.vertical(|ui| {
            let text = RichText::new(number).size(24.0).strong();
            ui.label(match color {
                Some(color) => text.color(color),
                None => text,
            });
            ui.weak(label);
        });
    });
}

fn faculties(ui: &mut Ui, store: &DataStore, board: &Dashboard) {
    section(ui, t("Fakülteler", "Faculties"));
    egui::Grid::new("dash_faculties").striped(true).spacing([20.0, 6.0]).show(ui, |ui| {
        for title in [
            t("Fakülte", "Faculty"),
            t("Bölüm", "Departments"),
            t("Ders", "Courses"),
            t("Tamam", "Complete"),
            t("Eksik saatli", "Partly placed"),
            t("Programda yok", "Not placed"),
            t("Ders saati", "Lessons"),
            t("Çakışma", "Conflicts"),
        ] {
            ui.label(RichText::new(title).strong());
        }
        ui.end_row();
        for row in &board.faculties {
            let name = match row.faculty_id {
                Some(id) => store.find_faculty(id).map_or("?".to_string(), |f| format!("{} {}", f.code(), f.name())),
                None => t("(fakültesiz bölümler)", "(departments in no faculty)").to_string(),
            };
            ui.label(name);
            ui.label(row.departments.to_string());
            ui.label(row.courses.to_string());
            ui.label(row.complete.to_string());
            warn_count(ui, row.partial, Color32::from_rgb(214, 140, 40));
            warn_count(ui, row.unscheduled, Color32::from_rgb(214, 140, 40));
            ui.label(row.lessons.to_string());
            warn_count(ui, row.conflicts, Color32::from_rgb(210, 60, 60));
            ui.end_row();
        }
    });
}

/// A number, coloured when it is not 0
fn warn_count(ui: &mut Ui, n: usize, color: Color32) {
    if n == 0 {
        ui.label("0");
    } else {
        ui.colored_label(color, n.to_string());
    }
}

/// The courses still missing hours, those missing most first
fn unscheduled(ui: &mut Ui, store: &DataStore, board: &Dashboard) {
    let mut missing: Vec<_> = board.courses.iter().filter(|c| !c.is_complete()).collect();
    missing.sort_by_key(|c| (std::cmp::Reverse(c.missing_minutes()), c.course_id));
    section(
        ui,
        &pick(
            format!("Programda eksik saati olan dersler ({})", missing.len()),
            format!("Courses with hours still to place ({})", missing.len()),
        ),
    );
    if missing.is_empty() {
        ui.weak(t("Her dersin tüm haftalık saatleri programda.", "Every course has all its weekly hours on the timetable."));
        return;
    }
    egui::Grid::new("dash_missing").striped(true).spacing([20.0, 4.0]).show(ui, |ui| {
        for title in [
            t("Ders", "Course"),
            t("Bölüm / sınıf", "Department / year"),
            t("Programda", "Placed"),
            t("Eksik", "Missing"),
        ] {
            ui.label(RichText::new(title).strong());
        }
        ui.end_row();
        for progress in missing.iter().take(SHOWN) {
            let Some(course) = store.find_course(progress.course_id) else {
                continue;
            };
            ui.label(format!("{} {}", course.code(), course.name()));
            ui.label(format!(
                "{} / {}",
                store.find_department(course.department_id()).map_or("?", |d| d.code()),
                course.class_year()
            ));
            ui.add(
                ProgressBar::new(progress.scheduled_minutes as f32 / progress.needed_minutes.max(1) as f32)
                    .desired_width(140.0)
                    .text(format!(
                        "{} / {}",
                        widgets::hours_text(progress.scheduled_minutes),
                        widgets::hours_text(progress.needed_minutes)
                    )),
            );
            ui.label(widgets::hours_text(progress.missing_minutes()));
            ui.end_row();
        }
    });
    if missing.len() > SHOWN {
        ui.weak(pick(
            format!("… ve {} ders daha. Otomatik program sayfası bunları yerleştirebilir.", missing.len() - SHOWN),
            format!("… and {} more. The automatic timetable page can place them.", missing.len() - SHOWN),
        ));
    }
}

/// The most loaded teachers, and how many have nothing yet
fn teachers(ui: &mut Ui, store: &DataStore, board: &Dashboard) {
    section(ui, t("Öğretim elemanı yükü", "Teacher load"));
    let idle = board.teachers.iter().filter(|t| t.minutes == 0).count();
    ui.weak(pick(
        format!("{} öğretim elemanı, {idle} tanesinin programda dersi yok. En yüklüler:", board.teachers.len()),
        format!("{} teachers, {idle} with no lessons yet. The most loaded:", board.teachers.len()),
    ));
    let mut loads: Vec<_> = board.teachers.iter().collect();
    loads.sort_by(|a, b| b.share().total_cmp(&a.share()).then(a.teacher_id.cmp(&b.teacher_id)));
    egui::Grid::new("dash_teachers").spacing([12.0, 4.0]).show(ui, |ui| {
        for load in loads.iter().take(SHOWN) {
            ui.label(store.find_teacher(load.teacher_id).map_or("?", |t| t.full_name()));
            let bar = ProgressBar::new(load.share().min(1.0) as f32).desired_width(180.0).text(format!(
                "{} / {}",
                widgets::hours_text(load.minutes),
                widgets::hours_text(load.limit_minutes)
            ));
            ui.add(if load.share() > 1.0 { bar.fill(Color32::from_rgb(210, 60, 60)) } else { bar });
            ui.end_row();
        }
    });
}

/// The most and the least used rooms
fn rooms(ui: &mut Ui, store: &DataStore, board: &Dashboard) {
    section(ui, t("Derslik kullanımı", "Room use"));
    ui.weak(pick(
        format!(
            "Hafta içi 09:00–17:00 içinde. Ortalama doluluk %{:.0}.",
            board.rooms_overall.seat_share * 100.0
        ),
        format!(
            "Within weekdays 09:00–17:00. Seats filled on average {:.0}%.",
            board.rooms_overall.seat_share * 100.0
        ),
    ));
    let mut usage: Vec<_> = board.rooms.iter().collect();
    usage.sort_by(|a, b| b.time_share().total_cmp(&a.time_share()).then(a.classroom_id.cmp(&b.classroom_id)));
    let half = SHOWN / 2 + 1;
    let ends: Vec<_> = if usage.len() <= 2 * half {
        usage.iter().collect()
    } else {
        usage[..half].iter().chain(usage[usage.len() - half..].iter()).collect()
    };
    egui::Grid::new("dash_rooms").spacing([12.0, 4.0]).show(ui, |ui| {
        for (i, u) in ends.iter().enumerate() {
            if usage.len() > 2 * half && i == half {
                ui.weak("…");
                ui.end_row();
            }
            ui.label(store.find_classroom(u.classroom_id).map_or("?", |c| c.code()));
            ui.add(
                ProgressBar::new(u.time_share().min(1.0) as f32)
                    .desired_width(180.0)
                    .text(format!("%{:.0} · {} {}", u.time_share() * 100.0, u.lessons, t("ders", "lessons"))),
            );
            ui.end_row();
        }
    });
}
