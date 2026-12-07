# Timetable

A university course timetable planner written in Rust. It is a desktop app
(`timetable-gui.exe`), with an older console app (`timetable.exe`) beside
it; both apply the same rules. It plans departments, teachers, courses and classrooms
into a weekly timetable without conflicts. It can also build the timetable
by itself.

## Features

- **Faculties, departments and programs:** a department belongs to a faculty
  and can have programs (for example Turkish and English), each with its own
  student groups. A teacher has a home department but can teach in any
  faculty; the app shows who is teaching outside their faculty.
- **Weekly timetable** with filters by department, teacher, classroom and day,
  as a week grid or a list, and a live conflict report. Lessons can be
  dragged to another day and hour; while one is dragged, every slot shows
  whether it may go there. A lesson can be **locked** so it stays where it
  is: it can't be moved or deleted until unlocked, and the automatic
  timetable works around it.
- **Adding a lesson** only offers what can be used at the chosen day and
  time: courses with hours left whose students are free, teachers who are
  free, available and under their weekly limit, and free classrooms that
  suit the course (seats, type, projector, equipment).
- **Dashboard:** conflicts and course progress per faculty, the courses still
  missing hours, teacher load and room use at a glance.
- **Built for thousands of records:** every list has a search box and pages,
  and long drop-down lists can be searched.
- **Conflict checks** on every lesson: a teacher or classroom can't be in two
  places at once, and a student group (department and year) can't have two
  lessons at the same time. Teachers have a weekly hour limit. A classroom must
  have the right type, enough seats, a projector if needed and the required
  equipment.
- **Teacher availability:** each teacher has hours when they are unavailable
  (no lesson can go there) and hours they prefer.
- **Automatic timetable:** a backtracking scheduler places every missing hour.
  By default a course's hours stay together, back to back on one day
  (Monday 09:00–13:00 instead of four separate hours); a course that can't
  be placed that way is split into shorter lessons. It tries the hardest
  lessons first and prefers each teacher's preferred hours. Whatever fits is
  placed, and the rest is listed with the reason (or, if you choose, nothing
  changes unless everything fits). A rebuild takes the unlocked lessons off
  and places them again around the locked ones.
- **Users and roles:** an *administrator* can do everything. An *editor*
  manages records and requests timetable changes, which wait for an
  administrator's approval. A *viewer* can only look. Every change is
  recorded in a change history with the user and time.
- **Passwords:** stored only as salted Argon2id hashes.
- **Bulk import** of faculties, departments, programs, teachers, classrooms
  and courses from CSV files (Excel: Save as CSV), with a report that names
  the line and the reason for every row that can't be taken.
- **Student numbers from the student information system:** a file with
  the number of students per course, or the registrations themselves (one
  row per student and course), updates the courses and lists the lessons
  whose room has become too small.
- **Saving:** to a SQLite database or a folder of CSV files. The desktop app
  saves every change automatically, writing only what changed.
- **Shared database:** several people can work on one `.db` file at once,
  for example in a shared network folder. Each window sees the others'
  changes within a few seconds, and changes saved at the same moment are
  merged instead of overwriting each other.
- **University scale:** lookups use indexes, so 10,000 teachers and 20,000
  lessons are built and checked for conflicts in well under a second.
- **Export:** an Excel-friendly CSV, and a printable HTML week view that you
  can print or save as PDF from a browser; one timetable per teacher, room
  or student group (a booklet with a page each, or a file each); calendar
  (.ics) files for Google Calendar and Outlook; and a room-utilization
  report.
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
| Timetable | Week grid or list, filters, add, move (drag), lock or delete lessons, conflict report |
| Dashboard | Per faculty: courses fully, partly or not placed and conflicts; missing hours, teacher load, room use |
| Records | Faculties, departments, programs, teachers, courses and classrooms (with equipment), with search and pages |
| Availability | Each teacher's unavailable and preferred hours |
| Automatic timetable | Pick a teacher per course (or assign them in one click) and build the timetable; see what couldn't be placed and why |
| Pending approvals | Editors' timetable changes waiting for an administrator |
| Change history | Who changed what, and when |
| Users | Add and delete users, reset passwords |
| Save / Load / Export | SQLite database, CSV folder, bulk import, Excel CSV and printable HTML/PDF |

**Moving a lesson.** In the week grid, drag a lesson by its name to another
day and hour. While you drag, the slots where it may go turn green and the
others red, and the reason is shown next to the pointer (the teacher is
busy, the room is taken, the students have another lesson...). The lesson
keeps its minutes and length. An editor's move waits for approval like any
other change. Lessons that clash are outlined in red. With more than 300
lessons in view the list is shown instead; choose a department, teacher or
room to get the grid.

**Long lists.** The records pages show 100 rows a page with a search box
(case and Turkish letters don't matter: `cagri` finds `Çağrı`). Drop-down
lists with more than 15 entries have a search box of their own.

**Saving.** Every change (a lesson, a record, a password) is saved at once to
the current data file. That file is opened again at the next start. The first
time, the file is `%APPDATA%\timetable\timetable.db`. After you save to
another file or load one, automatic saving continues in that file. If the
file can't be opened at start, the app uses the sample data and saves nothing
until you choose a file, so it never overwrites a damaged file.

**Language.** Use the Türkçe / English buttons on the login screen or at the
bottom of the menu. The choice also applies to exported files and is stored
in `%APPDATA%\timetable\settings.txt`.

**Bulk import.** On the Save / Load / Export page, pick what the file holds
(teachers, courses, ...), use **Save template** to get a CSV with the right
columns, fill it in Excel and save it as CSV. **Check** lists the problems by
line number without changing anything; **Import** adds the records. By
default a file with any wrong row adds nothing; tick "skip the rows with
problems" to add the right ones. Columns may come in any order, with English
or Turkish headers (`department` or `bölüm`), separated by commas,
semicolons or tabs. Other records are named by their codes (`BLM`), and the
app chooses the ids. Files from Turkish Excel (Windows-1254) are read too.

**Student numbers.** Choose "Student numbers (student information system)"
as the kind. A file with `course` and `student_count` columns sets each
course's number; a file with `course` and `student` columns (an export of
the registrations, one row per student and course) counts the different
students of each course. Lessons whose room now has too few seats are listed
under the report.

**Exports.** The Export part of the same page writes:

- the timetable as filtered on the timetable page, as Excel CSV, a printable
  page, or a calendar file;
- one timetable for each teacher, each room or each student group (a
  department's year, split by program where it has programs): either one
  printable booklet with a page each, or a folder with an HTML, CSV or
  calendar file each;
- the room-utilization report: for every room, the share of the weekday
  hours 09:00-17:00 it holds lessons and how full it is then, least used
  first, as a page or as Excel CSV.

A calendar file holds every lesson as a weekly event over the term (enter the
first day and the number of weeks). Import it in Google Calendar (Settings >
Import and export) or Outlook; put on a web address, it can be subscribed to.
Importing a new file for the same term updates the events instead of adding
them twice.

**Working together on one database.** Put the `.db` file in a folder everyone
can reach (a network share), and on each computer use Save / Load → SQLite →
Load on that file. From then on:

- each change is written as just the rows that changed,
- every window checks the file every few seconds and shows the others'
  changes,
- if two people save at the same moment, the second save is merged on top of
  the first. A record only one of them changed keeps that change. If both
  changed the same record, the first save wins and the second person is told.
  If both added a record with the same id, the second one gets a new id. A
  lesson that would clash with one just saved by someone else is not kept,
  and its author is told.

SQLite's file locking lets one window write at a time. That works well for a
team on a reliable network share. For a whole university with many editors,
the next step is a database server with the app as its client.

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

`timetable.exe` is the original numbered text menu. **From v0.2.0 on it is
frozen:** it is kept working and keeps getting bug fixes, but new features
go only into the desktop app. It already lacks the dashboard and
drag-and-drop moving. It starts with
the sample data. Use menu 13 to save to or load from SQLite or a CSV folder,
menu 14 to export (also calendars, a timetable per teacher, room or group,
and the room-utilization report), menu 17 for faculties and programs, and
menu 18 for bulk import and student numbers (it can also write the empty
templates).

## Building from source

You need Rust (stable, edition 2024). On Windows you also need the MSVC
Build Tools, because SQLite is compiled from C as part of the build.

```
cargo run --bin timetable-gui     # the desktop app
cargo run                         # the console app
cargo test                        # all tests
cargo test --release --test scale -- --ignored --nocapture
                                  # the 10,000 teacher / 20,000 lesson test
cargo test --release --test conflict_properties
                                  # the property-based conflict tests
cargo build --release             # optimised exe files in target\release
```

`.cargo\config.toml` links the C runtime statically, so the release exe files
run on any 64-bit Windows 10/11 PC with nothing else installed.

## Tests

- **Performance:** `tests/scale.rs` builds a synthetic university (by default
  2,000 teachers and 4,000 lessons; with `--ignored` 10,000 teachers and
  20,000 lessons) and times every slow step: building, the conflict report,
  dragging lessons, the dashboard, exports and saving to and loading from
  SQLite. In a release build each step has a time budget, so a change that
  makes one much slower fails the test.
- **Property-based:** `tests/conflict_properties.rs` uses `proptest` to make
  up hundreds of random timetables and random series of adds, moves and
  removes, and checks that no clash or limit ever gets through, that a move
  equals a remove plus an add, and that the conflict report finds exactly
  the clashes. `PROPTEST_CASES=5000` runs more cases.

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
| `proptest` (tests only) | the property-based tests |

## Project layout

| Path | Contents |
|---|---|
| `src/model/` | the records (department, teacher, course, classroom, lesson, user, ...) and their validation |
| `src/repository.rs`, `src/repository/index.rs` | `DataStore`, which holds every record in memory, and the indexes that find records and lessons without scanning |
| `src/service/` | the rules: conflicts, availability, automatic timetable, approval workflow, login |
| `src/storage.rs`, `src/storage/sqlite.rs` | saving and loading as CSV files or SQLite; both use one set of table definitions |
| `src/storage/sqlite/shared.rs` | one database file shared by several windows: saving only the changed rows, noticing other saves, merging |
| `src/import.rs` | bulk import from CSV, with templates and a report; student numbers |
| `src/export.rs`, `src/export/calendar.rs` | Excel CSV, printable HTML, a timetable per teacher / room / group, iCalendar, the room report |
| `src/service/room_usage.rs` | how much each room is used |
| `src/service/dashboard.rs` | the dashboard's numbers: course progress, teacher load, per-faculty counts |
| `src/gui/` | the desktop app |
| `src/app/` | the console app (frozen) and the sample data |
| `tests/` | integration tests |

Every check returns `Result<(), String>` and every lookup returns an
`Option`. The console and the desktop app only display things and call the
services, so the rules are written once.
