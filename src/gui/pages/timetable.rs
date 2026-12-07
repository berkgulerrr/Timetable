// The timetable: a week grid (or a list), filters, adding and removing
// lessons, and the conflict report.
//
// In the week grid a lesson can be dragged to another day and hour. While it
// is dragged every slot shows whether the lesson may go there (green) or
// not (red, with the reason next to the pointer), using the same checks as
// adding a lesson. Lessons that clash are outlined in red.
//
// A lesson can be locked (🔒): it can't be dragged or deleted until it is
// unlocked, and the automatic timetable works around it.
//
// The add-lesson form only offers the courses, teachers and classrooms that
// can be used at the chosen day and time (service::choices).

use std::collections::HashSet;

use eframe::egui::{self, Color32, RichText, Stroke, Ui};

use crate::gui::i18n::{pick, t};
use crate::gui::app::App;
use crate::gui::widgets::{self, Items, ListView, Tr};
use crate::model::{ChangeRequest, Permission, ScheduleEntry, Time, Weekday};
use crate::repository::DataStore;
use crate::service::choices::{self, Slot};
use crate::service::{hierarchy, schedule_service};
use crate::service::workflow::{self, Outcome};

pub struct State {
    pub filter: Filter,
    list_view: bool,
    /// The page of the list view
    list: ListView,
    course: Option<u32>,
    teacher: Option<u32>,
    classroom: Option<u32>,
    day: Weekday,
    start: String,
    end: String,
    /// The add-lesson form leaves out choices that can't be used then
    hide_unusable: bool,
}

impl Default for State {
    fn default() -> State {
        State {
            filter: Filter::default(),
            list_view: false,
            list: ListView::default(),
            course: None,
            teacher: None,
            classroom: None,
            day: Weekday::Monday,
            start: "09:00".to_string(),
            end: "11:00".to_string(),
            hide_unusable: true,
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
    let conflicts = schedule_service::conflicts(&app.store);
    conflict_report(app, ui, &conflicts);
    ui.separator();

    let clashing: HashSet<u32> = conflicts.iter().flat_map(|c| c.entries.iter().copied()).collect();
    let may_change = app.can(Permission::ChangeScheduleDirectly) || app.can(Permission::RequestScheduleChange);
    let mut action = Action::Nothing;
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        let entries = app.timetable.filter.apply(&app.store);
        if app.store.schedule().is_empty() {
            ui.weak(t(
                "Programda henüz ders yok. Yukarıdan ders ekleyin veya \"Otomatik program\" sayfasından programı oluşturun.",
                "No lessons yet. Add one above or build the timetable on the \"Automatic timetable\" page.",
            ));
        } else if entries.is_empty() {
            ui.weak(t("Filtreye uyan ders yok.", "No lesson matches the filters."));
        } else if app.timetable.list_view || entries.len() > WEEK_LIMIT {
            if !app.timetable.list_view {
                ui.weak(pick(
                    format!("Haftalık görünüm için {} ders çok fazla (en çok {WEEK_LIMIT}): bir bölüm, öğretim elemanı veya derslik seçin. Şimdilik liste gösteriliyor.", entries.len()),
                    format!("{} lessons are too many for the week view (at most {WEEK_LIMIT}): choose a department, teacher or room. The list is shown meanwhile.", entries.len()),
                ));
            }
            action = list_view(ui, &app.store, &entries, may_change, &clashing, &mut app.timetable.list);
        } else {
            action = week_view(ui, &app.store, &entries, may_change, &clashing);
        }
    });

    match action {
        Action::Nothing => {}
        Action::Remove(entry_id) => submit(
            app,
            ChangeRequest::RemoveEntry { entry_id },
            t("Ders programdan silindi.", "Lesson removed from the timetable."),
        ),
        Action::Move(request) => submit(app, request, t("Ders taşındı.", "Lesson moved.")),
        Action::Lock(entry_id, locked) => {
            let result = schedule_service::set_locked(&mut app.store, entry_id, locked);
            let (done, action) = if locked {
                (t("Ders kilitlendi: taşınamaz ve silinemez.", "Lesson locked: it can't be moved or deleted."), "locked")
            } else {
                (t("Dersin kilidi açıldı.", "Lesson unlocked."), "unlocked")
            };
            app.report_logged(result, done, &format!("{action} schedule entry [{entry_id}]"));
        }
        Action::Refused(problem) => app.error(pick(
            format!("Ders oraya taşınamaz: {problem}"),
            format!("The lesson can't go there: {problem}"),
        )),
    }
}

/// The week grid draws every lesson; more than this, and the list (which
/// has pages) is shown instead
const WEEK_LIMIT: usize = 300;

/// What a click or a drop in the timetable asks for
enum Action {
    Nothing,
    Remove(u32),
    Move(ChangeRequest),
    /// Lock (true) or unlock a lesson
    Lock(u32, bool),
    /// A lesson dropped where it may not go, with the reason
    Refused(String),
}

/// What is dragged in the week grid: a lesson's id
struct Dragged(u32);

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

    // what can be used at the chosen day and time
    let form = &app.timetable;
    let store = &app.store;
    let slot = match (widgets::parse_time(&form.start, ""), widgets::parse_time(&form.end, "")) {
        (Ok(start), Ok(end)) => Slot::new(form.day, start, end),
        _ => None,
    };
    let hide = form.hide_unusable;
    let course_id = form.course;
    let courses = usable(courses, form.course, hide, |id| choices::course_problem(store, id, slot));
    let teachers = usable(teachers, form.teacher, hide, |id| choices::teacher_problem(store, id, slot));
    let classrooms = usable(classrooms, form.classroom, hide, |id| choices::room_problem(store, id, course_id, slot));

    egui::CollapsingHeader::new(RichText::new(t("➕ Ders ekle", "➕ Add lesson")).strong())
        .default_open(true)
        .show(ui, |ui| {
            let form = &mut app.timetable;
            ui.horizontal_wrapped(|ui| {
                ui.label(t("Ders", "Course"));
                widgets::id_combo(ui, "a_course", &mut form.course, &courses.items, None);
                ui.label(t("Öğretim elemanı", "Teacher"));
                widgets::id_combo(ui, "a_teacher", &mut form.teacher, &teachers.items, None);
                ui.label(t("Derslik", "Classroom"));
                widgets::id_combo(ui, "a_room", &mut form.classroom, &classrooms.items, None);
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(
                    &mut form.hide_unusable,
                    t("Bu gün ve saatte kullanılamayanları gizle", "Hide what can't be used at this day and time"),
                )
                .on_hover_text(t(
                    "Tüm saatleri programda olan veya öğrencileri o saatte dolu dersler, o saatte dolu, uygun olmayan ya da haftalık sınırına ulaşmış öğretim elemanları ve o saatte dolu ya da derse uymayan (küçük, yanlış tür, projeksiyon/ekipman eksik) derslikler listede gösterilmez.",
                    "Leaves out courses with all their hours placed or whose students are busy then; teachers who are busy, unavailable or at their weekly limit; and classrooms that are taken then or don't suit the course (too small, wrong type, missing projector or equipment).",
                ));
                let hidden = [courses.hidden, teachers.hidden, classrooms.hidden];
                if hidden.iter().any(|n| *n > 0) {
                    let [c, te, r] = hidden;
                    ui.weak(pick(
                        format!("Gizlenen: {c} ders, {te} öğretim elemanı, {r} derslik."),
                        format!("Hidden: {c} course(s), {te} teacher(s), {r} classroom(s)."),
                    ));
                }
                if slot.is_none() {
                    ui.weak(t(
                        "(Geçerli bir saat aralığı girilince o saatte dolu olanlar da gizlenir.)",
                        "(Once a valid time is entered, what is busy then is hidden too.)",
                    ));
                }
            });
            // the chosen ones stay in their list even when they can't be used; say why
            for problem in [&courses.chosen_problem, &teachers.chosen_problem, &classrooms.chosen_problem]
                .into_iter()
                .flatten()
            {
                ui.colored_label(Color32::from_rgb(210, 60, 60), format!("▲ {problem}"));
            }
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

/// A drop-down list without the choices that can't be used
struct Usable {
    items: Items,
    /// How many were left out
    hidden: usize,
    /// Why the chosen one can't be used, if it can't
    chosen_problem: Option<String>,
}

/// Leaves out (when `hide`) the items `problem` has a reason against; the
/// chosen one always stays, so the form doesn't change under the user
fn usable(items: &Items, chosen: Option<u32>, hide: bool, problem: impl Fn(u32) -> Option<String>) -> Usable {
    let mut kept = Vec::with_capacity(items.len());
    let mut hidden = 0;
    let mut chosen_problem = None;
    for (id, text) in items {
        // with nothing to hide, only the chosen one needs its reason
        let why = if hide || Some(*id) == chosen { problem(*id) } else { None };
        if Some(*id) == chosen {
            chosen_problem = why;
            kept.push((*id, text.clone()));
        } else if hide && why.is_some() {
            hidden += 1;
        } else {
            kept.push((*id, text.clone()));
        }
    }
    Usable { items: kept, hidden, chosen_problem }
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

fn conflict_report(app: &App, ui: &mut Ui, conflicts: &[schedule_service::Conflict]) {
    let problems: Vec<&str> = conflicts.iter().map(|c| c.text.as_str()).collect();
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
            for problem in problems {
                ui.label(problem);
            }
        });
}

/// One column per day and one row per hour; each lesson sits in the hour it
/// starts. Every cell is a place a dragged lesson can be dropped.
fn week_view(
    ui: &mut Ui,
    store: &DataStore,
    entries: &[&ScheduleEntry],
    may_change: bool,
    clashing: &HashSet<u32>,
) -> Action {
    let days: Vec<Weekday> = Weekday::ALL
        .into_iter()
        .filter(|d| (*d as usize) < 5 || entries.iter().any(|e| e.day() == *d))
        .collect();
    let first = entries.iter().map(|e| e.start_time().hour()).min().unwrap_or(8).min(8);
    let last = entries
        .iter()
        .map(|e| e.end_time().hour() + u16::from(e.end_time().minute() > 0))
        .max()
        .unwrap_or(18)
        .max(18);

    // the lesson being dragged, if any
    let dragged = egui::DragAndDrop::payload::<Dragged>(ui.ctx()).and_then(|d| store.find_schedule_entry(d.0));
    if may_change {
        ui.weak(t(
            "Bir dersi başka bir gün ve saate sürükleyin: yeşil yerlere taşınabilir, kırmızı yerlere taşınamaz.",
            "Drag a lesson to another day and hour: green places are free for it, red ones are not.",
        ));
    }
    let width = ((ui.available_width() - 60.0) / days.len() as f32 - 6.0).max(110.0);
    let mut action = Action::Nothing;
    let mut note: Option<(bool, String)> = None;
    egui::Grid::new("week_grid").spacing([4.0, 4.0]).show(ui, |ui| {
        ui.label("");
        for day in &days {
            ui.vertical_centered(|ui| {
                ui.set_width(width);
                ui.label(RichText::new(day.tr()).size(16.0).strong());
            });
        }
        ui.end_row();
        for hour in first..last {
            ui.label(RichText::new(format!("{hour:02}:00")).weak());
            for &day in &days {
                // where the dragged lesson would go: this day and hour, its own minutes and length
                let target = dragged.and_then(|e| {
                    let start = Time::new(hour, e.start_time().minute())?;
                    Some((e, start, start.add_minutes(e.length_in_minutes())?))
                });
                let verdict = target.map(|(e, start, end)| {
                    schedule_service::check_move(store, e.id(), e.classroom_id(), day, start, end)
                });
                let fill = match &verdict {
                    Some(Ok(())) => Color32::from_rgba_unmultiplied(46, 160, 90, 40),
                    Some(Err(_)) => Color32::from_rgba_unmultiplied(210, 60, 60, 30),
                    None => ui.visuals().faint_bg_color,
                };
                let frame = egui::Frame::new().fill(fill).corner_radius(4.0).inner_margin(3.0);
                let (zone, dropped) = ui.dnd_drop_zone::<Dragged, Action>(frame, |ui| {
                    ui.set_width(width);
                    ui.set_min_height(28.0);
                    // a grid cell lays things out left to right; the cards go one under the other
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        let mut here: Vec<&&ScheduleEntry> = entries
                            .iter()
                            .filter(|e| e.day() == day && e.start_time().hour() == hour)
                            .collect();
                        here.sort_by_key(|e| (e.start_time(), e.id()));
                        let mut clicked = Action::Nothing;
                        for e in here {
                            let card = lesson_card(ui, store, e, may_change, clashing.contains(&e.id()));
                            if !matches!(card, Action::Nothing) {
                                clicked = card;
                            }
                        }
                        clicked
                    })
                    .inner
                });
                if !matches!(zone.inner, Action::Nothing) {
                    action = zone.inner;
                }
                if let (Some(verdict), Some((e, start, end))) = (&verdict, target)
                    && zone.response.contains_pointer()
                {
                    note = Some(match verdict {
                        Ok(()) => (true, format!("{} {}–{}", day.tr(), start, end)),
                        Err(problem) => (false, problem.clone()),
                    });
                    if dropped.is_some() {
                        let unchanged = e.day() == day && e.start_time() == start;
                        action = match verdict {
                            _ if unchanged => Action::Nothing,
                            Ok(()) => Action::Move(ChangeRequest::MoveEntry {
                                entry_id: e.id(),
                                classroom_id: e.classroom_id(),
                                day,
                                start,
                                end,
                            }),
                            Err(problem) => Action::Refused(problem.clone()),
                        };
                    }
                }
            }
            ui.end_row();
        }
    });

    // the verdict for the hovered slot, next to the pointer
    if let (Some((fits, text)), Some(pointer)) = (note, ui.ctx().pointer_latest_pos()) {
        egui::Area::new(egui::Id::unique("drag_note"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pointer + egui::vec2(18.0, 18.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(320.0);
                    if fits {
                        ui.colored_label(Color32::from_rgb(46, 150, 92), format!("✔ {text}"));
                    } else {
                        ui.colored_label(Color32::from_rgb(210, 60, 60), format!("✖ {text}"));
                    }
                });
            });
    }
    action
}

/// What its buttons ask for. The text part is what is dragged, so the
/// buttons stay plain buttons; a locked lesson can't be dragged.
fn lesson_card(ui: &mut Ui, store: &DataStore, e: &ScheduleEntry, may_change: bool, clashes: bool) -> Action {
    let color = widgets::color_for(e.course_id());
    let stroke = if clashes {
        Stroke::new(3.0, Color32::from_rgb(210, 60, 60))
    } else {
        Stroke::new(2.0, color)
    };
    let mut clicked = Action::Nothing;
    egui::Frame::group(ui.style()).stroke(stroke).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let time = format!("{}–{}", e.start_time(), e.end_time());
            if clashes {
                ui.label(RichText::new(format!("▲ {time}")).strong().color(Color32::from_rgb(210, 60, 60)))
                    .on_hover_text(t("Bu ders başka bir dersle çakışıyor; çakışma raporuna bakın.", "This lesson clashes with another; see the conflict report."));
            } else {
                ui.label(RichText::new(time).strong());
            }
            if may_change {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(action) = lesson_buttons(ui, e) {
                        clicked = action;
                    }
                });
            } else if e.is_locked() {
                ui.label("🔒").on_hover_text(t("Kilitli ders", "Locked lesson"));
            }
        });
        if may_change && !e.is_locked() {
            ui.dnd_drag_source(egui::Id::unique(("lesson", e.id())), Dragged(e.id()), |ui| card_text(ui, store, e, color))
                .response
                .on_hover_cursor(egui::CursorIcon::Grab)
                .on_hover_text(t("Taşımak için sürükleyin", "Drag to move"));
        } else {
            card_text(ui, store, e, color);
        }
    });
    clicked
}

/// "Delete" and the lock button of a lesson, right to left. A locked lesson
/// can't be deleted until it is unlocked.
fn lesson_buttons(ui: &mut Ui, e: &ScheduleEntry) -> Option<Action> {
    let locked = e.is_locked();
    let delete = ui
        .add_enabled(!locked, egui::Button::new(t("Sil", "Delete")).small())
        .on_hover_text(t("Bu dersi programdan sil", "Remove this lesson from the timetable"))
        .on_disabled_hover_text(t("Kilitli ders silinemez; önce kilidi açın.", "A locked lesson can't be deleted; unlock it first."));
    let lock = if locked {
        ui.small_button("🔒").on_hover_text(t(
            "Kilitli: taşınamaz, silinemez ve otomatik program ona dokunmaz. Kilidi açmak için tıklayın.",
            "Locked: it can't be moved or deleted, and the automatic timetable leaves it alone. Click to unlock.",
        ))
    } else {
        ui.small_button("🔓").on_hover_text(t(
            "Kilitle: ders yerinde kalır, taşınamaz ve silinemez; otomatik program onun etrafında çalışır.",
            "Lock: the lesson stays where it is, can't be moved or deleted, and the automatic timetable works around it.",
        ))
    };
    if delete.clicked() {
        Some(Action::Remove(e.id()))
    } else if lock.clicked() {
        Some(Action::Lock(e.id(), !locked))
    } else {
        None
    }
}

fn card_text(ui: &mut Ui, store: &DataStore, e: &ScheduleEntry, color: Color32) {
    let course = store.find_course(e.course_id());
    ui.vertical(|ui| {
        ui.label(RichText::new(course.map_or("?", |c| c.code())).color(color).strong());
        ui.label(course.map_or("?", |c| c.name()));
        ui.weak(store.find_teacher(e.teacher_id()).map_or("?", |t| t.full_name()));
        let room = store.find_classroom(e.classroom_id()).map_or("?", |c| c.code());
        let year = e.class_year();
        ui.weak(pick(format!("{room} · {year}. sınıf"), format!("{room} · year {year}")));
    });
}

/// The lessons as a table, 100 a page
fn list_view(
    ui: &mut Ui,
    store: &DataStore,
    entries: &[&ScheduleEntry],
    may_change: bool,
    clashing: &HashSet<u32>,
    view: &mut ListView,
) -> Action {
    let mut sorted = entries.to_vec();
    sorted.sort_by_key(|e| (e.day(), e.start_time(), e.id()));
    let shown = view.pager(ui, sorted.len(), sorted.len());
    let entries = &sorted[shown];
    let mut action = Action::Nothing;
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
            if clashing.contains(&e.id()) {
                ui.colored_label(Color32::from_rgb(210, 60, 60), format!("▲ {}", e.id()));
            } else {
                ui.label(e.id().to_string());
            }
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
            if may_change {
                ui.horizontal(|ui| {
                    if let Some(clicked) = lesson_buttons(ui, e) {
                        action = clicked;
                    }
                });
            } else if e.is_locked() {
                ui.label("🔒");
            }
            ui.end_row();
        }
    });
    action
}
