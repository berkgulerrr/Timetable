# timetable (Rust port of the Kod Kampi Java project)

```
cargo run      # the menu, same as Main.java
cargo test     # all tests, replaces TestMain.java
cargo test -- --nocapture   # also show printed output
cargo clippy   # linter, worth running often while learning
```

## Where each Java file went

| Java | Rust |
|---|---|
| `model/*.java` | `src/model/*.rs` |
| `java.time.DayOfWeek`, `LocalTime` | `src/model/time.rs` (`Weekday`, `Time`), hand-written, no dependencies |
| `repository/DataStore.java` | `src/repository.rs` |
| `service/*Service.java`, `*Rules.java` | `src/service/*.rs` |
| `util/InputHelper.java` | `src/util.rs` |
| `app/Main.java` | `src/app/menu.rs` (+ `src/main.rs` starts it) |
| `app/SampleData.java` | `src/app/sample_data.rs` |
| `test/*Test.java` | `tests/*.rs` |

## The patterns that changed

| Java | Rust |
|---|---|
| `return null;` / `return "message";` from a check | `Ok(())` / `Err(message)` |
| `if (p != null) return p;` after each check | `check(...)?;` |
| `find...` returns `null` when missing | returns `Option<&T>` (`None`) |
| constructor throws `IllegalArgumentException` | `new` returns `Result<Self, String>` |
| `try { new X(...) } catch ...` in the menu | `X::new(...).and_then(\|x\| store.add_x(x))` |
| `Collections.unmodifiableList(list)` | return `&[T]` (read-only slice) |
| `toString()` | `impl Display` |
| `static` store in `Main` | `run()` owns it and passes `&mut store` |
| filter value `0` / `null` = "don't filter" | `Option<u32>` / `Option<Weekday>` = `None` |
| `getId()` | `id()` (Rust naming) |

Tests that only checked `null` or negative numbers were dropped: `u32` and
non-`Option` types make those inputs impossible to write.

## After v1.0: the "1 Eylul sonrasinda gelistirilebilecekler" list (plan 10.1)

Everything below uses only the standard library, except the SQLite database
(the `rusqlite` crate, a Cargo feature that is on by default) and password
hashing (`argon2`, plus `rpassword` to type a password without showing it):

```
cargo run                          # with SQLite
cargo run --no-default-features    # only the password crates, CSV saving only
```

`rusqlite` is built with `bundled`, so it compiles SQLite itself from C: no
SQLite install is needed, only a C compiler (the MSVC Build Tools on Windows).

| Plan item | Where | Menu |
|---|---|---|
| Save records to JSON/CSV and load them again | `src/storage.rs` (+ `src/csv.rs`): one CSV per record type in a folder, loaded back through the same validation as the menu; errors name the file and line | 13 |
| SQLite database | `src/storage/sqlite.rs`: the same nine tables in one `.db` file, with primary keys, unique codes, foreign keys, CHECKs and real INTEGER columns; a save replaces the file's content in one transaction; loading opens it read-only and validates every row like the CSV loader. The program still works in memory and uses the database for saving and loading | 13 |
| Teacher availability: unavailable and preferred hours | `model/availability.rs`, `service/availability_rules.rs`; unavailable hours block `add_entry`, preferred hours guide the scheduler | 9 |
| More detailed classroom features | `model/equipment.rs` (smartboard, sound system, video conference, wheelchair access); `Classroom::with_equipment`, `Course::with_required_equipment`, checked in `classroom_rules::check_equipment` | 3, 4 |
| Automatic timetable (backtracking) | `service/auto_scheduler.rs`: hardest lessons first, preferred hours and spread-out days first, undo on dead ends; runs on a copy so a failure changes nothing | 10 |
| Role-based login, change history, approval | `model/user.rs` (admin / editor / viewer), `model/change.rs`, `service/workflow.rs`: editors' timetable changes wait in a queue for an admin; every change is logged with user and time | login, 11, 12, 15, 16 |
| PDF/Excel timetable output | `src/export.rs`: `;`-separated CSV with BOM for Excel, and a printable HTML weekly grid (print it or "Save as PDF" in a browser) | 14 |

Sample users: `admin`, `editor`, `viewer`, none of them with a password yet.

## Passwords

Every user logs in with a username and a password (console and window).

- Only an Argon2id hash with a random salt is stored (`model/password.rs`),
  never the password. Passwords must be at least 8 characters.
- A user without a password (the sample users, a new installation, data
  saved before passwords existed) chooses one at the first login. Until then
  anyone who knows that username can claim it, so set passwords before
  sharing the data: an admin sees who has none on the users page.
- An admin adds users with a password and can reset anyone's password; each
  user can change their own (window: "Şifre değiştir", console: menu 15).
- A failed login says only "wrong username or password", for an unknown name
  too, so it does not reveal which usernames exist.
- Loading other data logs you out: you log in again with a user of the
  loaded data, so loading can't be used to skip its passwords.
- Saved data keeps the hashes (`users.password_hash`). A CSV folder or SQLite
  file saved by the version before still loads (its users have no password
  yet); saving to such a SQLite file upgrades it (schema 1 -> 2).

Both savers share the table definitions in `storage::TABLES`, so a record
type is turned into a row (and back) in exactly one place.

Not done: PostgreSQL (SQLite covers the plan's "SQLite veya PostgreSQL").

## The window: timetable-gui.exe

Besides the console menu there is a windowed program (`src/gui/`, built with
`eframe`/`egui`; the Windows file dialogs come from `rfd`). It uses the same
`DataStore` and services, so every rule the menu checks is checked here too.

```
cargo run --bin timetable-gui      # open the window
```

Pages (left menu): weekly timetable with filters, an add form, delete buttons
and the conflict report · records (departments, teachers, courses,
classrooms) · availability hours · automatic timetable (one button assigns a
teacher from each course's department) · pending approvals · change history ·
users · save / load (SQLite or CSV folder) and export (Excel CSV, printable
HTML / PDF). An editor's timetable changes go to the approval queue, a viewer
can only look.

Language: Türkçe or English, switched with the buttons on the login screen
and at the bottom of the menu, and remembered for the next start (in
`%APPDATA%\timetable\settings.txt`). Every text of the window and the
exported CSV / HTML follows it. Messages that come from the shared rules
(e.g. "Teacher ... is already busy") stay in English, as in the console.

The window saves by itself: every change (a lesson, a record, a password) is
written at once to its data file, and that file is opened again at the next
start. The first time, that file is `%APPDATA%\timetable\timetable.db` with
the sample data in it. After "Save" to another file or "Load", automatic
saving continues in that file. If the remembered file can't be opened, the
window starts with the sample data and saves nothing until you choose a file,
so the broken one is not overwritten.

## Building the .exe files

```
cargo build --release
```

This gives `target\release\timetable.exe` (console) and
`target\release\timetable-gui.exe` (window, no console). Copies are in `dist\`.
`.cargo\config.toml` links the C runtime statically, so both run on any
64-bit Windows 10/11 PC without installing anything; just copy the exe.
Save files (`ders_programi.db`, the `data` folder) go next to where the
program is started unless you pick another place.

Features: `default = ["sqlite", "gui"]`. `cargo build --no-default-features`
builds only the console program (its only dependencies are the two
password crates).
