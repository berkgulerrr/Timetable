// What the window remembers between runs, as "key=value" lines in
// %APPDATA%\timetable\settings.txt (~/.config/timetable elsewhere):
//   language=tr | en
//   data=sqlite:<path> | csv:<folder>   the last saved or loaded data
// A missing or broken file just means the defaults.

use std::path::PathBuf;

pub fn get(key: &str) -> Option<String> {
    let text = std::fs::read_to_string(file()?).ok()?;
    text.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k.trim() == key).then(|| v.trim().to_string())
    })
}

/// Sets one value and keeps the others. Failing to write is not worth
/// bothering anyone about: the setting is simply not remembered.
pub fn set(key: &str, value: &str) {
    let Some(path) = file() else { return };
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<String> = old
        .lines()
        .filter(|line| line.split_once('=').is_none_or(|(k, _)| k.trim() != key))
        .map(str::to_string)
        .collect();
    lines.push(format!("{key}={value}"));
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, lines.join("\n") + "\n");
}

fn file() -> Option<PathBuf> {
    Some(dir()?.join("settings.txt"))
}

/// %APPDATA%\timetable on Windows, ~/.config/timetable elsewhere. The
/// settings live here, and the data when no other place was chosen.
pub fn dir() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("timetable"))
}
