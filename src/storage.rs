// Saving and loading.
//
// Saving turns the DataStore into eleven tables of text rows; loading turns rows
// back into records. Two places can hold those tables:
//   - a folder of CSV files (`save` / `load`, this file)
//   - a SQLite database file (`sqlite::save` / `sqlite::load`, sqlite.rs)
// Both use the same `TABLES` below, so the rules for each record are written
// once. Loading goes through the same `new` and `add_...` functions as the
// menu, so a hand-edited value that is not valid is refused with its location
// instead of being taken in.

use std::fs;
use std::path::Path;
use std::str::FromStr;

use crate::csv;
use crate::model::{
    Availability, AvailabilityKind, ChangeRequest, Classroom, Course, Department, Equipment, Faculty,
    PendingChange, Program, Role, RoomType, ScheduleEntry, Teacher, Time, User, Weekday,
};
use crate::repository::DataStore;

#[cfg(feature = "sqlite")]
pub mod sqlite;

/// One kind of record as a table: its columns, how to turn every record into
/// a row of text, and how to put one row back into a DataStore.
pub(crate) struct Table {
    pub name: &'static str,
    pub columns: &'static [&'static str],
    pub rows: fn(&DataStore) -> Vec<Vec<String>>,
    pub load_row: fn(&mut DataStore, &[String]) -> Result<(), String>,
}

/// In loading order: a table only refers to tables above it.
/// (Availability goes before the timetable, so a lesson inside unavailable
/// hours shows up in the conflict report instead of stopping the load.)
pub(crate) const TABLES: [Table; 11] = [
    Table {
        name: "users",
        // password_hash was added later: files without it load with no
        // passwords, and each user chooses one at the first login
        columns: &["username", "role", "password_hash"],
        rows: |s| {
            s.users()
                .iter()
                .map(|u| {
                    vec![
                        u.username().to_string(),
                        u.role().name().to_string(),
                        u.password_hash().to_string(),
                    ]
                })
                .collect()
        },
        load_row: |store, row| {
            let role = Role::parse(&row[1]).ok_or_else(|| format!("unknown role [{}]", row[1]))?;
            store.add_user(User::new(&row[0], role)?.with_password_hash(&row[2])?)
        },
    },
    Table {
        name: "faculties",
        columns: &["id", "code", "name"],
        rows: |s| {
            s.faculties()
                .iter()
                .map(|f| vec![f.id().to_string(), f.code().to_string(), f.name().to_string()])
                .collect()
        },
        load_row: |store, row| store.add_faculty(Faculty::new(num(&row[0], "id")?, &row[1], &row[2])?),
    },
    Table {
        name: "departments",
        // faculty_id was added later and may be empty: not in a faculty
        columns: &["id", "code", "name", "faculty_id"],
        rows: |s| {
            s.departments()
                .iter()
                .map(|d| {
                    vec![
                        d.id().to_string(),
                        d.code().to_string(),
                        d.name().to_string(),
                        optional(d.faculty_id()),
                    ]
                })
                .collect()
        },
        load_row: |store, row| {
            let department = Department::new(num(&row[0], "id")?, &row[1], &row[2])?
                .in_faculty(optional_num(&row[3], "faculty_id")?);
            store.add_department(department)
        },
    },
    Table {
        name: "programs",
        columns: &["id", "department_id", "code", "name"],
        rows: |s| {
            s.programs()
                .iter()
                .map(|p| {
                    vec![
                        p.id().to_string(),
                        p.department_id().to_string(),
                        p.code().to_string(),
                        p.name().to_string(),
                    ]
                })
                .collect()
        },
        load_row: |store, row| {
            let program = Program::new(num(&row[0], "id")?, num(&row[1], "department_id")?, &row[2], &row[3])?;
            store.add_program(program)
        },
    },
    Table {
        name: "teachers",
        columns: &["id", "department_id", "full_name", "max_weekly_hours"],
        rows: |s| {
            s.teachers()
                .iter()
                .map(|t| {
                    vec![
                        t.id().to_string(),
                        t.department_id().to_string(),
                        t.full_name().to_string(),
                        t.max_weekly_hours().to_string(),
                    ]
                })
                .collect()
        },
        load_row: |store, row| {
            let teacher = Teacher::new(
                num(&row[0], "id")?,
                num(&row[1], "department_id")?,
                &row[2],
                num(&row[3], "max_weekly_hours")?,
            )?;
            store.add_teacher(teacher)
        },
    },
    Table {
        name: "classrooms",
        columns: &[
            "id",
            "code",
            "building_name",
            "floor",
            "capacity",
            "room_type",
            "has_projector",
            "equipment",
        ],
        rows: |s| {
            s.classrooms()
                .iter()
                .map(|c| {
                    vec![
                        c.id().to_string(),
                        c.code().to_string(),
                        c.building_name().to_string(),
                        c.floor().to_string(),
                        c.capacity().to_string(),
                        c.room_type().name().to_string(),
                        c.has_projector().to_string(),
                        Equipment::names(c.equipment()),
                    ]
                })
                .collect()
        },
        load_row: |store, row| {
            let room = Classroom::new(
                num(&row[0], "id")?,
                &row[1],
                &row[2],
                num(&row[3], "floor")?,
                num(&row[4], "capacity")?,
                room_type(&row[5])?,
                flag(&row[6], "has_projector")?,
            )?
            .with_equipment(&equipment(&row[7])?);
            store.add_classroom(room)
        },
    },
    Table {
        name: "courses",
        columns: &[
            "id",
            "code",
            "name",
            "department_id",
            "class_year",
            "student_count",
            "weekly_hours",
            "required_room_type",
            "projector_required",
            "required_equipment",
            // added later; empty for a course of the whole department
            "program_id",
        ],
        rows: |s| {
            s.courses()
                .iter()
                .map(|c| {
                    vec![
                        c.id().to_string(),
                        c.code().to_string(),
                        c.name().to_string(),
                        c.department_id().to_string(),
                        c.class_year().to_string(),
                        c.student_count().to_string(),
                        c.weekly_hours().to_string(),
                        c.required_room_type().name().to_string(),
                        c.projector_required().to_string(),
                        Equipment::names(c.required_equipment()),
                        optional(c.program_id()),
                    ]
                })
                .collect()
        },
        load_row: |store, row| {
            let course = Course::new(
                num(&row[0], "id")?,
                &row[1],
                &row[2],
                num(&row[3], "department_id")?,
                num(&row[4], "class_year")?,
                num(&row[5], "student_count")?,
                num(&row[6], "weekly_hours")?,
                room_type(&row[7])?,
                flag(&row[8], "projector_required")?,
            )?
            .with_required_equipment(&equipment(&row[9])?)
            .in_program(optional_num(&row[10], "program_id")?);
            store.add_course(course)
        },
    },
    Table {
        name: "availability",
        columns: &["id", "teacher_id", "kind", "day", "start_time", "end_time"],
        rows: |s| {
            s.availability()
                .iter()
                .map(|a| {
                    vec![
                        a.id().to_string(),
                        a.teacher_id().to_string(),
                        a.kind().name().to_string(),
                        a.day().name().to_string(),
                        a.start_time().to_string(),
                        a.end_time().to_string(),
                    ]
                })
                .collect()
        },
        load_row: |store, row| {
            let kind = AvailabilityKind::parse(&row[2])
                .ok_or_else(|| format!("unknown availability kind [{}]", row[2]))?;
            let block = Availability::new(
                num(&row[0], "id")?,
                num(&row[1], "teacher_id")?,
                kind,
                day(&row[3])?,
                time(&row[4])?,
                time(&row[5])?,
            )?;
            store.add_availability(block)
        },
    },
    Table {
        name: "schedule",
        columns: &[
            "id",
            "course_id",
            "teacher_id",
            "classroom_id",
            "day",
            "start_time",
            "end_time",
            // added later: older saves have no locked lessons
            "locked",
        ],
        rows: |s| {
            s.schedule()
                .iter()
                .map(|e| {
                    vec![
                        e.id().to_string(),
                        e.course_id().to_string(),
                        e.teacher_id().to_string(),
                        e.classroom_id().to_string(),
                        e.day().name().to_string(),
                        e.start_time().to_string(),
                        e.end_time().to_string(),
                        e.is_locked().to_string(),
                    ]
                })
                .collect()
        },
        load_row: load_entry,
    },
    Table {
        name: "pending",
        columns: &[
            "id",
            "requested_by",
            "kind",
            "course_id",
            "teacher_id",
            "classroom_id",
            "day",
            "start_time",
            "end_time",
            "entry_id",
        ],
        rows: |s| s.pending().iter().map(pending_row).collect(),
        load_row: |store, row| {
            let request = match row[2].trim().to_uppercase().as_str() {
                "ADD" => ChangeRequest::AddEntry {
                    course_id: num(&row[3], "course_id")?,
                    teacher_id: num(&row[4], "teacher_id")?,
                    classroom_id: num(&row[5], "classroom_id")?,
                    day: day(&row[6])?,
                    start: time(&row[7])?,
                    end: time(&row[8])?,
                },
                "REMOVE" => ChangeRequest::RemoveEntry {
                    entry_id: num(&row[9], "entry_id")?,
                },
                "MOVE" => ChangeRequest::MoveEntry {
                    entry_id: num(&row[9], "entry_id")?,
                    classroom_id: num(&row[5], "classroom_id")?,
                    day: day(&row[6])?,
                    start: time(&row[7])?,
                    end: time(&row[8])?,
                },
                other => return Err(format!("unknown pending kind [{other}]")),
            };
            store.insert_pending(PendingChange::new(num(&row[0], "id")?, &row[1], request)?)
        },
    },
    Table {
        name: "history",
        columns: &["seq", "timestamp", "username", "action"],
        rows: |s| {
            s.history()
                .iter()
                .map(|r| {
                    vec![
                        r.seq().to_string(),
                        r.timestamp().to_string(),
                        r.username().to_string(),
                        r.action().to_string(),
                    ]
                })
                .collect()
        },
        load_row: |store, row| {
            store.log_at(num(&row[1], "timestamp")?, &row[2], &row[3]);
            Ok(())
        },
    },
];

/// Unused fields of a pending change are empty text (NULL in SQLite)
fn pending_row(p: &PendingChange) -> Vec<String> {
    let mut row = vec![p.id().to_string(), p.requested_by().to_string()];
    match *p.request() {
        ChangeRequest::AddEntry {
            course_id,
            teacher_id,
            classroom_id,
            day,
            start,
            end,
        } => row.extend([
            "ADD".to_string(),
            course_id.to_string(),
            teacher_id.to_string(),
            classroom_id.to_string(),
            day.name().to_string(),
            start.to_string(),
            end.to_string(),
            String::new(),
        ]),
        ChangeRequest::RemoveEntry { entry_id } => {
            row.push("REMOVE".to_string());
            row.extend(std::iter::repeat_n(String::new(), 6));
            row.push(entry_id.to_string());
        }
        ChangeRequest::MoveEntry {
            entry_id,
            classroom_id,
            day,
            start,
            end,
        } => row.extend([
            "MOVE".to_string(),
            String::new(),
            String::new(),
            classroom_id.to_string(),
            day.name().to_string(),
            start.to_string(),
            end.to_string(),
            entry_id.to_string(),
        ]),
    }
    row
}

/// A saved lesson goes back in without re-running the timetable rules (the
/// conflict report shows any that broke), but every id it uses must exist.
fn load_entry(store: &mut DataStore, row: &[String]) -> Result<(), String> {
    let id = num(&row[0], "id")?;
    let course_id = num(&row[1], "course_id")?;
    let teacher_id = num(&row[2], "teacher_id")?;
    let classroom_id = num(&row[3], "classroom_id")?;

    if store.find_schedule_entry(id).is_some() {
        return Err(format!("schedule entry id [{id}] is used twice"));
    }
    let course = store
        .find_course(course_id)
        .ok_or_else(|| format!("course [{course_id}] was not found"))?;
    if store.find_teacher(teacher_id).is_none() {
        return Err(format!("teacher [{teacher_id}] was not found"));
    }
    if store.find_classroom(classroom_id).is_none() {
        return Err(format!("classroom [{classroom_id}] was not found"));
    }
    let entry = ScheduleEntry::new(
        id,
        course_id,
        teacher_id,
        classroom_id,
        course.department_id(),
        course.class_year(),
        day(&row[4])?,
        time(&row[5])?,
        time(&row[6])?,
    )?
    .for_program(course.program_id())
    // empty in a save from before lessons could be locked
    .with_locked(!row[7].trim().is_empty() && flag(&row[7], "locked")?);
    store.add_schedule_entry(entry);
    Ok(())
}

/// Where the rows come from when loading. Each row carries a description of
/// where it was found ("teachers.csv line 3"), used in error messages.
pub(crate) trait RowSource {
    fn rows(&mut self, table: &Table) -> Result<Vec<(String, Vec<String>)>, String>;
}

/// Columns added after the first version, each at the end of its table. A
/// file saved before has the table without them; they load as empty.
const ADDED_LATER: [(&str, &str); 4] = [
    ("users", "password_hash"),
    ("departments", "faculty_id"),
    ("courses", "program_id"),
    ("schedule", "locked"),
];

/// Whole tables added after the first version. A save from before has none
/// of them, which loads as "no records of that kind". (CSV needs no list: any
/// missing file loads that way.)
#[cfg(feature = "sqlite")]
pub(crate) const TABLES_ADDED_LATER: [&str; 2] = ["faculties", "programs"];

/// How many columns a saved table must have at least: all but the ones
/// added later
pub(crate) fn required_columns(table: &Table) -> usize {
    let added = ADDED_LATER.iter().filter(|(name, _)| *name == table.name).count();
    table.columns.len() - added
}

/// A row from an older save lacks the columns added since; they are empty
pub(crate) fn pad_old_row(table: &Table, row: &mut Vec<String>) {
    row.resize(table.columns.len(), String::new());
}

/// Builds a DataStore from any source, table by table, in `TABLES` order
pub(crate) fn build(source: &mut impl RowSource) -> Result<DataStore, String> {
    let mut store = DataStore::new();
    for table in &TABLES {
        for (location, row) in source.rows(table)? {
            (table.load_row)(&mut store, &row).map_err(|e| format!("{location}: {e}"))?;
        }
    }
    // Nobody could approve or manage users without an admin
    if !store.users().iter().any(|u| u.role() == Role::Admin) {
        store.add_user(User::new("admin", Role::Admin)?)?;
        store.log("system", "created user admin: the loaded data had no admin");
    }
    Ok(store)
}

// ---------------------------------------------------------------- CSV files

const SEP: char = ',';

/// Writes every record into `dir` as CSV files, creating the folder when needed
pub fn save(store: &DataStore, dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    for table in &TABLES {
        let mut text = csv::line(table.columns, SEP);
        for row in (table.rows)(store) {
            text.push_str(&csv::line(&row, SEP));
        }
        let path = dir.join(format!("{}.csv", table.name));
        fs::write(&path, text).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    }
    Ok(())
}

/// Reads a folder written by `save` into a new DataStore.
/// The folder must exist; a missing file counts as "no records of that kind",
/// so a folder saved by an older version still loads.
pub fn load(dir: &Path) -> Result<DataStore, String> {
    if !dir.is_dir() {
        return Err(format!("Folder {} was not found.", dir.display()));
    }
    build(&mut CsvFolder(dir))
}

struct CsvFolder<'a>(&'a Path);

impl RowSource for CsvFolder<'_> {
    fn rows(&mut self, table: &Table) -> Result<Vec<(String, Vec<String>)>, String> {
        let file = format!("{}.csv", table.name);
        let path = self.0.join(&file);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("Could not read {}: {e}", path.display()))?;
        let records = csv::parse(&text, SEP).map_err(|e| format!("{file}: {e}"))?;

        let mut rows = Vec::new();
        // how many columns this file has: all of them, or fewer in a file
        // saved before the last columns were added
        let mut width = table.columns.len();
        for (index, (line, mut row)) in records.into_iter().enumerate() {
            if index == 0 {
                let names: Vec<&str> = row.iter().map(|s| s.trim()).collect();
                if names.len() < required_columns(table) || !table.columns.starts_with(&names) {
                    return Err(format!(
                        "{file} line {line}: expected the header {}",
                        table.columns.join(",")
                    ));
                }
                width = names.len();
                continue;
            }
            if row.len() != width {
                return Err(format!(
                    "{file} line {line}: expected {width} fields but found {}",
                    row.len()
                ));
            }
            pad_old_row(table, &mut row);
            rows.push((format!("{file} line {line}"), row));
        }
        Ok(rows)
    }
}

// ----------------------------------------------------------- field parsing

fn num<T: FromStr>(text: &str, field: &str) -> Result<T, String> {
    text.trim()
        .parse()
        .map_err(|_| format!("{field} [{text}] is not a valid number"))
}

/// An empty field is None
fn optional_num(text: &str, field: &str) -> Result<Option<u32>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    num(text, field).map(Some)
}

/// None is saved as an empty field
fn optional(value: Option<u32>) -> String {
    value.map_or_else(String::new, |v| v.to_string())
}

fn flag(text: &str, field: &str) -> Result<bool, String> {
    match text.trim().to_lowercase().as_str() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err(format!("{field} [{text}] should be true or false")),
    }
}

fn day(text: &str) -> Result<Weekday, String> {
    Weekday::parse(text).ok_or_else(|| format!("[{text}] is not a weekday"))
}

fn time(text: &str) -> Result<Time, String> {
    Time::parse(text).ok_or_else(|| format!("[{text}] is not a time like 10:00"))
}

fn room_type(text: &str) -> Result<RoomType, String> {
    RoomType::parse(text).ok_or_else(|| format!("[{text}] is not a room type"))
}

fn equipment(text: &str) -> Result<Vec<Equipment>, String> {
    Equipment::parse_list(text).ok_or_else(|| format!("[{text}] has an unknown equipment name"))
}
