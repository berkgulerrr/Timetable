# Timetable

A university course timetable planner written in Rust. It is a desktop app
(`timetable-gui.exe`) and also a console app (`timetable.exe`), and both
apply the same rules. It plans departments, teachers, courses and classrooms
into a weekly timetable without conflicts. It can also build the timetable
by itself.

## Features

- **Weekly timetable** with filters by department, teacher, classroom and day,
  as a week grid or a list, and a live conflict report.
- **Conflict checks** on every lesson: a teacher or classroom can't be in two
  places at once, and a student group (department and year) can't have two
  lessons at the same time. Teachers have a weekly hour limit. A classroom must
  have the right type, enough seats, a projector if needed and the required
  equipment.
- **Teacher availability:** each teacher has hours when they are unavailable
  (no lesson can go there) and hours they prefer.
- **Automatic timetable:** a backtracking scheduler places every missing hour.
  It tries the hardest lessons first and prefers each teacher's preferred
  hours and lessons spread over the week. If it can't place everything, it
  changes nothing.
- **Users and roles:** an *administrator* can do everything. An *editor*
  manages records and requests timetable changes, which wait for an
  administrator's approval. A *viewer* can only look. Every change is
  recorded in a change history with the user and time.
- **Passwords:** stored only as salted Argon2id hashes.
- **Saving:** to a SQLite database or a folder of CSV files. The desktop app
  saves every change automatically.
- **Export:** an Excel-friendly CSV, and a printable HTML week view that you
  can print or save as PDF from a browser.
- **Two languages:** the desktop app is in Turkish or English and remembers
  your choice.

## Getting started

Download `timetable-gui.exe` from the Releases page and run it. Nothing needs
to be installed. Windows may show "Windows protected your PC" because the exe
isn't signed; click **More info → Run anyway**.

On the first start the app opens with sample data. Log in as `admin` and
choose a password. The sample users `editor` and `viewer` also choose their
passwords at their first login. Until they do, anyone who knows those
usernames can set their passwords, so set them (or delete those users)
before you share the data. The Users page shows who has no password yet.

## The desktop app

The menu on the left has these pages:

| Page | What it does |
|---|---|
| Timetable | Week grid or list, filters, add or delete lessons, conflict report |
| Records | Departments, teachers, courses and classrooms (with equipment) |
| Availability | Each teacher's unavailable and preferred hours |
| Automatic timetable | Pick a teacher per course (or assign them in one click) and build the timetable |
| Pending approvals | Editors' timetable changes waiting for an administrator |
| Change history | Who changed what, and when |
| Users | Add and delete users, reset passwords |
| Save / Load / Export | SQLite database, CSV folder, Excel CSV and printable HTML/PDF |

**Saving.** Every change (a lesson, a record, a password) is saved at once to
the current data file. That file is opened again at the next start. The first
time, the file is `%APPDATA%\timetable\timetable.db`. After you save to
another file or load one, automatic saving continues in that file. If the
file can't be opened at start, the app uses the sample data and saves nothing
until you choose a file, so it never overwrites a damaged file.

**Language.** Use the Türkçe / English buttons on the login screen or at the
bottom of the menu. The choice also applies to exported files and is stored
in `%APPDATA%\timetable\settings.txt`.

**Sharing data between computers.** Each computer keeps its own data file. To
work on the same data, use Save → SQLite, send the `.db` file, and use Load on
the other computer. After loading, you log in with the users and passwords
from that file.

## Passwords

- Only an Argon2id hash with a random salt is stored, never the password.
  Passwords must be at least 8 characters.
- A user without a password chooses one at the first login.
- An administrator adds users with a password and can reset anyone's
  password. Every user can change their own: "Change password" in the app,
  or menu 15 in the console.
- A failed login only says "wrong username or password", also for an unknown
  username, so it doesn't reveal which usernames exist.
- Loading other data logs you out. You then log in with a user from the
  loaded data, so loading can't be used to get around its passwords.

## The console app

`timetable.exe` has the same features as a numbered text menu. It starts with
the sample data. Use menu 13 to save to or load from SQLite or a CSV folder,
and menu 14 to export.

## Building from source

You need Rust (stable, edition 2024). On Windows you also need the MSVC
Build Tools, because SQLite is compiled from C as part of the build.

```
cargo run --bin timetable-gui     # the desktop app
cargo run                         # the console app
cargo test                        # all tests
cargo build --release             # optimised exe files in target\release
```

`.cargo\config.toml` links the C runtime statically, so the release exe files
run on any 64-bit Windows 10/11 PC with nothing else installed.

Cargo features: `sqlite` and `gui` are on by default.
`cargo build --no-default-features` builds only the console app, with CSV
saving only.

| Crate | Used for |
|---|---|
| `eframe` / `egui` | the desktop window |
| `rfd` | the native open and save dialogs |
| `rusqlite` (`bundled`) | the SQLite database |
| `argon2` | password hashing |
| `rpassword` | typing a password in the console without showing it |

## Project layout

| Path | Contents |
|---|---|
| `src/model/` | the records (department, teacher, course, classroom, lesson, user, ...) and their validation |
| `src/repository.rs` | `DataStore`, which holds every record in memory |
| `src/service/` | the rules: conflicts, availability, automatic timetable, approval workflow, login |
| `src/storage.rs`, `src/storage/sqlite.rs` | saving and loading as CSV files or SQLite; both use one set of table definitions |
| `src/export.rs` | Excel CSV and printable HTML |
| `src/gui/` | the desktop app |
| `src/app/` | the console app and the sample data |
| `tests/` | integration tests |

Every check returns `Result<(), String>` and every lookup returns an
`Option`. The console and the desktop app only display things and call the
services, so the rules are written once.
