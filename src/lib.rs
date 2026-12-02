//! University course timetable, ported from the Java code camp project.
//!
//! The modules mirror the Java packages:
//!   tr.edu.kodkampi.model       -> model
//!   tr.edu.kodkampi.repository  -> repository
//!   tr.edu.kodkampi.service     -> service
//!   tr.edu.kodkampi.util        -> util
//!   tr.edu.kodkampi.app         -> app
//!
//! The biggest change from Java: nothing throws and nothing returns null.
//!   - A check that returned `null` or a message now returns `Result<(), String>`.
//!   - A find that returned `null` now returns `Option<&T>`.
//!   - A constructor that threw IllegalArgumentException now returns `Result<Self, String>`.

pub mod app;
pub mod model;
pub mod repository;
pub mod service;
pub mod util;

// New after v1.0 (plan section 10.1)
mod csv;
pub mod export;
pub mod lang;
pub mod storage;

// The window (timetable-gui.exe), only with the `gui` feature
#[cfg(feature = "gui")]
pub mod gui;
