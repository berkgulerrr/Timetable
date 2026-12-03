// The timetable: a week grid (or a list), filters, adding and removing
// lessons, and the conflict report.

use eframe::egui::{self, RichText, Stroke, Ui};

use crate::gui::i18n::{pick, t};
use crate::gui::app::App;
use crate::gui::widgets::{self, Items, Tr};
use crate::model::{ChangeRequest, Permission, ScheduleEntry, Weekday};
use crate::repository::DataStore;
use crate::service::{hierarchy, schedule_service};
use crate::service::workflow::{self, Outcome};

pub struct State {
    pub filter: Filter,
    list_view: bool,
    course: Option<u32>,
    teacher: Option<u32>,
    classroom: Option<u32>,
    day: Weekday,
    start: String,
    end: String,
}

impl Default for State {
    fn default() -> State {
        State {
            filter: Filter::default(),
            list_view: false,
            course: None,
            teacher: None,
            classroom: None,
            day: Weekday::Monday,
            start: "09:00".to_string(),
            end: "11:00".to_string(),
        }
    }
}

/// The five filters; None means "every value". The export uses them too.
#[derive(Default, Clone)]
pub struct Filter {
    pub faculty: Option<u32>,
    pub department: Option<u32>,
    pub teacher: Option<u32>,
    pub classroom: Option<u32>,
    pub day: Option<Weekday>,
}

impl Filter {
    pub fn apply<'a>(&self, store: &'a DataStore) -> Vec<&'a ScheduleEntry> {
        let mut entries = schedule_service::filter(store, self.department, self.teacher, self.classroom, self.day);
        if let Some(faculty) = self.faculty {
            entries.retain(|e| hierarchy::entry_in_faculty(store, e.department_id(), faculty));
        }
        entries
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let faculties = widgets::faculties(&app.store);
    let departments = widgets::departments(&app.store);
    let teachers = widgets::teachers(&app.store);
    let classrooms = widgets::classrooms(&app.store);
    let courses = widgets::courses(&app.store);

    widgets::heading(ui, t("Ders programı", "Timetable"));
    filters(app, ui, &faculties, &departments, &teachers, &classrooms);
    ui.separator();

    if app.can(Permission::ChangeScheduleDirectly) || app.can(Permission::RequestScheduleChange) {
        add_form(app, ui, &courses, &teachers, &classrooms);
    }
    conflict_report(app, ui);
    ui.separator();

    let may_change = app.can(Permission::ChangeScheduleDirectly) || app.can(Permission::RequestScheduleChange);
    let mut remove: Option<u32> = None;
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        let entries = app.timetable.filter.apply(&app.store);
        if app.store.schedule().is_empty() {
            ui.weak(t(
                "Programda henüz ders yok. Yukarıdan ders ekleyin veya \"Otomatik program\" sayfasından programı oluşturun.",
                "No lessons yet. Add one above or build the timetable on the \"Automatic timetable\" page.",
            ));
        } else if entries.is_empty() {
            ui.weak(t("Filtreye uyan ders yok.", "No lesson matches the filters."));
        } else if app.timetable.list_view {
            remove = list_view(ui, &app.store, &entries, may_change);
        } else {
            remove = week_view(ui, &app.store, &entries, may_change);
        }
    });

    if let Some(entry_id) = remove {
        submit(app, ChangeRequest::RemoveEntry { entry_id }, t("Ders programdan silindi.", "Lesson removed from the timetable."));
    }
}

fn filters(app: &mut App, ui: &mut Ui, faculties: &Items, departments: &Items, teachers: &Items, classrooms: &Items) {
    let filter = &mut app.timetable.filter;
    ui.horizontal_wrapped(|ui| {
        if !faculties.is_empty() {
            ui.label(t("Fakülte", "Faculty"));
            widgets::id_combo(ui, "f_faculty", &mut filter.faculty, faculties, Some(widgets::all()));
        }
        ui.label(t("Bölüm", "Department"));
        widgets::id_combo(ui, "f_dept", &mut filter.department, departments, Some(widgets::all()));
        ui.label(t("Öğretim elemanı", "Teacher"));
        widgets::id_combo(ui, "f_teacher", &mut filter.teacher, teachers, Some(widgets::all()));
        ui.label(t("Derslik", "Classroom"));
        widgets::id_combo(ui, "f_room", &mut filter.classroom, classrooms, Some(widgets::all()));
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(t("Gün", "Day"));
        widgets::optional_day_combo(ui, "f_day", &mut filter.day);
        if ui.button(t("Filtreleri temizle", "Clear filters")).clicked() {
            *filter = Filter::default();
        }
        ui.separator();
        ui.selectable_value(&mut app.timetable.list_view, false, t("Haftalık görünüm", "Week view"));
        ui.selectable_value(&mut app.timetable.list_view, true, t("Liste", "List"));
    });
}

fn add_form(app: &mut App, ui: &mut Ui, courses: &Items, teachers: &Items, classrooms: &Items) {
    let direct = app.can(Permission::ChangeScheduleDirectly);
    let mut submit_clicked = false;
    egui::CollapsingHeader::new(RichText::new(t("➕ Ders ekle", "➕ Add lesson")).strong())
        .default_open(true)
        .show(ui, |ui| {
            let form = &mut app.timetable;
            ui.horizontal_wrapped(|ui| {
                ui.label(t("Ders", "Course"));
                widgets::id_combo(ui, "a_course", &mut form.course, courses, None);
                ui.label(t("Öğretim elemanı", "Teacher"));
                widgets::id_combo(ui, "a_teacher", &mut form.teacher, teachers, None);
                ui.label(t("Derslik", "Classroom"));
                widgets::id_combo(ui, "a_room", &mut form.classroom, classrooms, None);
            });
            ui.horizontal(|ui| {
                ui.label(t("Gün", "Day"));
                widgets::day_combo(ui, "a_day", &mut form.day);
                ui.label(t("Başlangıç", "Start"));
                widgets::time_field(ui, &mut form.start);
                ui.label(t("Bitiş", "End"));
                widgets::time_field(ui, &mut form.end);
                let text = if direct {
                    t("Programa ekle", "Add to timetable")
                } else {
                    t("Onaya gönder", "Send for approval")
                };
                submit_clicked = ui.button(text).clicked();
            });
            if let (Some(course), Some(teacher)) = (form.course, form.teacher) {
                visiting_note(ui, &app.store, teacher, course);
            }
            if !direct {
                ui.weak(t(
                    "Düzenleyici olarak değişiklikleriniz hemen denetlenir, sonra bir yöneticinin onayını bekler.",
                    "As an editor, your changes are checked at once, then wait for an administrator's approval.",
                ));
            }
        });

    if submit_clicked {
        match build_request(&app.timetable) {
            Ok(request) => submit(app, request, t("Ders programa eklendi.", "Lesson added to the timetable.")),
            Err(problem) => app.error(problem),
        }
    }
}

/// A line under the form when the teacher comes from another faculty or
/// department. It is allowed; the note only makes it visible.
pub fn visiting_note(ui: &mut Ui, store: &DataStore, teacher_id: u32, course_id: u32) {
    let home = store
        .find_teacher(teacher_id)
        .and_then(|t| store.find_department(t.department_id()))
        .map_or("?", |d| d.code());
    if hierarchy::is_visiting(store, teacher_id, course_id) {
        let faculty = hierarchy::home_faculty(store, teacher_id)
            .and_then(|f| store.find_faculty(f))
            .map_or("?", |f| f.code());
        ui.weak(pick(
            format!("ℹ Misafir öğretim elemanı: başka bir fakülteden ({faculty} / {home}). Haftalık saat sınırı tüm fakültelerdeki dersleri sayar."),
            format!("ℹ Visiting teacher from another faculty ({faculty} / {home}). The weekly hour limit counts lessons in every faculty."),
        ));
    } else if hierarchy::is_outside_department(store, teacher_id, course_id) {
        ui.weak(pick(
            format!("ℹ Öğretim elemanı başka bir bölümden ({home})."),
            format!("ℹ The teacher is from another department ({home})."),
        ));
    }
}

fn build_request(form: &State) -> Result<ChangeRequest, String> {
    Ok(ChangeRequest::AddEntry {
        course_id: form.course.ok_or(t("Bir ders seçin.", "Choose a course."))?,
        teacher_id: form.teacher.ok_or(t("Bir öğretim elemanı seçin.", "Choose a teacher."))?,
        classroom_id: form.classroom.ok_or(t("Bir derslik seçin.", "Choose a classroom."))?,
        day: form.day,
        start: widgets::parse_time(&form.start, t("Başlangıç", "Start"))?,
        end: widgets::parse_time(&form.end, t("Bitiş", "End"))?,
    })
}

/// Sends a change through the approval workflow, like the console menu does
fn submit(app: &mut App, request: ChangeRequest, done: &str) {
    let user = app.user().clone();
    match workflow::request_change(&mut app.store, &user, request) {
        Ok(Outcome::Applied) => app.ok(done),
        Ok(Outcome::Pending(id)) => app.ok(pick(
            format!("Değişiklik tüm denetimlerden geçti ve [{id}] numarasıyla yönetici onayını bekliyor."),
            format!("The change passed every check and waits for approval as [{id}]."),
        )),
        Err(problem) => app.error(problem),
    }
}

fn conflict_report(app: &App, ui: &mut Ui) {
    let problems = schedule_service::find_conflicts(&app.store);
    let title = if problems.is_empty() {
        let n = app.store.schedule().len();
        RichText::new(pick(format!("✔ Çakışma yok ({n} ders)"), format!("✔ No conflicts ({n} lessons)")))
    } else {
        let n = problems.len();
        RichText::new(pick(format!("▲ {n} çakışma bulundu"), format!("▲ {n} conflict(s) found"))).color(egui::Color32::from_rgb(210, 60, 60))
    };
    egui::CollapsingHeader::new(title)
        .id_salt("conflicts")
        .default_open(!problems.is_empty())
        .show(ui, |ui| {
            if problems.is_empty() {
                ui.weak(t(
                    "Öğretim elemanı, derslik, öğrenci grubu ve uygunluk saatleri sorunsuz.",
                    "Teachers, classrooms, student groups and availability hours are all fine.",
                ));
            }
            for problem in &problems {
                ui.label(problem);
            }
        });
}

/// One column per day; returns the id of a lesson whose "Sil" was clicked
fn week_view(ui: &mut Ui, store: &DataStore, entries: &[&ScheduleEntry], may_change: bool) -> Option<u32> {
    let days: Vec<Weekday> = Weekday::ALL
        .into_iter()
        .filter(|d| (*d as usize) < 5 || entries.iter().any(|e| e.day() == *d))
        .collect();
    let mut remove = None;
    ui.columns(days.len(), |columns| {
        for (column, day) in columns.iter_mut().zip(&days) {
            column.vertical_centered(|ui| ui.label(RichText::new(day.tr()).size(16.0).strong()));
            column.separator();
            let mut of_day: Vec<&&ScheduleEntry> = entries.iter().filter(|e| e.day() == *day).collect();
            of_day.sort_by_key(|e| (e.start_time(), e.id()));
            if of_day.is_empty() {
                column.weak(t("Ders yok", "No lessons"));
            }
            for e in of_day {
                if lesson_card(column, store, e, may_change) {
                    remove = Some(e.id());
                }
            }
        }
    });
    remove
}

/// Returns true when its "Sil" button was clicked
fn lesson_card(ui: &mut Ui, store: &DataStore, e: &ScheduleEntry, may_change: bool) -> bool {
    let course = store.find_course(e.course_id());
    let color = widgets::color_for(e.course_id());
    let mut clicked = false;
    egui::Frame::group(ui.style())
        .stroke(Stroke::new(2.0, color))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}–{}", e.start_time(), e.end_time())).strong());
                if may_change {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        clicked = ui
                            .small_button(t("Sil", "Delete"))
                            .on_hover_text(t("Bu dersi programdan sil", "Remove this lesson from the timetable"))
                            .clicked();
                    });
                }
            });
            ui.label(RichText::new(course.map_or("?", |c| c.code())).color(color).strong());
            ui.label(course.map_or("?", |c| c.name()));
            ui.weak(store.find_teacher(e.teacher_id()).map_or("?", |t| t.full_name()));
            let room = store.find_classroom(e.classroom_id()).map_or("?", |c| c.code());
            let year = e.class_year();
            ui.weak(pick(format!("{room} · {year}. sınıf"), format!("{room} · year {year}")));
        });
    clicked
}

fn list_view(ui: &mut Ui, store: &DataStore, entries: &[&ScheduleEntry], may_change: bool) -> Option<u32> {
    let mut remove = None;
    egui::Grid::new("lesson_list").striped(true).spacing([18.0, 6.0]).show(ui, |ui| {
        for title in [
            "#",
            t("Gün", "Day"),
            t("Saat", "Time"),
            t("Ders", "Course"),
            t("Öğretim elemanı", "Teacher"),
            t("Derslik", "Classroom"),
            t("Bölüm / sınıf", "Department / year"),
            "",
        ] {
            ui.label(RichText::new(title).strong());
        }
        ui.end_row();
        for e in entries {
            let course = store.find_course(e.course_id());
            ui.label(e.id().to_string());
            ui.label(e.day().tr());
            ui.label(format!("{}–{}", e.start_time(), e.end_time()));
            ui.label(course.map_or("?".to_string(), |c| format!("{} {}", c.code(), c.name())));
            ui.label(store.find_teacher(e.teacher_id()).map_or("?", |t| t.full_name()));
            ui.label(store.find_classroom(e.classroom_id()).map_or("?", |c| c.code()));
            ui.label(format!(
                "{} / {}",
                store.find_department(e.department_id()).map_or("?", |d| d.code()),
                e.class_year()
            ));
            if may_change && ui.small_button(t("Sil", "Delete")).clicked() {
                remove = Some(e.id());
            }
            ui.end_row();
        }
    });
    remove
}
