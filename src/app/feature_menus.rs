// The console menus for availability, the automatic timetable, approvals,
// history, saving and loading, export, users, faculties and bulk import
// (menu items 9-18).
// Like menu.rs, nothing here decides a rule; it asks, calls a service, prints.

use std::path::Path;

use super::menu::{allowed, ask_filtered, print_all, print_schedule, report, report_logged};
use crate::export::calendar::{Date, Term};
use crate::export::{self, Audience, FileKind};
use crate::import::{self, Kind, Mode};
use crate::lang::Lang;
use crate::model::{Availability, Faculty, Permission, Program, User, Weekday};
use crate::repository::DataStore;
use crate::service::room_usage::{self, Window};
use crate::service::{auth, hierarchy};
use crate::service::auto_scheduler::{self, Options, Request};
use crate::service::workflow;
use crate::storage;
use crate::util::{
    read_availability_kind, read_day, read_new_password, read_number, read_number_in,
    read_optional_number, read_password, read_role, read_text, read_text_or, read_time,
    read_yes_no,
};

const DEFAULT_DATA_DIR: &str = "data";

// ------------------------------------------------------------- availability

pub fn availability_menu(store: &mut DataStore, user: &User) {
    loop {
        println!();
        println!("--- OGRETIM ELEMANI UYGUNLUK SAATLERI ---");
        println!("[1] Ekle   [2] Sil   [3] Listele   [0] Geri");
        match read_number_in("Choice:", 0u32, 3) {
            1 if allowed(user, Permission::ManageRecords) => add_availability(store, user),
            2 if allowed(user, Permission::ManageRecords) => {
                let id: u32 = read_number("Availability id:");
                let result = store.remove_availability(id);
                report_logged(store, user, result, "Availability block removed.", &format!("removed availability [{id}]"));
            }
            3 => list_availability(store),
            1 | 2 => {}
            _ => break,
        }
    }
}

fn add_availability(store: &mut DataStore, user: &User) {
    let id = store.next_availability_id();
    println!("Assigned id: {id}");
    print_all(store.teachers(), "No teachers found.");
    let teacher_id = read_number("Teacher id:");
    let kind = read_availability_kind("Kind:");
    let day = read_day("Day:");
    let start = read_time("Start time:");
    let end = read_time("End time:");

    let result = Availability::new(id, teacher_id, kind, day, start, end)
        .and_then(|block| store.add_availability(block));
    report_logged(
        store,
        user,
        result,
        "Availability block added.",
        &format!("added availability [{id}]: teacher [{teacher_id}] {} {day} {start}-{end}", kind.label()),
    );
}

fn list_availability(store: &DataStore) {
    match read_optional_number("Teacher id:") {
        Some(teacher_id) => {
            let blocks: Vec<_> = store.availability_of(teacher_id);
            if blocks.is_empty() {
                println!("No availability blocks for teacher [{teacher_id}].");
            }
            for block in blocks {
                println!("  {block}");
            }
        }
        None => print_all(store.availability(), "No availability blocks found."),
    }
}

// ------------------------------------------------------------ auto schedule

pub fn auto_schedule(store: &mut DataStore, user: &User) {
    if !allowed(user, Permission::AutoSchedule) {
        return;
    }
    println!();
    println!("--- OTOMATIK PROGRAM OLUSTUR ---");

    let missing: Vec<(u32, String, u32)> = store
        .courses()
        .iter()
        .map(|c| (c.id(), format!("{} {}", c.code(), c.name()), auto_scheduler::remaining_minutes(store, c.id())))
        .filter(|(_, _, minutes)| *minutes > 0)
        .collect();
    if missing.is_empty() {
        println!("Every course already has all its weekly hours on the timetable.");
        return;
    }

    println!("Teachers:");
    print_all(store.teachers(), "No teachers found.");
    println!("Give a teacher id for each course to schedule, or leave it empty to skip the course.");
    let mut requests = Vec::new();
    for (course_id, name, minutes) in missing {
        let prompt = format!("[{course_id}] {name} ({}h {}m missing) - teacher id:", minutes / 60, minutes % 60);
        if let Some(teacher_id) = read_optional_number(&prompt) {
            requests.push(Request { course_id, teacher_id });
        }
    }
    if requests.is_empty() {
        println!("Nothing to schedule.");
        return;
    }

    let mut options = Options::default();
    if !read_yes_no("Use the default settings (Monday-Friday, 09:00-17:00, lessons of at most 2 hours)?") {
        let last_day = read_number_in("Days from Monday up to (1 Monday - 7 Sunday)", 1u32, 7);
        options.days = crate::model::Weekday::ALL[..last_day as usize].to_vec();
        options.day_start = read_time("Day starts at:");
        options.day_end = read_time("Day ends at:");
        options.max_block_minutes = read_number_in("Longest lesson in hours", 1u32, 4) * 60;
    }

    println!("Searching...");
    match auto_scheduler::auto_schedule(store, &requests, &options) {
        Ok(outcome) => {
            store.log(
                user.username(),
                &format!("auto-scheduled {} lesson(s): entries {:?}", outcome.added.len(), outcome.added),
            );
            println!(
                "Added {} lesson(s) after {} attempt(s):",
                outcome.added.len(),
                outcome.attempts
            );
            let added: Vec<_> = outcome
                .added
                .iter()
                .filter_map(|id| store.find_schedule_entry(*id))
                .collect();
            print_schedule(store, &added);
            for f in &outcome.failed {
                let code = store.find_course(f.course_id).map_or("?", |c| c.code());
                println!("Not placed: {} of {code}: {}", auto_scheduler::hours(f.minutes), f.reason);
            }
        }
        Err(problem) => println!("Error: {problem} Nothing was changed."),
    }
}

// ---------------------------------------------------------------- approvals

pub fn approval_menu(store: &mut DataStore, user: &User) {
    loop {
        println!();
        println!("--- ONAY BEKLEYEN DEGISIKLIKLER ---");
        print_all(store.pending(), "No changes are waiting.");
        if store.pending().is_empty() || !user.can(Permission::ApproveChanges) {
            return;
        }
        println!("[1] Onayla   [2] Reddet   [0] Geri");
        match read_number_in("Choice:", 0u32, 2) {
            1 => {
                let id = read_number("Pending change id:");
                report(workflow::approve(store, user, id), "Approved and applied.");
            }
            2 => {
                let id = read_number("Pending change id:");
                report(workflow::reject(store, user, id), "Rejected.");
            }
            _ => return,
        }
    }
}

// ------------------------------------------------------------------ history

pub fn show_history(store: &DataStore) {
    println!();
    println!("--- DEGISIKLIK GECMISI ---");
    print_all(store.history(), "Nothing has been changed yet.");
}

// ---------------------------------------------------------------- save/load

/// Where data can be saved: a folder of CSV files, or a SQLite database file
#[derive(Clone, Copy)]
enum Target {
    CsvFolder,
    #[cfg(feature = "sqlite")]
    Sqlite,
}

impl Target {
    fn ask_path(self) -> String {
        match self {
            Target::CsvFolder => read_text_or("Folder", DEFAULT_DATA_DIR),
            #[cfg(feature = "sqlite")]
            Target::Sqlite => read_text_or("Database file", DEFAULT_DATABASE),
        }
    }

    fn save(self, store: &DataStore, path: &str) -> Result<(), String> {
        match self {
            Target::CsvFolder => storage::save(store, Path::new(path)),
            #[cfg(feature = "sqlite")]
            Target::Sqlite => storage::sqlite::save(store, Path::new(path)),
        }
    }

    fn load(self, path: &str) -> Result<DataStore, String> {
        match self {
            Target::CsvFolder => storage::load(Path::new(path)),
            #[cfg(feature = "sqlite")]
            Target::Sqlite => storage::sqlite::load(Path::new(path)),
        }
    }
}

#[cfg(feature = "sqlite")]
const DEFAULT_DATABASE: &str = "ders_programi.db";

/// Returns true when the data was replaced by a load
pub fn save_load_menu(store: &mut DataStore, user: &User) -> bool {
    println!();
    println!("--- KAYDET / YUKLE ---");
    println!("[1] CSV klasorune kaydet   [2] CSV klasorunden yukle");
    #[cfg(feature = "sqlite")]
    println!("[3] SQLite veritabanina kaydet   [4] SQLite veritabanindan yukle");
    println!("[0] Geri");
    let last = if cfg!(feature = "sqlite") { 4 } else { 2 };

    let (target, saving) = match read_number_in("Choice:", 0u32, last) {
        1 => (Target::CsvFolder, true),
        2 => (Target::CsvFolder, false),
        #[cfg(feature = "sqlite")]
        3 => (Target::Sqlite, true),
        #[cfg(feature = "sqlite")]
        4 => (Target::Sqlite, false),
        _ => return false,
    };

    if saving {
        if allowed(user, Permission::SaveData) {
            let path = target.ask_path();
            // logged first, so the saved history includes the save itself
            store.log(user.username(), &format!("saved the data to {path}"));
            report(target.save(store, &path), &format!("Saved to {path}."));
        }
        return false;
    }

    if !allowed(user, Permission::LoadData) {
        return false;
    }
    let path = target.ask_path();
    if !read_yes_no("Loading replaces everything in memory. Continue?") {
        return false;
    }
    match target.load(&path) {
        Ok(mut loaded) => {
            loaded.log(user.username(), &format!("loaded the data from {path}"));
            *store = loaded;
            println!(
                "Loaded {} departments, {} teachers, {} classrooms, {} courses and {} lessons.",
                store.departments().len(),
                store.teachers().len(),
                store.classrooms().len(),
                store.courses().len(),
                store.schedule().len()
            );
            let conflicts = crate::service::schedule_service::find_conflicts(store).len();
            if conflicts > 0 {
                println!("Warning: the loaded timetable has {conflicts} conflict(s), see the conflict report.");
            }
            true
        }
        Err(problem) => {
            println!("Error: {problem} Nothing was changed.");
            false
        }
    }
}

// ------------------------------------------------------------------- export

pub fn export_menu(store: &DataStore) {
    println!();
    println!("--- DISA AKTAR ---");
    println!("[1] Excel (CSV)   [2] Yazdirilabilir sayfa / PDF (HTML)   [3] Takvim (iCal, .ics)");
    println!("[4] Her ogretim elemani / derslik / ogrenci grubu icin ayri program");
    println!("[5] Derslik kullanim raporu   [0] Geri");
    let choice = read_number_in("Choice:", 0u32, 5);
    match choice {
        0 => return,
        4 => return export_each(store),
        5 => return room_usage_report(store),
        _ => {}
    }
    let entries = ask_filtered(store);
    if entries.is_empty() {
        println!("No lessons match, nothing to export.");
        return;
    }
    let (path, text) = if choice == 1 {
        let path = read_text_or("File", "ders_programi.csv");
        let text = export::schedule_csv(store, &entries);
        (path, text)
    } else if choice == 3 {
        let term = read_term();
        let path = read_text_or("File", "ders_programi.ics");
        let title = read_text_or("Calendar name", "Ders Programi");
        let text = export::calendar::schedule_ics(store, &entries, &title, term, Lang::Tr);
        (path, text)
    } else {
        let path = read_text_or("File", "ders_programi.html");
        let title = read_text_or("Title", "Ders Programi");
        let text = export::schedule_html(store, &entries, &title);
        (path, text)
    };
    report(
        export::write_file(Path::new(&path), &text),
        &format!("Wrote {} lesson(s) to {path}.", entries.len()),
    );
    if choice == 2 {
        println!("Open it in a browser and print it (Ctrl+P) or choose \"Save as PDF\".");
    }
    if choice == 3 {
        println!("Import it in Google Calendar (Settings > Import) or Outlook, or put it on a web address to subscribe.");
    }
}

/// The first day of the term and its number of weeks, for calendar files
fn read_term() -> Term {
    let suggested = Date::today().next(Weekday::Monday).to_string();
    let first_day = loop {
        let text = read_text_or("First day of the term (2027-02-15 or 15.02.2027)", &suggested);
        match Date::parse(&text) {
            Some(date) => break date,
            None => println!("Error: [{text}] is not a date."),
        }
    };
    let weeks = read_number_in("Weeks in the term:", 1u32, 52);
    Term { first_day, weeks }
}

/// One timetable per teacher, room or student group: a booklet or a folder
fn export_each(store: &DataStore) {
    println!("[1] Her ogretim elemani   [2] Her derslik   [3] Her ogrenci grubu");
    let audience = Audience::ALL[read_number_in("Choice:", 1u32, 3) as usize - 1];
    let timetables = export::timetables(store, audience, Lang::Tr);
    if timetables.is_empty() {
        println!("No lessons, nothing to export.");
        return;
    }
    println!("{} timetable(s).", timetables.len());
    println!("[1] Tek kitapcik (HTML, her biri ayri sayfada)   [2] Klasore ayri HTML   [3] Klasore ayri CSV   [4] Klasore ayri takvim (.ics)");
    let kind = match read_number_in("Choice:", 1u32, 4) {
        1 => {
            let path = read_text_or("File", &format!("{}.html", audience.name()));
            let text = export::booklet_html(store, &timetables, audience.label(Lang::Tr), Lang::Tr);
            report(
                export::write_file(Path::new(&path), &text),
                &format!("Wrote {} timetable(s) to {path}; each prints on its own page.", timetables.len()),
            );
            return;
        }
        2 => FileKind::Html,
        3 => FileKind::Csv,
        _ => FileKind::Calendar(read_term()),
    };
    let dir = read_text_or("Folder", audience.name());
    let files = export::each_file(store, &timetables, kind, Lang::Tr);
    match export::write_files(Path::new(&dir), &files) {
        Ok(n) => println!("Wrote {n} file(s) into {dir}."),
        Err(problem) => println!("Error: {problem}"),
    }
}

/// How much each room is used, on screen and optionally as a file
fn room_usage_report(store: &DataStore) {
    let window = Window::default();
    let usage = room_usage::room_usage(store, &window);
    let all = room_usage::overall(&usage);
    println!(
        "{} room(s), {} never used. Weekdays {}-{}: time used {:.0}%, seats filled {:.0}% on average.",
        all.rooms,
        all.unused,
        window.start,
        window.end,
        all.time_share * 100.0,
        all.seat_share * 100.0
    );
    println!("  {:<10} {:>8} {:>8} {:>10} {:>8}", "Room", "Lessons", "Hours", "Time used", "Seats");
    for (room, u) in store.classrooms().iter().zip(&usage) {
        println!(
            "  {:<10} {:>8} {:>8.1} {:>9.0}% {:>7.0}%",
            room.code(),
            u.lessons,
            f64::from(u.minutes + u.minutes_outside) / 60.0,
            u.time_share() * 100.0,
            u.seat_share() * 100.0
        );
    }
    println!("[1] CSV dosyasina yaz   [2] HTML rapor yaz   [0] Geri");
    match read_number_in("Choice:", 0u32, 2) {
        1 => {
            let path = read_text_or("File", "derslik_kullanimi.csv");
            let result = export::write_file(Path::new(&path), &export::room_usage_csv(store, &window, Lang::Tr));
            report(result, &format!("Wrote {path}."));
        }
        2 => {
            let path = read_text_or("File", "derslik_kullanimi.html");
            let result = export::write_file(Path::new(&path), &export::room_usage_html(store, &window, Lang::Tr));
            report(result, &format!("Wrote {path}."));
        }
        _ => {}
    }
}

// -------------------------------------------------------------------- users

pub fn user_menu(store: &mut DataStore, user: &User) {
    loop {
        println!();
        println!("--- KULLANICI ISLEMLERI ---");
        println!("[1] Ekle   [2] Sil   [3] Listele   [4] Sifre sifirla   [5] Sifremi degistir   [0] Geri");
        match read_number_in("Choice:", 0u32, 5) {
            1 if allowed(user, Permission::ManageUsers) => {
                let name = read_text("Username:");
                let role = read_role("Role:");
                let password = read_new_password("Password:");
                let result = User::with_password(&name, role, &password).and_then(|u| store.add_user(u));
                report_logged(store, user, result, "User added.", &format!("added user {name} as {}", role.label()));
            }
            4 if allowed(user, Permission::ManageUsers) => {
                let name = read_text("Username:");
                if store.find_user(&name).is_none() {
                    println!("Error: user [{name}] was not found.");
                    continue;
                }
                let password = read_new_password("New password:");
                report(auth::reset_password(store, user, &name, &password), "Password changed.");
            }
            5 => {
                let old = read_password("Current password:");
                let new = read_new_password("New password:");
                report(auth::change_password(store, user.username(), &old, &new), "Password changed.");
            }
            2 if allowed(user, Permission::ManageUsers) => {
                let name = read_text("Username:");
                if name.trim().eq_ignore_ascii_case(user.username()) {
                    println!("Error: you can't remove the user you are logged in as.");
                    continue;
                }
                let result = store.remove_user(&name);
                report_logged(store, user, result, "User removed.", &format!("removed user {name}"));
            }
            3 => print_all(store.users(), "No users found."),
            1 | 2 | 4 => {}
            _ => break,
        }
    }
}

// ------------------------------------------------- faculties and programs

pub fn hierarchy_menu(store: &mut DataStore, user: &User) {
    loop {
        println!();
        println!("--- FAKULTE VE PROGRAM ISLEMLERI ---");
        println!("[1] Fakulte ekle        [2] Fakulte sil        [3] Bolumu fakulteye yerlestir");
        println!("[4] Program ekle        [5] Program sil        [6] Dersi programa yerlestir");
        println!("[7] Hiyerarsiyi listele [8] Ogretim elemani fakulte dagilimi   [0] Geri");
        let choice = read_number_in("Choice:", 0u32, 8);
        if (1..=6).contains(&choice) && !allowed(user, Permission::ManageRecords) {
            continue;
        }
        match choice {
            1 => {
                let id = store.next_faculty_id();
                let code = read_text("Faculty code:");
                let name = read_text("Faculty name:");
                let result = Faculty::new(id, &code, &name).and_then(|f| store.add_faculty(f));
                report_logged(store, user, result, "Faculty added.", &format!("added faculty [{id}] {code}"));
            }
            2 => {
                let id: u32 = read_number("Faculty id:");
                let result = store.remove_faculty(id);
                report_logged(store, user, result, "Faculty removed.", &format!("removed faculty [{id}]"));
            }
            3 => {
                let department: u32 = read_number("Department id:");
                let faculty = read_optional_number("Faculty id");
                let result = store.set_department_faculty(department, faculty);
                report_logged(store, user, result, "Department moved.", &format!("moved department [{department}] to faculty {faculty:?}"));
            }
            4 => {
                let id = store.next_program_id();
                let department: u32 = read_number("Department id:");
                let code = read_text("Program code:");
                let name = read_text("Program name:");
                let result = Program::new(id, department, &code, &name).and_then(|p| store.add_program(p));
                report_logged(store, user, result, "Program added.", &format!("added program [{id}] {code}"));
            }
            5 => {
                let id: u32 = read_number("Program id:");
                let result = store.remove_program(id);
                report_logged(store, user, result, "Program removed.", &format!("removed program [{id}]"));
            }
            6 => {
                let course: u32 = read_number("Course id:");
                let program = read_optional_number("Program id (empty: whole department)");
                let result = store.set_course_program(course, program);
                report_logged(store, user, result, "Course moved.", &format!("moved course [{course}] to program {program:?}"));
            }
            7 => print_hierarchy(store),
            8 => {
                let teacher: u32 = read_number("Teacher id:");
                print_faculty_split(store, teacher);
            }
            _ => break,
        }
    }
}

/// Faculty -> department -> program as an indented list
fn print_hierarchy(store: &DataStore) {
    let print_department = |d: &crate::model::Department| {
        println!("    {} - {}", d.code(), d.name());
        for p in store.programs_of(d.id()) {
            println!("        {} - {}", p.code(), p.name());
        }
    };
    for f in store.faculties() {
        println!("  {f}");
        store.departments().iter().filter(|d| d.faculty_id() == Some(f.id())).for_each(print_department);
    }
    let loose: Vec<_> = store.departments().iter().filter(|d| d.faculty_id().is_none()).collect();
    if !loose.is_empty() {
        println!("  (no faculty)");
        loose.into_iter().for_each(print_department);
    }
}

/// A teacher's hours per faculty, so lessons outside the home faculty show
fn print_faculty_split(store: &DataStore, teacher_id: u32) {
    let Some(teacher) = store.find_teacher(teacher_id) else {
        println!("Not found.");
        return;
    };
    let code = |faculty: Option<u32>| faculty.and_then(|f| store.find_faculty(f)).map_or("-", |f| f.code());
    let home = hierarchy::home_faculty(store, teacher_id);
    println!("{} (home faculty: {})", teacher.full_name(), code(home));
    let split = hierarchy::minutes_by_faculty(store, teacher_id);
    if split.is_empty() {
        println!("  No lessons on the timetable.");
    }
    for (faculty, minutes) in split {
        let visiting = if faculty.is_some() && faculty != home { "  (visiting)" } else { "" };
        println!("  {:<6} {}h {}m{visiting}", code(faculty), minutes / 60, minutes % 60);
    }
    println!("  Weekly limit: {} hours, counted over every faculty.", teacher.max_weekly_hours());
}

// ------------------------------------------------------------ bulk import

pub fn import_menu(store: &mut DataStore, user: &User) {
    println!();
    println!("--- TOPLU ICE AKTARMA (CSV) ---");
    println!("[1] Fakulteler   [2] Bolumler   [3] Programlar");
    println!("[4] Ogretim elemanlari   [5] Derslikler   [6] Dersler");
    println!("[7] Ogrenci sayilari (ogrenci bilgi sistemi: ders basina sayi veya kayit listesi)");
    println!("[8] Bos sablon dosyalarini yaz   [0] Geri");
    let choice = read_number_in("Choice:", 0u32, 8);
    if choice == 0 || !allowed(user, Permission::ManageRecords) {
        return;
    }
    if choice == 8 {
        let dir = read_text_or("Folder for the templates", "sablonlar");
        let result = std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Could not create {dir}: {e}"))
            .and_then(|()| {
                Kind::ALL.iter().try_for_each(|kind| {
                    let path = Path::new(&dir).join(format!("{}.csv", kind.name()));
                    export::write_file(&path, &import::template(*kind))
                })
            });
        report(result, &format!("Wrote one template per kind of record into {dir}."));
        return;
    }

    let kind = Kind::ALL[choice as usize - 1];
    let path = read_text("CSV file:");
    let text = match import::read_file(Path::new(&path)) {
        Ok(text) => text,
        Err(problem) => return println!("Error: {problem}"),
    };
    // check first, then ask
    let check = match import::import(store, kind, &text, Mode::CheckOnly) {
        Ok(check) => check,
        Err(problem) => return println!("Error: {problem}"),
    };
    print_import_report(&check);
    if check.added == 0 {
        return;
    }
    let what = if kind == Kind::Enrollments { "Update the student number of these" } else { "Add these" };
    let mode = if check.problems.is_empty() {
        if !read_yes_no(&format!("{what} {} record(s)?", check.added)) {
            return;
        }
        Mode::AllOrNothing
    } else {
        if !read_yes_no(&format!("Skip the rows with problems and add the other {}?", check.added)) {
            return;
        }
        Mode::SkipBadRows
    };
    match import::import(store, kind, &text, mode) {
        Ok(done) => {
            println!("{}", done.summary(Lang::En));
            if done.applied {
                store.log(user.username(), &format!("imported {} {} from {path}", done.added, kind.name()));
            }
        }
        Err(problem) => println!("Error: {problem}"),
    }
}

fn print_import_report(report: &import::Report) {
    println!("{}", report.summary(Lang::En));
    const SHOWN: usize = 30;
    for problem in report.problems.iter().take(SHOWN) {
        println!("  line {}: {}", problem.line, problem.message);
    }
    if report.problems.len() > SHOWN {
        println!("  ... and {} more", report.problems.len() - SHOWN);
    }
    for warning in report.warnings.iter().take(SHOWN) {
        println!("  warning: {warning}");
    }
    if report.warnings.len() > SHOWN {
        println!("  ... and {} more warning(s)", report.warnings.len() - SHOWN);
    }
}
