// Departments, teachers, courses and classrooms: a table of each with a
// "Delete" button per row, and a form to add a new one.

use eframe::egui::{self, DragValue, RichText, Ui};

use crate::gui::app::App;
use crate::gui::i18n::t;
use crate::gui::widgets::{self, Tr};
use crate::model::{Classroom, Course, Department, Equipment, Permission, RoomType, Teacher};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Departments,
    Teachers,
    Courses,
    Classrooms,
}

pub struct State {
    tab: Tab,
    // department form
    dept_code: String,
    dept_name: String,
    // teacher form
    teacher_name: String,
    teacher_dept: Option<u32>,
    teacher_hours: u32,
    // course form
    course_code: String,
    course_name: String,
    course_dept: Option<u32>,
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
            dept_code: String::new(),
            dept_name: String::new(),
            teacher_name: String::new(),
            teacher_dept: None,
            teacher_hours: 20,
            course_code: String::new(),
            course_name: String::new(),
            course_dept: None,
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
        ui.selectable_value(tab, Tab::Departments, format!("{} ({})", t("Bölümler", "Departments"), app.store.departments().len()));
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
        Tab::Departments => departments(app, ui, editable),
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

fn departments(app: &mut App, ui: &mut Ui, editable: bool) {
    if editable {
        let mut add = false;
        egui::CollapsingHeader::new(RichText::new(t("➕ Bölüm ekle", "➕ Add department")).strong()).default_open(true).show(ui, |ui| {
            let f = &mut app.records;
            ui.horizontal(|ui| {
                widgets::labeled_text(ui, t("Kod", "Code"), &mut f.dept_code, 80.0);
                widgets::labeled_text(ui, t("Ad", "Name"), &mut f.dept_name, 260.0);
                add = ui.button(t("Ekle", "Add")).clicked();
            });
        });
        if add {
            let id = app.store.next_department_id();
            let f = &app.records;
            let (code, name) = (f.dept_code.clone(), f.dept_name.clone());
            let result = Department::new(id, &code, &name).and_then(|d| app.store.add_department(d));
            if result.is_ok() {
                app.records.dept_code.clear();
                app.records.dept_name.clear();
            }
            app.report_logged(result, t("Bölüm eklendi.", "Department added."), &format!("added department [{id}] {code}"));
        }
        ui.separator();
    }

    let mut remove = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("departments").striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
            header(ui, &["#", t("Kod", "Code"), t("Ad", "Name"), ""]);
            for d in app.store.departments() {
                ui.label(d.id().to_string());
                ui.label(d.code());
                ui.label(d.name());
                if delete_button(ui, editable) {
                    remove = Some(d.id());
                }
                ui.end_row();
            }
        });
    });
    if let Some(id) = remove {
        let result = app.store.remove_department(id);
        app.report_logged(result, t("Bölüm silindi.", "Department deleted."), &format!("removed department [{id}]"));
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

    let mut remove = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("teachers").striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
            header(
                ui,
                &[
                    "#",
                    t("Ad soyad", "Full name"),
                    t("Bölüm", "Department"),
                    t("Azami saat", "Max hours"),
                    t("Programdaki saat", "Hours on timetable"),
                    "",
                ],
            );
            for t in app.store.teachers() {
                let minutes = crate::service::teacher_rules::assigned_minutes(app.store.schedule(), t.id());
                ui.label(t.id().to_string());
                ui.label(t.full_name());
                ui.label(app.store.find_department(t.department_id()).map_or("?", |d| d.code()));
                ui.label(t.max_weekly_hours().to_string());
                ui.label(widgets::hours_text(minutes));
                if delete_button(ui, editable) {
                    remove = Some(t.id());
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
                .map(|c| c.with_required_equipment(&f.course_equipment))
                .and_then(|c| app.store.add_course(c));
            if result.is_ok() {
                app.records.course_code.clear();
                app.records.course_name.clear();
            }
            app.report_logged(result, t("Ders eklendi.", "Course added."), &format!("added course [{id}] {code}"));
        }
        ui.separator();
    }

    let mut remove = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("courses").striped(true).spacing([18.0, 6.0]).show(ui, |ui| {
            header(
                ui,
                &[
                    "#",
                    t("Kod", "Code"),
                    t("Ad", "Name"),
                    t("Bölüm / sınıf", "Department / year"),
                    t("Öğrenci", "Students"),
                    t("Saat", "Hours"),
                    t("Derslik türü", "Room type"),
                    t("Projeksiyon", "Projector"),
                    t("Donanım", "Equipment"),
                    "",
                ],
            );
            for c in app.store.courses() {
                ui.label(c.id().to_string());
                ui.label(RichText::new(c.code()).color(widgets::color_for(c.id())).strong());
                ui.label(c.name());
                ui.label(format!(
                    "{} / {}",
                    app.store.find_department(c.department_id()).map_or("?", |d| d.code()),
                    c.class_year()
                ));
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
            for c in app.store.classrooms() {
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
