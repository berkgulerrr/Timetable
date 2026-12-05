// The console app's main menu.
// This file only shows menus and prints answers. Every rule lives in the
// service modules, so nothing here decides whether a lesson is allowed.
//
// There is no global state: `run` owns the store and lends it to each function: `&store` to
// read it, `&mut store` to change it.
//
// A user logs in first, every menu item checks the user's role, and every
// change is written to the change history. Menu items 9-18 live in
// feature_menus.rs.

use std::fmt::Display;

use super::feature_menus;
use crate::app::sample_data;
use crate::model::{
    ChangeRequest, Classroom, Course, Department, Permission, ScheduleEntry, Teacher, User, password,
};
use crate::repository::DataStore;
use crate::service::auth::{self, Login};
use crate::service::schedule_service;
use crate::service::workflow::{self, Outcome};
use crate::util::{
    read_day, read_equipment_list, read_new_password, read_number, read_number_in, read_optional_day,
    read_optional_number, read_password, read_room_type, read_text, read_time, read_yes_no,
};

const LINE: &str = "----------------------------------------------------------------";

/// Runs the console app until the user chooses "exit"
pub fn run() {
    println!("=== KOD KAMPI DERS PROGRAMI ===");
    println!("(Konsol surumu artik guncellenmiyor; yeni ozellikler timetable-gui.exe icinde.)");
    println!("(The console version is frozen; new features are in timetable-gui.exe.)");
    let mut store = DataStore::new();
    sample_data::load(&mut store);
    let mut user = login(&mut store);

    loop {
        print_main_menu(&user);
        match read_number_in("Choice:", 0u32, 18) {
            1 => department_menu(&mut store, &user),
            2 => teacher_menu(&mut store, &user),
            3 => course_menu(&mut store, &user),
            4 => classroom_menu(&mut store, &user),
            5 => add_schedule_entry(&mut store, &user),
            6 => remove_schedule_entry(&mut store, &user),
            7 => list_schedule(&store),
            8 => conflict_report(&store),
            9 => feature_menus::availability_menu(&mut store, &user),
            10 => feature_menus::auto_schedule(&mut store, &user),
            11 => feature_menus::approval_menu(&mut store, &user),
            12 => feature_menus::show_history(&store),
            13 => {
                // loading replaces every record, the users and their passwords
                // included, so the user logs in again against the loaded data
                if feature_menus::save_load_menu(&mut store, &user) {
                    println!("Log in with a user of the loaded data.");
                    user = login(&mut store);
                }
            }
            14 => feature_menus::export_menu(&store),
            15 => feature_menus::user_menu(&mut store, &user),
            16 => user = login(&mut store),
            17 => feature_menus::hierarchy_menu(&mut store, &user),
            18 => feature_menus::import_menu(&mut store, &user),
            // `match` must cover every value. 0 is "exit", and `_` covers the
            // rest, which read_number_in already made impossible.
            _ => {
                println!("Exiting...");
                break;
            }
        }
    }
}

/// Asks for a username and password until they are right. A user without a
/// password yet chooses one first.
fn login(store: &mut DataStore) -> User {
    println!();
    println!("--- GIRIS ---");
    loop {
        let name = read_text("Username:");
        let password = read_password("Password:");
        match auth::login(store, &name, &password) {
            Login::Success(user) => {
                println!("Welcome, {user}.");
                return user;
            }
            Login::FirstLogin(user) => {
                println!("{} has no password yet. Choose one (at least {} characters).", user.username(), password::MIN_LENGTH);
                let new = read_new_password("New password:");
                match auth::first_password(store, user.username(), &new) {
                    Ok(user) => {
                        println!("Password saved. Welcome, {user}.");
                        return user;
                    }
                    Err(problem) => println!("Error: {problem}"),
                }
            }
            Login::Failed => println!("{}", auth::LOGIN_FAILED),
        }
    }
}

fn print_main_menu(user: &User) {
    println!();
    println!("--- ANA MENU ({user}) ---");
    println!("[1] Bolum islemleri");
    println!("[2] Ogretim elemani islemleri");
    println!("[3] Ders islemleri");
    println!("[4] Derslik islemleri");
    println!("[5] Ders programina kayit ekle");
    println!("[6] Ders programindan kayit sil");
    println!("[7] Ders programini listele/filtrele");
    println!("[8] Cakisma raporunu goster");
    println!("[9] Ogretim elemani uygunluk saatleri");
    println!("[10] Otomatik program olustur");
    println!("[11] Onay bekleyen degisiklikler");
    println!("[12] Degisiklik gecmisi");
    println!("[13] Kaydet / Yukle");
    println!("[14] Disa aktar (Excel / PDF)");
    println!("[15] Kullanici islemleri");
    println!("[16] Kullanici degistir");
    println!("[17] Fakulte ve program islemleri");
    println!("[18] Toplu ice aktarma (CSV)");
    println!("[0] Cikis");
}

/// Prints the add/find/remove/list menu that all four record types share
fn record_menu(title: &str) -> u32 {
    println!();
    println!("--- {title} ---");
    println!("[1] Ekle   [2] Bul   [3] Sil   [4] Listele   [0] Geri");
    read_number_in("Choice:", 0, 4)
}

/// Prints the success line, or the problem the service reported
pub(super) fn report(result: Result<(), String>, success_message: &str) {
    match result {
        Ok(()) => println!("{success_message}"),
        Err(problem) => println!("Error: {problem}"),
    }
}

/// Like `report`, and on success also writes `action` to the change history
pub(super) fn report_logged(
    store: &mut DataStore,
    user: &User,
    result: Result<(), String>,
    success_message: &str,
    action: &str,
) {
    if result.is_ok() {
        store.log(user.username(), action);
    }
    report(result, success_message);
}

/// True when the user may do it; otherwise prints why not
pub(super) fn allowed(user: &User, permission: Permission) -> bool {
    match user.require(permission) {
        Ok(()) => true,
        Err(problem) => {
            println!("Error: {problem}");
            false
        }
    }
}

// ------------------------------------------------------------------ records

fn department_menu(store: &mut DataStore, user: &User) {
    loop {
        match record_menu("BOLUM ISLEMLERI") {
            1 if allowed(user, Permission::ManageRecords) => add_department(store, user),
            2 => println!(
                "{}",
                or_not_found(store.find_department(read_number("Department id:")))
            ),
            3 if allowed(user, Permission::ManageRecords) => {
                let id: u32 = read_number("Department id:");
                let result = store.remove_department(id);
                report_logged(store, user, result, "Department removed.", &format!("removed department [{id}]"));
            }
            4 => print_all(store.departments(), "No departments found."),
            1 | 3 => {} // not allowed, `allowed` already said why
            _ => break,
        }
    }
}

fn add_department(store: &mut DataStore, user: &User) {
    let id = store.next_department_id();
    println!("Assigned id: {id}");
    let code = read_text("Department code:");
    let name = read_text("Department name:");
    // `and_then` runs the add only if `new` gave Ok, otherwise it passes the Err straight through.
    let result = Department::new(id, &code, &name).and_then(|d| store.add_department(d));
    report_logged(store, user, result, "Department added.", &format!("added department [{id}] {code}"));
}

fn teacher_menu(store: &mut DataStore, user: &User) {
    loop {
        match record_menu("OGRETIM ELEMANI ISLEMLERI") {
            1 if allowed(user, Permission::ManageRecords) => add_teacher(store, user),
            2 => println!(
                "{}",
                or_not_found(store.find_teacher(read_number("Teacher id:")))
            ),
            3 if allowed(user, Permission::ManageRecords) => {
                let id: u32 = read_number("Teacher id:");
                let result = store.remove_teacher(id);
                report_logged(store, user, result, "Teacher removed.", &format!("removed teacher [{id}]"));
            }
            4 => print_all(store.teachers(), "No teachers found."),
            1 | 3 => {}
            _ => break,
        }
    }
}

fn add_teacher(store: &mut DataStore, user: &User) {
    let id = store.next_teacher_id();
    println!("Assigned id: {id}");
    let name = read_text("Teacher name:");
    print_all(store.departments(), "No departments found.");
    let department_id = read_number("Department id:");
    let hours = read_number_in(
        "Max weekly hours",
        Teacher::MIN_WEEKLY_HOURS,
        Teacher::MAX_WEEKLY_HOURS,
    );
    let result = Teacher::new(id, department_id, &name, hours).and_then(|t| store.add_teacher(t));
    report_logged(store, user, result, "Teacher added.", &format!("added teacher [{id}] {name}"));
}

fn course_menu(store: &mut DataStore, user: &User) {
    loop {
        match record_menu("DERS ISLEMLERI") {
            1 if allowed(user, Permission::ManageRecords) => add_course(store, user),
            2 => println!(
                "{}",
                or_not_found(store.find_course(read_number("Course id:")))
            ),
            3 if allowed(user, Permission::ManageRecords) => {
                let id: u32 = read_number("Course id:");
                let result = store.remove_course(id);
                report_logged(store, user, result, "Course removed.", &format!("removed course [{id}]"));
            }
            4 => print_all(store.courses(), "No courses found."),
            1 | 3 => {}
            _ => break,
        }
    }
}

fn add_course(store: &mut DataStore, user: &User) {
    let id = store.next_course_id();
    println!("Assigned id: {id}");
    let code = read_text("Course code:");
    let name = read_text("Course name:");
    print_all(store.departments(), "No departments found.");
    let department_id = read_number("Department id:");
    let class_year = read_number_in("Class year", Course::MIN_CLASS_YEAR, Course::MAX_CLASS_YEAR);
    let student_count = read_number_in(
        "Student count",
        Course::MIN_STUDENT_COUNT,
        Course::MAX_STUDENT_COUNT,
    );
    let weekly_hours = read_number_in(
        "Weekly hours",
        Course::MIN_WEEKLY_HOURS,
        Course::MAX_WEEKLY_HOURS,
    );
    let room_type = read_room_type("Required room type:");
    let projector = read_yes_no("Projector required?");
    let equipment = read_equipment_list("Other required equipment:");

    let result = Course::new(
        id,
        &code,
        &name,
        department_id,
        class_year,
        student_count,
        weekly_hours,
        room_type,
        projector,
    )
    .and_then(|c| store.add_course(c.with_required_equipment(&equipment)));
    report_logged(store, user, result, "Course added.", &format!("added course [{id}] {code}"));
}

fn classroom_menu(store: &mut DataStore, user: &User) {
    loop {
        match record_menu("DERSLIK ISLEMLERI") {
            1 if allowed(user, Permission::ManageRecords) => add_classroom(store, user),
            2 => println!(
                "{}",
                or_not_found(store.find_classroom(read_number("Classroom id:")))
            ),
            3 if allowed(user, Permission::ManageRecords) => {
                let id: u32 = read_number("Classroom id:");
                let result = store.remove_classroom(id);
                report_logged(store, user, result, "Classroom removed.", &format!("removed classroom [{id}]"));
            }
            4 => print_all(store.classrooms(), "No classrooms found."),
            1 | 3 => {}
            _ => break,
        }
    }
}

fn add_classroom(store: &mut DataStore, user: &User) {
    let id = store.next_classroom_id();
    println!("Assigned id: {id}");
    let code = read_text("Classroom code:");
    let building = read_text("Building name:");
    let floor = read_number_in("Floor", Classroom::MIN_FLOOR, Classroom::MAX_FLOOR);
    let capacity = read_number_in("Capacity", Classroom::MIN_CAPACITY, Classroom::MAX_CAPACITY);
    let room_type = read_room_type("Room type:");
    let projector = read_yes_no("Has a projector?");
    let equipment = read_equipment_list("Other equipment:");

    let result = Classroom::new(id, &code, &building, floor, capacity, room_type, projector)
        .and_then(|c| store.add_classroom(c.with_equipment(&equipment)));
    report_logged(store, user, result, "Classroom added.", &format!("added classroom [{id}] {code}"));
}

// ---------------------------------------------------------------- timetable

/// A viewer can't change the timetable at all, so say so before asking for input
fn may_change_schedule(user: &User) -> bool {
    if user.can(Permission::ChangeScheduleDirectly) {
        return true;
    }
    allowed(user, Permission::RequestScheduleChange)
}

/// Sends a timetable change through the approval workflow and prints what happened
fn submit(store: &mut DataStore, user: &User, request: ChangeRequest, done_message: &str) {
    match workflow::request_change(store, user, request) {
        Ok(Outcome::Applied) => println!("{done_message}"),
        Ok(Outcome::Pending(id)) => {
            println!("The change passed every check and waits for an admin's approval as [{id}].")
        }
        Err(problem) => println!("Error: {problem}"),
    }
}

fn add_schedule_entry(store: &mut DataStore, user: &User) {
    if !may_change_schedule(user) {
        return;
    }
    println!();
    println!("--- DERS PROGRAMINA KAYIT EKLE ---");
    print_all(store.courses(), "No courses found.");
    let course_id = read_number("Course id:");
    print_all(store.teachers(), "No teachers found.");
    let teacher_id = read_number("Teacher id:");
    print_all(store.classrooms(), "No classrooms found.");
    let classroom_id = read_number("Classroom id:");
    let day = read_day("Day:");
    let start = read_time("Start time:");
    let end = read_time("End time:");

    let request = ChangeRequest::AddEntry {
        course_id,
        teacher_id,
        classroom_id,
        day,
        start,
        end,
    };
    submit(store, user, request, "Lesson added to the timetable.");
}

fn remove_schedule_entry(store: &mut DataStore, user: &User) {
    if !may_change_schedule(user) {
        return;
    }
    println!();
    println!("--- DERS PROGRAMINDAN KAYIT SIL ---");
    print_schedule(store, &schedule_service::list_sorted(store));
    if store.schedule().is_empty() {
        return;
    }
    let entry_id = read_number("Schedule entry id:");
    submit(
        store,
        user,
        ChangeRequest::RemoveEntry { entry_id },
        "Lesson removed from the timetable.",
    );
}

/// Asks for the four optional filters and gives back the matching lessons
pub(super) fn ask_filtered(store: &DataStore) -> Vec<&ScheduleEntry> {
    println!("Leave a filter empty to include everything.");
    let department_id = read_optional_number("Department id:");
    let teacher_id = read_optional_number("Teacher id:");
    let classroom_id = read_optional_number("Classroom id:");
    let day = read_optional_day("Day:");
    schedule_service::filter(store, department_id, teacher_id, classroom_id, day)
}

fn list_schedule(store: &DataStore) {
    println!();
    println!("--- DERS PROGRAMI ---");
    let entries = ask_filtered(store);
    print_schedule(store, &entries);
}

fn conflict_report(store: &DataStore) {
    println!();
    println!("--- CAKISMA RAPORU ---");
    let problems = schedule_service::find_conflicts(store);
    if problems.is_empty() {
        println!(
            "No conflicts found in {} scheduled lesson(s).",
            store.schedule().len()
        );
        return;
    }
    for problem in &problems {
        println!("  {problem}");
    }
}

// ------------------------------------------------------------------ helpers

/// Prints a sorted timetable, or a message when there is nothing to show
pub(super) fn print_schedule(store: &DataStore, entries: &[&ScheduleEntry]) {
    if entries.is_empty() {
        println!("No lessons match.");
        return;
    }
    println!("{LINE}");
    for e in entries {
        println!("{}", schedule_service::describe(store, e));
    }
    println!("{LINE}");
    println!("{} lesson(s).", entries.len());
}

/// Prints every record of a list, or a message when the list is empty.
/// Works for any slice whose items implement Display.
pub(super) fn print_all<T: Display>(records: &[T], empty_message: &str) {
    if records.is_empty() {
        println!("{empty_message}");
        return;
    }
    for record in records {
        println!("  {record}");
    }
}

/// Turns a find result into text, so a missing record never prints "null"
fn or_not_found<T: Display>(record: Option<&T>) -> String {
    match record {
        Some(r) => r.to_string(),
        None => "Not found.".to_string(),
    }
}
