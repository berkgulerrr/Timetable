// Saving to and loading from a SQLite database.
//
// The same eleven tables as the CSV folder (storage::TABLES), in one SQLite
// file. The database also guards the data on its own: primary keys, unique
// codes, foreign keys between the tables and CHECKs on the fixed names.
//
// The program still works on the DataStore in memory, like before; the
// database is where it is saved. `save` replaces the whole content of the file
// inside one transaction, so a failed save leaves the previous save intact.
//
// Only built with the `sqlite` feature (on by default), see Cargo.toml.

use std::path::Path;

use rusqlite::types::{Value, ValueRef};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, params_from_iter};

pub mod shared;

use super::{RowSource, TABLES, TABLES_ADDED_LATER, Table, build, pad_old_row, required_columns};
use crate::repository::DataStore;

/// Stored in `PRAGMA user_version`, so a later version of the program can
/// recognise and upgrade older files.
///   1: the first version
///   2: users.password_hash added
///   3: faculties and programs added, departments.faculty_id and
///      courses.program_id added
///   4: the meta table, with a revision number that every save raises, so
///      windows sharing one file notice each other's changes (shared.rs)
///   5: a pending change may also be 'MOVE' (a lesson dragged to another
///      time in the week grid)
///   6: schedule.locked added (a locked lesson stays where it is)
const SCHEMA_VERSION: i64 = 6;

/// What turns a file of an older version into the current one, by version.
/// They run after SCHEMA, which has already created any table that was
/// missing (so a new column may refer to a new table).
const UPGRADES: [(i64, &str); 4] = [
    (
        1,
        "ALTER TABLE users ADD COLUMN password_hash TEXT NOT NULL DEFAULT '';",
    ),
    (
        2,
        "ALTER TABLE departments ADD COLUMN faculty_id INTEGER REFERENCES faculties (id);
         ALTER TABLE courses ADD COLUMN program_id INTEGER REFERENCES programs (id);",
    ),
    (
        // SQLite can't change a CHECK, so the table is copied into a new one
        4,
        "CREATE TABLE pending_v5 (
             id           INTEGER PRIMARY KEY CHECK (id >= 1),
             requested_by TEXT NOT NULL,
             kind         TEXT NOT NULL CHECK (kind IN ('ADD', 'REMOVE', 'MOVE')),
             course_id    INTEGER,
             teacher_id   INTEGER,
             classroom_id INTEGER,
             day          TEXT,
             start_time   TEXT,
             end_time     TEXT,
             entry_id     INTEGER
         );
         INSERT INTO pending_v5 SELECT id, requested_by, kind, course_id, teacher_id, classroom_id,
             day, start_time, end_time, entry_id FROM pending;
         DROP TABLE pending;
         ALTER TABLE pending_v5 RENAME TO pending;",
    ),
    (
        5,
        "ALTER TABLE schedule ADD COLUMN locked INTEGER NOT NULL DEFAULT 0 CHECK (locked IN (0, 1));",
    ),
];

// An index on a column added by an upgrade must not go here: SCHEMA runs
// before the upgrades, when an old table doesn't have that column yet.
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS users (
    username TEXT PRIMARY KEY,
    role     TEXT NOT NULL CHECK (role IN ('ADMIN', 'EDITOR', 'VIEWER')),
    -- an Argon2 hash; '' while the user has no password yet
    password_hash TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS faculties (
    id   INTEGER PRIMARY KEY CHECK (id >= 1),
    code TEXT NOT NULL UNIQUE COLLATE NOCASE,
    name TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS departments (
    id   INTEGER PRIMARY KEY CHECK (id >= 1),
    code TEXT NOT NULL UNIQUE COLLATE NOCASE,
    name TEXT NOT NULL,
    -- NULL for a department not in a faculty
    faculty_id INTEGER REFERENCES faculties (id)
);
CREATE TABLE IF NOT EXISTS programs (
    id            INTEGER PRIMARY KEY CHECK (id >= 1),
    department_id INTEGER NOT NULL REFERENCES departments (id),
    code          TEXT NOT NULL UNIQUE COLLATE NOCASE,
    name          TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS teachers (
    id               INTEGER PRIMARY KEY CHECK (id >= 1),
    department_id    INTEGER NOT NULL REFERENCES departments (id),
    full_name        TEXT NOT NULL,
    max_weekly_hours INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS classrooms (
    id            INTEGER PRIMARY KEY CHECK (id >= 1),
    code          TEXT NOT NULL UNIQUE COLLATE NOCASE,
    building_name TEXT NOT NULL,
    floor         INTEGER NOT NULL,
    capacity      INTEGER NOT NULL,
    room_type     TEXT NOT NULL CHECK (room_type IN ('CLASSROOM', 'LABORATORY', 'COMPUTER_LAB')),
    has_projector INTEGER NOT NULL CHECK (has_projector IN (0, 1)),
    equipment     TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS courses (
    id                 INTEGER PRIMARY KEY CHECK (id >= 1),
    code               TEXT NOT NULL UNIQUE COLLATE NOCASE,
    name               TEXT NOT NULL,
    department_id      INTEGER NOT NULL REFERENCES departments (id),
    class_year         INTEGER NOT NULL,
    student_count      INTEGER NOT NULL,
    weekly_hours       INTEGER NOT NULL,
    required_room_type TEXT NOT NULL CHECK (required_room_type IN ('CLASSROOM', 'LABORATORY', 'COMPUTER_LAB')),
    projector_required INTEGER NOT NULL CHECK (projector_required IN (0, 1)),
    required_equipment TEXT NOT NULL,
    -- NULL for a course of the whole department
    program_id         INTEGER REFERENCES programs (id)
);
CREATE TABLE IF NOT EXISTS availability (
    id         INTEGER PRIMARY KEY CHECK (id >= 1),
    teacher_id INTEGER NOT NULL REFERENCES teachers (id),
    kind       TEXT NOT NULL CHECK (kind IN ('UNAVAILABLE', 'PREFERRED')),
    day        TEXT NOT NULL,
    start_time TEXT NOT NULL,
    end_time   TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS schedule (
    id           INTEGER PRIMARY KEY CHECK (id >= 1),
    course_id    INTEGER NOT NULL REFERENCES courses (id),
    teacher_id   INTEGER NOT NULL REFERENCES teachers (id),
    classroom_id INTEGER NOT NULL REFERENCES classrooms (id),
    day          TEXT NOT NULL,
    start_time   TEXT NOT NULL,
    end_time     TEXT NOT NULL,
    locked       INTEGER NOT NULL DEFAULT 0 CHECK (locked IN (0, 1))
);
CREATE INDEX IF NOT EXISTS schedule_by_teacher   ON schedule (teacher_id, day);
CREATE INDEX IF NOT EXISTS schedule_by_classroom ON schedule (classroom_id, day);
CREATE INDEX IF NOT EXISTS schedule_by_course    ON schedule (course_id);
-- A pending change may name records that were removed after it was asked
-- for, so it has no foreign keys; the approval checks them again.
CREATE TABLE IF NOT EXISTS pending (
    id           INTEGER PRIMARY KEY CHECK (id >= 1),
    requested_by TEXT NOT NULL,
    kind         TEXT NOT NULL CHECK (kind IN ('ADD', 'REMOVE', 'MOVE')),
    course_id    INTEGER,
    teacher_id   INTEGER,
    classroom_id INTEGER,
    day          TEXT,
    start_time   TEXT,
    end_time     TEXT,
    entry_id     INTEGER
);
-- 'revision': raised by every save (see shared.rs)
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS history (
    seq       INTEGER PRIMARY KEY,
    timestamp INTEGER NOT NULL,
    username  TEXT NOT NULL,
    action    TEXT NOT NULL
);
";

/// How a column is stored. Everything in storage::TABLES is text; numbers and
/// yes/no values become real INTEGERs here, so the database can be queried
/// and sorted properly with any SQLite tool.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Integer,
    Boolean,
    Text,
}

fn kind_of(column: &str) -> Kind {
    match column {
        "has_projector" | "projector_required" | "locked" => Kind::Boolean,
        "id" | "floor" | "capacity" | "class_year" | "student_count" | "weekly_hours"
        | "max_weekly_hours" | "seq" | "timestamp" => Kind::Integer,
        c if c.ends_with("_id") => Kind::Integer,
        _ => Kind::Text,
    }
}

/// Text from the DataStore -> a value for the database.
/// An empty number or time is NULL: only the unused fields of a pending change
/// are empty. Other empty text (an equipment list with nothing in it) stays ''.
fn to_sql(column: &str, text: &str) -> Result<Value, String> {
    let nullable = kind_of(column) != Kind::Text
        || matches!(column, "day" | "start_time" | "end_time");
    if text.is_empty() && nullable {
        return Ok(Value::Null);
    }
    Ok(match kind_of(column) {
        Kind::Integer => Value::Integer(
            text.parse()
                .map_err(|_| format!("{column} [{text}] is not a number"))?,
        ),
        Kind::Boolean => Value::Integer(i64::from(text == "true")),
        Kind::Text => Value::Text(text.to_string()),
    })
}

/// A value from the database -> the text storage::TABLES reads.
/// A hand-edited value of the wrong type still comes through as text, so the
/// normal validation can name it.
fn from_sql(column: &str, value: ValueRef<'_>) -> Result<String, String> {
    Ok(match value {
        ValueRef::Null => String::new(),
        ValueRef::Integer(n) if kind_of(column) == Kind::Boolean => (n != 0).to_string(),
        ValueRef::Integer(n) => n.to_string(),
        ValueRef::Real(x) => x.to_string(),
        ValueRef::Text(bytes) => String::from_utf8(bytes.to_vec())
            .map_err(|_| format!("{column} is not valid UTF-8 text"))?,
        ValueRef::Blob(_) => return Err(format!("{column} holds binary data")),
    })
}

fn db_error(path: &Path) -> impl Fn(rusqlite::Error) -> String + '_ {
    move |e| format!("Database {}: {e}", path.display())
}

/// Writes every record into the SQLite file at `path`, creating it when needed.
/// The old content of the file is replaced in one transaction.
pub fn save(store: &DataStore, path: &Path) -> Result<(), String> {
    let err = db_error(path);
    let (mut db, version) = open_for_writing(path)?;
    let tx = db.transaction().map_err(&err)?;
    prepare(&tx, version, path)?;
    // children before parents, so no foreign key is ever left dangling
    for table in TABLES.iter().rev() {
        tx.execute(&format!("DELETE FROM {}", table.name), [])
            .map_err(&err)?;
    }
    for table in &TABLES {
        let placeholders = vec!["?"; table.columns.len()].join(", ");
        let sql = format!(
            "INSERT INTO {} ({}) VALUES ({placeholders})",
            table.name,
            table.columns.join(", ")
        );
        let mut insert = tx.prepare(&sql).map_err(&err)?;
        for row in (table.rows)(store) {
            let values = table
                .columns
                .iter()
                .zip(&row)
                .map(|(column, text)| to_sql(column, text))
                .collect::<Result<Vec<_>, _>>()?;
            insert
                .execute(params_from_iter(values))
                .map_err(|e| format!("Database {}, {} table: {e}", path.display(), table.name))?;
        }
    }
    bump_revision(&tx).map_err(&err)?;
    tx.commit().map_err(&err)
}

/// Opens the file to write to it, after checking it is one of ours (or new)
/// and not from a newer version. Gives back the schema version found, 0 for
/// a new file.
fn open_for_writing(path: &Path) -> Result<(Connection, i64), String> {
    let err = db_error(path);
    let db = Connection::open(path).map_err(&err)?;
    db.pragma_update(None, "foreign_keys", true).map_err(&err)?;
    // another window may be saving the same file: wait for it instead of failing
    db.busy_timeout(std::time::Duration::from_secs(10)).map_err(&err)?;

    let version: i64 = db
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(&err)?;
    if version == 0 {
        // a brand new file, or someone else's database we must not wipe
        let tables: i64 = db
            .query_row("SELECT count(*) FROM sqlite_master WHERE type = 'table'", [], |row| row.get(0))
            .map_err(&err)?;
        if tables > 0 {
            return Err(format!(
                "{} is a SQLite database of another program; choose another file.",
                path.display()
            ));
        }
    } else if !(1..=SCHEMA_VERSION).contains(&version) {
        return Err(format!(
            "{} was written by a newer version of this program (schema {version}).",
            path.display()
        ));
    }

    Ok((db, version))
}

/// Brings a file of any older version (or a new one) up to SCHEMA_VERSION,
/// inside the caller's transaction, so a failed save leaves it as it was
fn prepare(tx: &Transaction, version: i64, path: &Path) -> Result<(), String> {
    let err = db_error(path);
    tx.execute_batch(SCHEMA).map_err(&err)?;
    for (from, sql) in UPGRADES {
        if version != 0 && version <= from && !adds_existing_column(tx, sql).map_err(&err)? {
            tx.execute_batch(sql).map_err(&err)?;
        }
    }
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)
        .map_err(&err)
}

/// True for an upgrade that only adds one column which the table already has
/// (a file whose version number was set back by hand or by another tool);
/// running it would fail with "duplicate column name".
fn adds_existing_column(db: &Connection, sql: &str) -> rusqlite::Result<bool> {
    let words: Vec<&str> = sql.split_whitespace().collect();
    let ["ALTER", "TABLE", table, "ADD", "COLUMN", column, ..] = words.as_slice() else {
        return Ok(false);
    };
    if sql.matches(';').count() > 1 {
        return Ok(false);
    }
    let found: i64 = db.query_row(
        "SELECT count(*) FROM pragma_table_info(?1) WHERE name = ?2",
        [*table, *column],
        |row| row.get(0),
    )?;
    Ok(found > 0)
}

/// The number every save raises; 0 for a file from before version 4
fn revision(db: &Connection) -> rusqlite::Result<i64> {
    let has_meta: i64 = db.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'meta'",
        [],
        |row| row.get(0),
    )?;
    if has_meta == 0 {
        return Ok(0);
    }
    let value: Option<i64> = db
        .query_row("SELECT value FROM meta WHERE key = 'revision'", [], |row| row.get(0))
        .optional()?;
    Ok(value.unwrap_or(0))
}

/// Raises the revision by one and gives back the new number
fn bump_revision(tx: &Transaction) -> rusqlite::Result<i64> {
    tx.execute(
        "INSERT INTO meta (key, value) VALUES ('revision', 1)
         ON CONFLICT (key) DO UPDATE SET value = value + 1",
        [],
    )?;
    revision(tx)
}

/// Reads a database written by `save` into a new DataStore.
/// The file is opened read-only, so loading can never change it.
pub fn load(path: &Path) -> Result<DataStore, String> {
    let mut db = open_for_reading(path)?;
    read(&mut db, path).map(|(store, _)| store)
}

fn open_for_reading(path: &Path) -> Result<Connection, String> {
    if !path.is_file() {
        return Err(format!("Database {} was not found.", path.display()));
    }
    let err = db_error(path);
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(&err)?;
    db.busy_timeout(std::time::Duration::from_secs(10)).map_err(&err)?;
    Ok(db)
}

/// The data and its revision, read in one transaction so they belong
/// together even when another window saves at the same moment
fn read(db: &mut Connection, path: &Path) -> Result<(DataStore, i64), String> {
    let err = db_error(path);
    let tx = db.transaction().map_err(&err)?;
    let result = read_in(&tx, path);
    tx.finish().map_err(&err)?;
    result
}

/// Like `read`, inside a transaction the caller already holds
fn read_in(db: &Connection, path: &Path) -> Result<(DataStore, i64), String> {
    let err = db_error(path);
    let version: i64 = db
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(&err)?;
    // older versions load too: their missing columns come through empty
    if !(1..=SCHEMA_VERSION).contains(&version) {
        return Err(format!(
            "{} is not a timetable database this version can read (schema {version}).",
            path.display()
        ));
    }
    let store = build(&mut Database { db, path })?;
    Ok((store, revision(db).map_err(&err)?))
}

struct Database<'a> {
    db: &'a Connection,
    path: &'a Path,
}

impl RowSource for Database<'_> {
    fn rows(&mut self, table: &Table) -> Result<Vec<(String, Vec<String>)>, String> {
        let err = |e: rusqlite::Error| {
            format!("Database {}, {} table: {e}", self.path.display(), table.name)
        };
        // a file of an older version may not have the last columns yet
        let mut existing = Vec::new();
        let mut info = self
            .db
            .prepare(&format!("SELECT name FROM pragma_table_info('{}')", table.name))
            .map_err(err)?;
        let mut names = info.query([]).map_err(err)?;
        while let Some(row) = names.next().map_err(err)? {
            existing.push(row.get::<_, String>(0).map_err(err)?);
        }
        // a table this file is too old to have
        if existing.is_empty() && TABLES_ADDED_LATER.contains(&table.name) {
            return Ok(Vec::new());
        }
        let columns: Vec<&str> = table
            .columns
            .iter()
            .copied()
            .take_while(|c| existing.iter().any(|e| e == c))
            .collect();
        if columns.len() < required_columns(table) {
            return Err(format!(
                "Database {}: the {} table is missing or lacks columns.",
                self.path.display(),
                table.name
            ));
        }

        // by key, so the order is stable; the history by its sequence number
        let sql = format!(
            "SELECT {} FROM {} ORDER BY {}",
            columns.join(", "),
            table.name,
            columns[0]
        );
        let mut select = self.db.prepare(&sql).map_err(err)?;
        let mut result = Vec::new();
        let mut found = select.query([]).map_err(err)?;
        while let Some(row) = found.next().map_err(err)? {
            let mut fields = Vec::with_capacity(table.columns.len());
            for (i, column) in columns.iter().enumerate() {
                let value = row.get_ref(i).map_err(err)?;
                fields.push(from_sql(column, value)?);
            }
            pad_old_row(table, &mut fields);
            let location = format!("{} table, {} {}", table.name, table.columns[0], fields[0]);
            result.push((location, fields));
        }
        Ok(result)
    }
}
