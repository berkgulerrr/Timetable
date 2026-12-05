// Faculties, departments, programs, teachers, courses and classrooms: a
// table of each with a "Delete" button per row, and a form to add a new one.
// Each table has a search box and shows 100 rows a page, so thousands of
// records stay quick to look through.

use eframe::egui::{self, DragValue, RichText, Ui};

use crate::gui::app::App;
use crate::gui::i18n::t;
use crate::gui::widgets::{self, ListView, Tr};
use crate::model::{Classroom, Course, Department, Equipment, Faculty, Permission, Program, RoomType, Teacher};
use crate::service::hierarchy;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    Faculties,
    #[default]
    Departments,
    Programs,
    Teachers,
    Courses,
    Classrooms,
}

pub struct State {
    tab: Tab,
    /// Search and page of each tab, in the order of `Tab`
    views: [ListView; 6],
    // faculty form
    fac_code: String,
    fac_name: String,
    // department form
    dept_code: String,
    dept_name: String,
    dept_faculty: Option<u32>,
    // program form
    prog_dept: Option<u32>,
    prog_code: String,
    prog_name: String,
    // teacher form
    teacher_name: String,
    teacher_dept: Option<u32>,
    teacher_hours: u32,
    // course form
    course_code: String,
    course_name: String,
    course_dept: Option<u32>,
    course_program: Option<u32>,
    course_year: u32,
    course_students: u32,
    course_hours: u32,
    course_room_type: RoomType,
    course_projector: bool,
    course_equipment: Vec<Equipment>,
    // classroom form
    room_code: String,
    room_building: String,
    room_floor: i32,
    room_capacity: u32,
    room_type: RoomType,
    room_projector: bool,
    room_equipment: Vec<Equipment>,
}

impl Default for State {
    fn default() -> State {
        State {
            tab: Tab::default(),
            views: Default::default(),
            fac_code: String::new(),
            fac_name: String::new(),
            dept_code: String::new(),
            dept_name: String::new(),
            dept_faculty: None,
            prog_dept: None,
            prog_code: String::new(),
            prog_name: String::new(),
            teacher_name: String::new(),
            teacher_dept: None,
            teacher_hours: 20,
            course_code: String::new(),
            course_name: String::new(),
            course_dept: None,
            course_program: None,
            course_year: 1,
            course_students: 30,
            course_hours: 3,
            course_room_type: RoomType::Classroom,
            course_projector: false,
            course_equipment: Vec::new(),
            room_code: String::new(),
            room_building: String::new(),
            room_floor: 1,
            room_capacity: 40,
            room_type: RoomType::Classroom,
            room_projector: true,
            room_equipment: Vec::new(),
        }
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    widgets::heading(ui, t("Kayıtlar", "Records"));
    ui.horizontal(|ui| {
        let tab = &mut app.records.tab;
        ui.selectable_value(tab, Tab::Faculties, format!("{} ({})", t("Fakülteler", "Faculties"), app.store.faculties().len()));
        ui.selectable_value(tab, Tab::Departments, format!("{} ({})", t("Bölümler", "Departments"), app.store.departments().len()));
        ui.selectable_value(tab, Tab::Programs, format!("{} ({})", t("Programlar", "Programs"), app.store.programs().len()));
        ui.selectable_value(tab, Tab::Teachers, format!("{} ({})", t("Öğretim elemanları", "Teachers"), app.store.teachers().len()));
        ui.selectable_value(tab, Tab::Courses, format!("{} ({})", t("Dersler", "Courses"), app.store.courses().len()));
        ui.selectable_value(tab, Tab::Classrooms, format!("{} ({})", t("Derslikler", "Classrooms"), app.store.classrooms().len()));
    });
    ui.separator();

    let editable = app.can(Permission::ManageRecords);
    if !editable {
        ui.weak(t("Görüntüleyici olarak kayıtları yalnızca görebilirsiniz.", "As a viewer you can only look at the records."));
    }
    match app.records.tab {
        Tab::Faculties => faculties(app, ui, editable),
        Tab::Departments => departments(app, ui, editable),
        Tab::Programs => programs(app, ui, editable),
        Tab::Teachers => teachers(app, ui, editable),
        Tab::Courses => courses(app, ui, editable),
        Tab::Classrooms => classrooms(app, ui, editable),
    }
}

/// The header row of a table
fn header(ui: &mut Ui, titles: &[&str]) {
    for title in titles {
        ui.label(RichText::new(*title).strong());
    }
    ui.end_row();
}

/// A "Sil" button in a table row; true when clicked
fn delete_button(ui: &mut Ui, editable: bool) -> bool {
    editable && ui.small_button(t("Sil", "Delete")).clicked()
}

/// "BLM", or "?" for a department that is gone
fn department_code(store: &crate::repository::DataStore, id: u32) -> &str {
    store.find_department(id).map_or("?", |d| d.code())
}

/// "—", the choice for "no faculty"
fn none_label() -> &'static str {
    "—"
}

/// The choice for a course of every program of its department
fn whole_department() -> &'static str {
    t("Tüm bölüm", "Whole department")
}

fn faculties(app: &mut App, ui: &mut Ui, editable: bool) {
    if editable {
        let mut add = false;
        egui::CollapsingHeader::new(RichText::new(t("➕ Fakülte ekle", "➕ Add faculty")).strong()).default_open(true).show(ui, |ui| {
            let f = &mut app.records;
            ui.horizontal(|ui| {
                widgets::labeled_text(ui, t("Kod", "Code"), &mut f.fac_code, 80.0);
                widgets::labeled_text(ui, t("Ad", "Name"), &mut f.fac_name, 260.0);
                add = ui.button(t("Ekle", "Add")).clicked();
            });
        });
        if add {
            let id = app.store.next_faculty_id();
            let f = &app.records;
            let (code, name) = (f.fac_code.clone(), f.fac_name.clone());
            let result = Faculty::new(id, &code, &name).and_then(|f| app.store.add_faculty(f));
            if result.is_ok() {
                app.records.fac_code.clear();
                app.records.fac_name.clear();
            }
            app.report_logged(result, t("Fakülte eklendi.", "Faculty added."), &format!("added faculty [{id}] {code}"));
        }
        ui.separator();
    }
    ui.weak(t(
        "Bölümleri fakültelere \"Bölümler\" sekmesinden yerleştirin.",
        "Place departments in faculties on the \"Departments\" tab.",
    ));

    let view = &mut app.records.views[Tab::Faculties as usize];
    view.search_box(ui, t("Kod veya ad", "Code or name"));
    let query = view.query();
    let rows: Vec<&Faculty> = app.store.faculties().iter().filter(|f| query.matches(&[f.code(), f.name()])).collect();
    let shown = view.pager(ui, rows.len(), app.store.faculties().len());
    let mut remove = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("faculties").striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
            header(ui, &["#", t("Kod", "Code"), t("Ad", "Name"), t("Bölümler", "Departments"), ""]);
            for f in &rows[shown] {
                let departments: Vec<&str> = app
                    .store
                    .departments()
                    .iter()
                    .filter(|d| d.faculty_id() == Some(f.id()))
                    .map(|d| d.code())
                    .collect();
                ui.label(f.id().to_string());
                ui.label(RichText::new(f.code()).strong());
                ui.label(f.name());
                ui.label(if departments.is_empty() { "-".to_string() } else { departments.join(", ") });
                if delete_button(ui, editable) {
                    remove = Some(f.id());
                }
                ui.end_row();
            }
        });
    });
    if let Some(id) = remove {
        let result = app.store.remove_faculty(id);
        app.report_logged(result, t("Fakülte silindi.", "Faculty deleted."), &format!("removed faculty [{id}]"));
    }
}

fn departments(app: &mut App, ui: &mut Ui, editable: bool) {
    let faculties = widgets::faculties(&app.store);
    if editable {
        let mut add = false;
        egui::CollapsingHeader::new(RichText::new(t("➕ Bölüm ekle", "➕ Add department")).strong()).default_open(true).show(ui, |ui| {
            let f = &mut app.records;
            ui.horizontal(|ui| {
                widgets::labeled_text(ui, t("Kod", "Code"), &mut f.dept_code, 80.0);
                widgets::labeled_text(ui, t("Ad", "Name"), &mut f.dept_name, 260.0);
                ui.label(t("Fakülte", "Faculty"));
                widgets::id_combo(ui, "d_fac", &mut f.dept_faculty, &faculties, Some(none_label()));
                add = ui.button(t("Ekle", "Add")).clicked();
            });
        });
        if add {
            let id = app.store.next_department_id();
            let f = &app.records;
            let (code, name, faculty) = (f.dept_code.clone(), f.dept_name.clone(), f.dept_faculty);
            let result = Department::new(id, &code, &name).and_then(|d| app.store.add_department(d.in_faculty(faculty)));
            if result.is_ok() {
                app.records.dept_code.clear();
                app.records.dept_name.clear();
            }
            app.report_logged(result, t("Bölüm eklendi.", "Department added."), &format!("added department [{id}] {code}"));
        }
        ui.separator();
    }

    let view = &mut app.records.views[Tab::Departments as usize];
    view.search_box(ui, t("Kod, ad veya fakülte", "Code, name or faculty"));
    let query = view.query();
    let rows: Vec<&Department> = app
        .store
        .departments()
        .iter()
        .filter(|d| query.matches(&[d.code(), d.name(), &widgets::faculty_code(&app.store, d.faculty_id())]))
        .collect();
    let shown = view.pager(ui, rows.len(), app.store.departments().len());
    let mut remove = None;
    let mut move_to = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("departments").striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
            header(ui, &["#", t("Kod", "Code"), t("Ad", "Name"), t("Fakülte", "Faculty"), t("Programlar", "Programs"), ""]);
            for d in &rows[shown] {
                ui.label(d.id().to_string());
                ui.label(d.code());
                ui.label(d.name());
                if editable && !faculties.is_empty() {
                    let mut chosen = d.faculty_id();
                    widgets::id_combo(ui, &format!("d_fac_{}", d.id()), &mut chosen, &faculties, Some(none_label()));
                    if chosen != d.faculty_id() {
                        move_to = Some((d.id(), chosen));
                    }
                } else {
                    ui.label(widgets::faculty_code(&app.store, d.faculty_id()));
                }
                let programs: Vec<&str> = app.store.programs_of(d.id()).iter().map(|p| p.code()).collect();
                ui.label(if programs.is_empty() { "-".to_string() } else { programs.join(", ") });
                if delete_button(ui, editable) {
                    remove = Some(d.id());
                }
                ui.end_row();
            }
        });
    });
    if let Some((id, faculty)) = move_to {
        let result = app.store.set_department_faculty(id, faculty);
        let code = widgets::faculty_code(&app.store, faculty);
        app.report_logged(
            result,
            t("Bölümün fakültesi değişti.", "The department's faculty changed."),
            &format!("moved department [{id}] to faculty {code}"),
        );
    }
    if let Some(id) = remove {
        let result = app.store.remove_department(id);
        app.report_logged(result, t("Bölüm silindi.", "Department deleted."), &format!("removed department [{id}]"));
    }
}

fn programs(app: &mut App, ui: &mut Ui, editable: bool) {
    if editable {
        let departments = widgets::departments(&app.store);
        let mut add = false;
        egui::CollapsingHeader::new(RichText::new(t("➕ Program ekle", "➕ Add program")).strong()).default_open(true).show(ui, |ui| {
            let f = &mut app.records;
            ui.horizontal_wrapped(|ui| {
                ui.label(t("Bölüm", "Department"));
                widgets::id_combo(ui, "p_dept", &mut f.prog_dept, &departments, None);
                widgets::labeled_text(ui, t("Kod", "Code"), &mut f.prog_code, 80.0);
                widgets::labeled_text(ui, t("Ad", "Name"), &mut f.prog_name, 240.0);
                add = ui.button(t("Ekle", "Add")).clicked();
            });
        });
        if add {
            let id = app.store.next_program_id();
            let f = &app.records;
            let code = f.prog_code.clone();
            let result = f
                .prog_dept
                .ok_or_else(|| t("Bir bölüm seçin.", "Choose a department.").to_string())
                .and_then(|dept| Program::new(id, dept, &f.prog_code, &f.prog_name))
                .and_then(|p| app.store.add_program(p));
            if result.is_ok() {
                app.records.prog_code.clear();
                app.records.prog_name.clear();
            }
            app.report_logged(result, t("Program eklendi.", "Program added."), &format!("added program [{id}] {code}"));
        }
        ui.separator();
    }
    ui.weak(t(
        "Bir programa ait dersin öğrencileri ayrı bir gruptur: aynı bölüm ve sınıftaki başka bir programın dersiyle aynı saatte olabilir. Programı olmayan bir ders bölümün tüm programları içindir.",
        "The students of a course in a program are a group of their own: it may be at the same time as a course of another program of the same department and year. A course without a program is for every program of the department.",
    ));

    let view = &mut app.records.views[Tab::Programs as usize];
    view.search_box(ui, t("Kod, ad veya bölüm", "Code, name or department"));
    let query = view.query();
    let rows: Vec<&Program> = app
        .store
        .programs()
        .iter()
        .filter(|p| query.matches(&[p.code(), p.name(), department_code(&app.store, p.department_id())]))
        .collect();
    let shown = view.pager(ui, rows.len(), app.store.programs().len());
    let mut remove = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("programs").striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
            header(ui, &["#", t("Kod", "Code"), t("Ad", "Name"), t("Bölüm", "Department"), t("Dersler", "Courses"), ""]);
            for p in &rows[shown] {
                let courses = app.store.courses().iter().filter(|c| c.program_id() == Some(p.id())).count();
                ui.label(p.id().to_string());
                ui.label(RichText::new(p.code()).strong());
                ui.label(p.name());
                ui.label(app.store.find_department(p.department_id()).map_or("?", |d| d.code()));
                ui.label(courses.to_string());
                if delete_button(ui, editable) {
                    remove = Some(p.id());
                }
                ui.end_row();
            }
        });
    });
    if let Some(id) = remove {
        let result = app.store.remove_program(id);
        app.report_logged(result, t("Program silindi.", "Program deleted."), &format!("removed program [{id}]"));
    }
}

fn teachers(app: &mut App, ui: &mut Ui, editable: bool) {
    if editable {
        let departments = widgets::departments(&app.store);
        let mut add = false;
        egui::CollapsingHeader::new(RichText::new(t("➕ Öğretim elemanı ekle", "➕ Add teacher")).strong()).default_open(true).show(ui, |ui| {
            let f = &mut app.records;
            ui.horizontal_wrapped(|ui| {
                widgets::labeled_text(ui, t("Ad soyad", "Full name"), &mut f.teacher_name, 200.0);
                ui.label(t("Bölüm", "Department"));
                widgets::id_combo(ui, "t_dept", &mut f.teacher_dept, &departments, None);
                ui.label(t("Haftalık azami saat", "Max weekly hours"));
                ui.add(DragValue::new(&mut f.teacher_hours).range(Teacher::MIN_WEEKLY_HOURS..=Teacher::MAX_WEEKLY_HOURS));
                add = ui.button(t("Ekle", "Add")).clicked();
            });
        });
        if add {
            let id = app.store.next_teacher_id();
            let f = &app.records;
            let name = f.teacher_name.clone();
            let result = f
                .teacher_dept
                .ok_or_else(|| t("Bir bölüm seçin.", "Choose a department.").to_string())
                .and_then(|dept| Teacher::new(id, dept, &name, f.teacher_hours))
                .and_then(|t| app.store.add_teacher(t));
            if result.is_ok() {
                app.records.teacher_name.clear();
            }
            app.report_logged(result, t("Öğretim elemanı eklendi.", "Teacher added."), &format!("added teacher [{id}] {name}"));
        }
        ui.separator();
    }

    let view = &mut app.records.views[Tab::Teachers as usize];
    view.search_box(ui, t("Ad veya bölüm", "Name or department"));
    let query = view.query();
    let rows: Vec<&Teacher> = app
        .store
        .teachers()
        .iter()
        .filter(|t| query.matches(&[t.full_name(), department_code(&app.store, t.department_id())]))
        .collect();
    let shown = view.pager(ui, rows.len(), app.store.teachers().len());
    let mut remove = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("teachers").striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
            header(
                ui,
                &[
                    "#",
                    t("Ad soyad", "Full name"),
                    t("Bölüm", "Department"),
                    t("Fakülte", "Faculty"),
                    t("Azami saat", "Max hours"),
                    t("Programdaki saat", "Hours on timetable"),
                    t("Diğer fakültelerde", "Also teaches in"),
                    "",
                ],
            );
            for teacher in &rows[shown] {
                let id = teacher.id();
                let minutes: u32 = app.store.lessons_of_teacher(id).map(|e| e.length_in_minutes()).sum();
                let elsewhere: Vec<String> = hierarchy::other_faculties(&app.store, id)
                    .into_iter()
                    .map(|f| widgets::faculty_code(&app.store, Some(f)))
                    .collect();
                ui.label(id.to_string());
                ui.label(teacher.full_name());
                ui.label(app.store.find_department(teacher.department_id()).map_or("?", |d| d.code()));
                ui.label(widgets::faculty_code(&app.store, hierarchy::home_faculty(&app.store, id)));
                ui.label(teacher.max_weekly_hours().to_string());
                ui.label(widgets::hours_text(minutes)).on_hover_text(faculty_split(app, id));
                ui.label(if elsewhere.is_empty() { "-".to_string() } else { elsewhere.join(", ") });
                if delete_button(ui, editable) {
                    remove = Some(id);
                }
                ui.end_row();
            }
        });
    });
    if let Some(id) = remove {
        let result = app.store.remove_teacher(id);
        app.report_logged(result, t("Öğretim elemanı silindi.", "Teacher deleted."), &format!("removed teacher [{id}]"));
    }
}

/// The teacher's hours per faculty, for the tooltip: "MUH 4s 0dk, FEN 2s 0dk"
fn faculty_split(app: &App, teacher_id: u32) -> String {
    let parts: Vec<String> = hierarchy::minutes_by_faculty(&app.store, teacher_id)
        .into_iter()
        .map(|(faculty, minutes)| format!("{} {}", widgets::faculty_code(&app.store, faculty), widgets::hours_text(minutes)))
        .collect();
    if parts.is_empty() {
        t("Programda dersi yok.", "No lessons on the timetable.").to_string()
    } else {
        parts.join(", ")
    }
}

fn courses(app: &mut App, ui: &mut Ui, editable: bool) {
    if editable {
        let departments = widgets::departments(&app.store);
        let mut add = false;
        egui::CollapsingHeader::new(RichText::new(t("➕ Ders ekle", "➕ Add course")).strong()).default_open(true).show(ui, |ui| {
            let f = &mut app.records;
            ui.horizontal_wrapped(|ui| {
                widgets::labeled_text(ui, t("Kod", "Code"), &mut f.course_code, 80.0);
                widgets::labeled_text(ui, t("Ad", "Name"), &mut f.course_name, 220.0);
                ui.label(t("Bölüm", "Department"));
                widgets::id_combo(ui, "c_dept", &mut f.course_dept, &departments, None);
                // only the programs of the chosen department
                let programs = f.course_dept.map(|d| widgets::programs_of(&app.store, d)).unwrap_or_default();
                if f.course_program.is_some_and(|p| !programs.iter().any(|(id, _)| *id == p)) {
                    f.course_program = None;
                }
                if !programs.is_empty() {
                    ui.label(t("Program", "Program"));
                    widgets::id_combo(ui, "c_prog", &mut f.course_program, &programs, Some(whole_department()));
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(t("Sınıf", "Year"));
                ui.add(DragValue::new(&mut f.course_year).range(Course::MIN_CLASS_YEAR..=Course::MAX_CLASS_YEAR));
                ui.label(t("Öğrenci sayısı", "Students"));
                ui.add(DragValue::new(&mut f.course_students).range(Course::MIN_STUDENT_COUNT..=Course::MAX_STUDENT_COUNT));
                ui.label(t("Haftalık saat", "Weekly hours"));
                ui.add(DragValue::new(&mut f.course_hours).range(Course::MIN_WEEKLY_HOURS..=Course::MAX_WEEKLY_HOURS));
                ui.label(t("Derslik türü", "Room type"));
                widgets::room_type_combo(ui, "c_type", &mut f.course_room_type);
                ui.checkbox(&mut f.course_projector, t("Projeksiyon gerekli", "Needs a projector"));
            });
            ui.horizontal(|ui| {
                ui.label(t("Gerekli donanım:", "Required equipment:"));
                widgets::equipment_boxes(ui, &mut f.course_equipment);
            });
            add = ui.button(t("Ekle", "Add")).clicked();
        });
        if add {
            let id = app.store.next_course_id();
            let f = &app.records;
            let code = f.course_code.clone();
            let result = f
                .course_dept
                .ok_or_else(|| t("Bir bölüm seçin.", "Choose a department.").to_string())
                .and_then(|dept| {
                    Course::new(
                        id,
                        &f.course_code,
                        &f.course_name,
                        dept,
                        f.course_year,
                        f.course_students,
                        f.course_hours,
                        f.course_room_type,
                        f.course_projector,
                    )
                })
                .map(|c| c.with_required_equipment(&f.course_equipment).in_program(f.course_program))
                .and_then(|c| app.store.add_course(c));
            if result.is_ok() {
                app.records.course_code.clear();
                app.records.course_name.clear();
            }
            app.report_logged(result, t("Ders eklendi.", "Course added."), &format!("added course [{id}] {code}"));
        }
        ui.separator();
    }

    let view = &mut app.records.views[Tab::Courses as usize];
    view.search_box(ui, t("Kod, ad, bölüm veya program", "Code, name, department or program"));
    let query = view.query();
    let rows: Vec<&Course> = app
        .store
        .courses()
        .iter()
        .filter(|c| {
            let program = c.program_id().and_then(|p| app.store.find_program(p)).map_or("", |p| p.code());
            query.matches(&[c.code(), c.name(), department_code(&app.store, c.department_id()), program])
        })
        .collect();
    let shown = view.pager(ui, rows.len(), app.store.courses().len());
    let mut remove = None;
    let mut move_to = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("courses").striped(true).spacing([18.0, 6.0]).show(ui, |ui| {
            header(
                ui,
                &[
                    "#",
                    t("Kod", "Code"),
                    t("Ad", "Name"),
                    t("Bölüm / sınıf", "Department / year"),
                    t("Program", "Program"),
                    t("Öğrenci", "Students"),
                    t("Saat", "Hours"),
                    t("Derslik türü", "Room type"),
                    t("Projeksiyon", "Projector"),
                    t("Donanım", "Equipment"),
                    "",
                ],
            );
            for c in &rows[shown] {
                ui.label(c.id().to_string());
                ui.label(RichText::new(c.code()).color(widgets::color_for(c.id())).strong());
                ui.label(c.name());
                ui.label(format!(
                    "{} / {}",
                    app.store.find_department(c.department_id()).map_or("?", |d| d.code()),
                    c.class_year()
                ));
                let programs = widgets::programs_of(&app.store, c.department_id());
                if editable && !programs.is_empty() {
                    let mut chosen = c.program_id();
                    widgets::id_combo(ui, &format!("c_prog_{}", c.id()), &mut chosen, &programs, Some(whole_department()));
                    if chosen != c.program_id() {
                        move_to = Some((c.id(), chosen));
                    }
                } else {
                    ui.label(c.program_id().and_then(|p| app.store.find_program(p)).map_or("-", |p| p.code()));
                }
                ui.label(c.student_count().to_string());
                ui.label(c.weekly_hours().to_string());
                ui.label(c.required_room_type().tr());
                ui.label(if c.projector_required() { t("gerekli", "needed") } else { "-" });
                ui.label(widgets::equipment_text(c.required_equipment()));
                if delete_button(ui, editable) {
                    remove = Some(c.id());
                }
                ui.end_row();
            }
        });
    });
    if let Some((id, program)) = move_to {
        let result = app.store.set_course_program(id, program);
        let code = program.and_then(|p| app.store.find_program(p)).map_or("-", |p| p.code()).to_string();
        app.report_logged(
            result,
            t("Dersin programı değişti.", "The course's program changed."),
            &format!("moved course [{id}] to program {code}"),
        );
    }
    if let Some(id) = remove {
        let result = app.store.remove_course(id);
        app.report_logged(result, t("Ders silindi.", "Course deleted."), &format!("removed course [{id}]"));
    }
}

fn classrooms(app: &mut App, ui: &mut Ui, editable: bool) {
    if editable {
        let mut add = false;
        egui::CollapsingHeader::new(RichText::new(t("➕ Derslik ekle", "➕ Add classroom")).strong()).default_open(true).show(ui, |ui| {
            let f = &mut app.records;
            ui.horizontal_wrapped(|ui| {
                widgets::labeled_text(ui, t("Kod", "Code"), &mut f.room_code, 80.0);
                widgets::labeled_text(ui, t("Bina", "Building"), &mut f.room_building, 140.0);
                ui.label(t("Kat", "Floor"));
                ui.add(DragValue::new(&mut f.room_floor).range(Classroom::MIN_FLOOR..=Classroom::MAX_FLOOR));
                ui.label(t("Kapasite", "Capacity"));
                ui.add(DragValue::new(&mut f.room_capacity).range(Classroom::MIN_CAPACITY..=Classroom::MAX_CAPACITY));
                ui.label(t("Tür", "Type"));
                widgets::room_type_combo(ui, "r_type", &mut f.room_type);
                ui.checkbox(&mut f.room_projector, t("Projeksiyon var", "Has a projector"));
            });
            ui.horizontal(|ui| {
                ui.label(t("Donanım:", "Equipment:"));
                widgets::equipment_boxes(ui, &mut f.room_equipment);
            });
            add = ui.button(t("Ekle", "Add")).clicked();
        });
        if add {
            let id = app.store.next_classroom_id();
            let f = &app.records;
            let code = f.room_code.clone();
            let result = Classroom::new(
                id,
                &f.room_code,
                &f.room_building,
                f.room_floor,
                f.room_capacity,
                f.room_type,
                f.room_projector,
            )
            .map(|c| c.with_equipment(&f.room_equipment))
            .and_then(|c| app.store.add_classroom(c));
            if result.is_ok() {
                app.records.room_code.clear();
            }
            app.report_logged(result, t("Derslik eklendi.", "Classroom added."), &format!("added classroom [{id}] {code}"));
        }
        ui.separator();
    }

    let view = &mut app.records.views[Tab::Classrooms as usize];
    view.search_box(ui, t("Kod, bina veya tür", "Code, building or type"));
    let query = view.query();
    let rows: Vec<&Classroom> = app
        .store
        .classrooms()
        .iter()
        .filter(|c| query.matches(&[c.code(), c.building_name(), c.room_type().tr()]))
        .collect();
    let shown = view.pager(ui, rows.len(), app.store.classrooms().len());
    let mut remove = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("classrooms").striped(true).spacing([18.0, 6.0]).show(ui, |ui| {
            header(
                ui,
                &[
                    "#",
                    t("Kod", "Code"),
                    t("Bina", "Building"),
                    t("Kat", "Floor"),
                    t("Kapasite", "Capacity"),
                    t("Tür", "Type"),
                    t("Projeksiyon", "Projector"),
                    t("Donanım", "Equipment"),
                    "",
                ],
            );
            for c in &rows[shown] {
                ui.label(c.id().to_string());
                ui.label(RichText::new(c.code()).strong());
                ui.label(c.building_name());
                ui.label(c.floor().to_string());
                ui.label(c.capacity().to_string());
                ui.label(c.room_type().tr());
                ui.label(if c.has_projector() { t("var", "yes") } else { t("yok", "no") });
                ui.label(widgets::equipment_text(c.equipment()));
                if delete_button(ui, editable) {
                    remove = Some(c.id());
                }
                ui.end_row();
            }
        });
    });
    if let Some(id) = remove {
        let result = app.store.remove_classroom(id);
        app.report_logged(result, t("Derslik silindi.", "Classroom deleted."), &format!("removed classroom [{id}]"));
    }
}
