// The windowed version of the program: timetable-gui.exe.
// In a release build Windows starts it without a console window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    if let Err(problem) = timetable::gui::run() {
        eprintln!("Could not open the window: {problem}");
        std::process::exit(1);
    }
}
