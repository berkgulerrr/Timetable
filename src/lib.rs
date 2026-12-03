//! University course timetable planner.
//!
//!   model       the records and their validation
//!   repository  `DataStore`, every record in memory
//!   service     the rules: conflicts, availability, scheduling, approvals, login
//!   storage     saving and loading (CSV files or SQLite)
//!   export      Excel CSV and printable HTML
//!   import      bulk import of records from CSV, with a report
//!   app         the console app;  gui: the desktop app
//!
//! Nothing panics on bad input:
//!   - every check returns `Result<(), String>`,
//!   - every lookup returns `Option<&T>`,
//!   - every constructor returns `Result<Self, String>`.

pub mod app;
pub mod model;
pub mod repository;
pub mod service;
pub mod util;

mod csv;
pub mod export;
pub mod import;
pub mod lang;
pub mod storage;

// The window (timetable-gui.exe), only with the `gui` feature
#[cfg(feature = "gui")]
pub mod gui;
