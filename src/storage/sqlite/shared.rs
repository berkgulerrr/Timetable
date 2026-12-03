// One SQLite file used by several windows at once: on a network folder, by
// several people.
//
// `sqlite::save` writes the whole file. That is simple, but with many records
// it is slow, and two people saving one after the other would wipe each
// other's work: the second save writes its own (older) copy of everything.
// A `Session` avoids both:
//
//   - It remembers the rows the window last read or wrote (`base`) and the
//     file's revision number then. Saving writes only the rows that differ
//     from `base`: a new lesson is one INSERT, not a rewrite of the file.
//   - Every save raises the revision (in the meta table). The save happens in
//     a write transaction, which SQLite gives to one window at a time; inside
//     it the revision is compared with the remembered one.
//   - Same revision: nobody else saved in between, the rows are written.
//   - Another revision: someone else saved first. Their data is read, and
//     this window's changes (what differs from `base`) are applied on top of
//     theirs, row by row (a three-way merge, like version control):
//       * a record only one side changed takes that side's change,
//       * a record both sides changed keeps theirs, and the window is told,
//       * a new record whose id the other side also used gets the next free
//         id, and the rows that refer to it are changed with it.
//     The result is checked like a loaded file (every reference must exist);
//     if the merged timetable has a clash the other copy didn't have, this
//     window's timetable changes are dropped and the window is told.
//
// `remote_changed` lets a window notice other people's saves and reload.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::params_from_iter;
use rusqlite::types::Value;

use super::{bump_revision, db_error, open_for_reading, open_for_writing, prepare, read, read_in, revision, to_sql};
use crate::repository::DataStore;
use crate::service::schedule_service;
use crate::storage::{RowSource, TABLES, Table, build};

/// Every table's rows by their key (the first column), in `TABLES` order
type Rows = Vec<HashMap<String, Vec<String>>>;

/// A window's link to a shared database file
#[derive(Debug, Clone)]
pub struct Session {
    path: PathBuf,
    /// The file's revision when it was last read or written by this session
    revision: i64,
    /// The rows as they were then
    base: Rows,
}

/// What `Session::save` did
#[derive(Debug)]
pub enum Saved {
    /// Nothing differed from the file
    Unchanged,
    /// The changed rows were written
    Written,
    /// Someone else had saved in the meantime; `store` is their data with
    /// this window's changes on top, and the window should switch to it.
    /// `notes` lists the changes that could not be kept, and why.
    Merged { store: Box<DataStore>, notes: Vec<String> },
}

impl Session {
    /// Opens an existing database and reads it
    pub fn open(path: &Path) -> Result<(Session, DataStore), String> {
        let mut db = open_for_reading(path)?;
        let (store, revision) = read(&mut db, path)?;
        let session = Session {
            path: path.to_path_buf(),
            revision,
            base: rows_of(&store),
        };
        Ok((session, store))
    }

    /// Writes `store` as the whole content of the file (a new file, or
    /// "save as") and starts a session on it
    pub fn create(path: &Path, store: &DataStore) -> Result<Session, String> {
        super::save(store, path)?;
        let db = open_for_reading(path)?;
        let revision = revision(&db).map_err(db_error(path))?;
        Ok(Session {
            path: path.to_path_buf(),
            revision,
            base: rows_of(store),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// True when someone else saved the file since this session last read
    /// or wrote it. Cheap: it reads one number.
    pub fn remote_changed(&self) -> Result<bool, String> {
        let db = open_for_reading(&self.path)?;
        let now = revision(&db).map_err(db_error(&self.path))?;
        Ok(now != self.revision)
    }

    /// Reads the file again, giving up any change not saved yet
    pub fn reload(&mut self) -> Result<DataStore, String> {
        let (session, store) = Session::open(&self.path)?;
        *self = session;
        Ok(store)
    }

    /// Saves the changes in `store` since the last read or write
    pub fn save(&mut self, store: &DataStore) -> Result<Saved, String> {
        let ours = rows_of(store);
        if ours == self.base {
            return Ok(Saved::Unchanged);
        }
        let err = db_error(&self.path);
        let (mut db, version) = open_for_writing(&self.path)?;
        // IMMEDIATE takes the write lock now, so nobody can save between
        // reading the revision and writing
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(&err)?;
        prepare(&tx, version, &self.path)?;

        if revision(&tx).map_err(&err)? == self.revision {
            write_changes(&tx, &self.base, &ours, &self.path)?;
            self.revision = bump_revision(&tx).map_err(&err)?;
            tx.commit().map_err(&err)?;
            self.base = ours;
            return Ok(Saved::Written);
        }

        // someone else saved first
        let (theirs_store, _) = read_in(&tx, &self.path)?;
        let theirs = rows_of(&theirs_store);
        let (store, notes) = combine(&self.base, &ours, &theirs, theirs_store);
        // the rows as the checked store gives them (a load renumbers the
        // history, for example), so `base` is exactly what a reload reads
        let merged = rows_of(&store);
        if merged != theirs {
            write_changes(&tx, &theirs, &merged, &self.path)?;
            bump_revision(&tx).map_err(&err)?;
        }
        self.revision = revision(&tx).map_err(&err)?;
        tx.commit().map_err(&err)?;
        self.base = merged;
        Ok(Saved::Merged { store: Box::new(store), notes })
    }
}

/// The store as rows, the same text `TABLES` saves
fn rows_of(store: &DataStore) -> Rows {
    TABLES
        .iter()
        .map(|table| {
            (table.rows)(store)
                .into_iter()
                .map(|row| (row[0].clone(), row))
                .collect()
        })
        .collect()
}

/// Writes the difference between `from` (what the file holds) and `to`.
/// Foreign keys are checked at the commit, when every row is in place.
fn write_changes(tx: &rusqlite::Transaction, from: &Rows, to: &Rows, path: &Path) -> Result<(), String> {
    let err = db_error(path);
    tx.pragma_update(None, "defer_foreign_keys", true).map_err(&err)?;
    let table_err = |name: &'static str| move |e: rusqlite::Error| format!("Database {}, {name} table: {e}", path.display());

    for (table, (old, new)) in TABLES.iter().zip(from.iter().zip(to)).rev() {
        let sql = format!("DELETE FROM {} WHERE {} = ?", table.name, table.columns[0]);
        let mut delete = tx.prepare(&sql).map_err(table_err(table.name))?;
        for key in old.keys().filter(|key| !new.contains_key(*key)) {
            delete.execute([to_sql(table.columns[0], key)?]).map_err(table_err(table.name))?;
        }
    }
    for (table, (old, new)) in TABLES.iter().zip(from.iter().zip(to)) {
        let placeholders = vec!["?"; table.columns.len()].join(", ");
        let sql = format!(
            "INSERT OR REPLACE INTO {} ({}) VALUES ({placeholders})",
            table.name,
            table.columns.join(", ")
        );
        let mut upsert = tx.prepare(&sql).map_err(table_err(table.name))?;
        for (key, row) in new {
            if old.get(key) == Some(row) {
                continue;
            }
            let values = table
                .columns
                .iter()
                .zip(row)
                .map(|(column, text)| to_sql(column, text))
                .collect::<Result<Vec<Value>, _>>()?;
            upsert.execute(params_from_iter(values)).map_err(table_err(table.name))?;
        }
    }
    Ok(())
}

/// Our changes (base -> ours) on top of theirs, checked. Gives back the data
/// and the notes for the window. When our changes can't be combined at all,
/// the result is simply theirs.
fn combine(base: &Rows, ours: &Rows, theirs: &Rows, theirs_store: DataStore) -> (DataStore, Vec<String>) {
    let (merged, mut notes) = merge(base, ours, theirs);
    let clashes_before = schedule_service::find_conflicts(&theirs_store).len();

    match from_rows(&merged) {
        Ok(store) if schedule_service::find_conflicts(&store).len() <= clashes_before => {
            return (store, notes);
        }
        Ok(_) => {
            // keep everything but our timetable changes
            let schedule = table_index("schedule");
            let mut without = merged.clone();
            without[schedule] = theirs[schedule].clone();
            if let Ok(store) = from_rows(&without)
                && schedule_service::find_conflicts(&store).len() <= clashes_before
            {
                notes.push(
                    "Your timetable changes clashed with lessons someone else saved at the same time, so they were not kept."
                        .to_string(),
                );
                return (store, notes);
            }
        }
        Err(problem) => notes.push(format!(
            "Your changes could not be combined with the ones saved meanwhile ({problem})."
        )),
    }
    notes.push("Your unsaved changes were dropped; the data saved by the other user is shown.".to_string());
    (theirs_store, notes)
}

fn table_index(name: &str) -> usize {
    TABLES.iter().position(|t| t.name == name).expect("known table")
}

/// Rows -> DataStore with every check of a load
fn from_rows(rows: &Rows) -> Result<DataStore, String> {
    build(&mut InMemory(rows))
}

struct InMemory<'a>(&'a Rows);

impl RowSource for InMemory<'_> {
    fn rows(&mut self, table: &Table) -> Result<Vec<(String, Vec<String>)>, String> {
        let mut rows: Vec<&Vec<String>> = self.0[table_index(table.name)].values().collect();
        rows.sort_by(|a, b| key_order(&a[0], &b[0]));
        Ok(rows
            .into_iter()
            .map(|row| (format!("{} table, {} {}", table.name, table.columns[0], row[0]), row.clone()))
            .collect())
    }
}

/// Numbers in number order, as the database sorts its keys
fn key_order(a: &str, b: &str) -> Ordering {
    match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        _ => a.cmp(b),
    }
}

/// The table a column refers to, for the columns that hold another record's id
fn refers_to(column: &str) -> Option<&'static str> {
    Some(match column {
        "faculty_id" => "faculties",
        "department_id" => "departments",
        "program_id" => "programs",
        "teacher_id" => "teachers",
        "course_id" => "courses",
        "classroom_id" => "classrooms",
        "entry_id" => "schedule",
        _ => return None,
    })
}

/// "teacher [12]" for the notes
fn record(table: &str, key: &str) -> String {
    let kind = match table {
        "users" => "user",
        "faculties" => "faculty",
        "departments" => "department",
        "programs" => "program",
        "teachers" => "teacher",
        "classrooms" => "classroom",
        "courses" => "course",
        "availability" => "availability block",
        "schedule" => "lesson",
        "pending" => "pending change",
        _ => "record",
    };
    format!("{kind} [{key}]")
}

/// The three-way merge of the rows, table by table in `TABLES` order (a
/// table only refers to tables before it, so a renumbered id is known
/// before any row that uses it is merged)
fn merge(base: &Rows, ours: &Rows, theirs: &Rows) -> (Rows, Vec<String>) {
    let mut merged = theirs.clone();
    let mut notes = Vec::new();
    // table -> (our id -> the id it got because theirs used it)
    let mut renumbered: HashMap<&str, HashMap<String, String>> = HashMap::new();

    for (t, table) in TABLES.iter().enumerate() {
        let (before_all, mine_all) = (&base[t], &ours[t]);
        let mut keys: Vec<&String> = before_all.keys().chain(mine_all.keys()).collect();
        keys.sort_by(|a, b| key_order(a, b));
        keys.dedup();
        // history lines and queued requests are numbered only for order:
        // nobody needs to hear that theirs took a number first
        let quiet = matches!(table.name, "history" | "pending");

        for key in keys {
            let before = before_all.get(key);
            let mine = mine_all.get(key).map(|row| with_new_ids(table, row, &renumbered));
            if before == mine.as_ref() {
                continue; // we didn't touch it
            }
            let target = &mut merged[t];
            let now = target.get(key).cloned();
            match (before, mine) {
                // we added it
                (None, Some(row)) => match now {
                    None => {
                        target.insert(key.clone(), row);
                    }
                    Some(existing) if existing == row => {}
                    Some(_) if table.name == "users" => notes.push(format!(
                        "User {key} was also added by someone else; their version was kept."
                    )),
                    Some(_) => {
                        let new_key = next_free_key(target, mine_all, before_all);
                        let mut row = row;
                        row[0] = new_key.clone();
                        target.insert(new_key.clone(), row);
                        if !quiet {
                            notes.push(format!(
                                "Someone else also added a {}, so yours is now [{new_key}].",
                                record(table.name, key)
                            ));
                        }
                        renumbered.entry(table.name).or_default().insert(key.clone(), new_key);
                    }
                },
                // we removed it
                (Some(old), None) => match now {
                    None => {}
                    Some(existing) if &existing == old => {
                        target.remove(key);
                    }
                    Some(_) => notes.push(format!(
                        "The {} was changed by someone else, so it was not removed.",
                        record(table.name, key)
                    )),
                },
                // we changed it
                (Some(old), Some(row)) => match now {
                    None => notes.push(format!(
                        "The {} was removed by someone else, so your change to it was dropped.",
                        record(table.name, key)
                    )),
                    Some(existing) if &existing == old => {
                        target.insert(key.clone(), row);
                    }
                    Some(existing) if existing == row => {}
                    Some(_) => notes.push(format!(
                        "The {} was changed by someone else at the same time; their version was kept.",
                        record(table.name, key)
                    )),
                },
                (None, None) => unreachable!("before == mine was skipped"),
            }
        }
    }
    (merged, notes)
}

/// A row with every reference to a renumbered record changed to its new id
fn with_new_ids(table: &Table, row: &[String], renumbered: &HashMap<&str, HashMap<String, String>>) -> Vec<String> {
    let mut row = row.to_vec();
    for (i, column) in table.columns.iter().enumerate() {
        if let Some(new) = refers_to(column)
            .and_then(|target| renumbered.get(target))
            .and_then(|ids| ids.get(&row[i]))
        {
            row[i] = new.clone();
        }
    }
    row
}

/// One more than every number key either side has used
fn next_free_key(merged: &HashMap<String, Vec<String>>, ours: &HashMap<String, Vec<String>>, base: &HashMap<String, Vec<String>>) -> String {
    let highest = merged
        .keys()
        .chain(ours.keys())
        .chain(base.keys())
        .filter_map(|k| k.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    (highest + 1).to_string()
}
