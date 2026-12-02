// Ported from InputHelper.java (owner: Furkan)
// Every read from the keyboard happens here.
// Nothing here can close the program because of a wrong input, it just asks again.
//
// Java had several `readInt` overloads. Rust has no overloading, so each
// version gets its own name instead.

use std::fmt::Display;
use std::io::{self, Write};
use std::str::FromStr;

use crate::model::{AvailabilityKind, Equipment, Role, RoomType, Time, Weekday};

const DAY_MENU: &str = "  [1] Pazartesi  [2] Sali  [3] Carsamba  [4] Persembe  [5] Cuma";

/// Reads a whole line, trimmed. The answer can be anything, including blank.
pub fn read_line(prompt: &str) -> String {
    print!("{prompt} ");
    // print! doesn't flush by itself, so without this the prompt can show up late
    io::stdout().flush().ok();

    let mut line = String::new();
    match io::stdin().read_line(&mut line) {
        // 0 bytes means the input ended (Ctrl+D / Ctrl+Z). Java's Scanner would
        // throw here; asking again would loop forever, so exit cleanly instead.
        Ok(0) | Err(_) => {
            println!();
            println!("Input closed. Exiting...");
            std::process::exit(0);
        }
        // Windows tools can put a byte order mark before piped input
        Ok(_) => line.trim().trim_start_matches('\u{feff}').to_string(),
    }
}

/// Reads a password without showing it on the screen. When the input is not
/// a console (piped from a file in a test) it is read as a normal line.
pub fn read_password(prompt: &str) -> String {
    use std::io::IsTerminal;
    if !io::stdin().is_terminal() {
        return read_line(prompt);
    }
    match rpassword::prompt_password(format!("{prompt} ")) {
        Ok(text) => text,
        Err(_) => {
            println!();
            println!("Input closed. Exiting...");
            std::process::exit(0);
        }
    }
}

/// Reads a new password twice until both match and it is strong enough
pub fn read_new_password(prompt: &str) -> String {
    loop {
        let first = read_password(prompt);
        if let Err(problem) = crate::model::password::check_strength(&first) {
            println!("Error: {problem}");
            continue;
        }
        if read_password("Again:") == first {
            return first;
        }
        println!("The two passwords are different. Try again.");
    }
}

/// Reads a line that can't be left empty
pub fn read_text(prompt: &str) -> String {
    loop {
        let line = read_line(prompt);
        if !line.is_empty() {
            return line;
        }
        println!("This cannot be empty. Try again.");
    }
}

/// Reads a number, asks again when the text isn't one.
/// Generic: `read_number::<u32>` reads ids, `read_number::<i32>` reads floors.
/// `T: FromStr` means "any type that `.parse()` can produce".
pub fn read_number<T: FromStr>(prompt: &str) -> T {
    loop {
        let line = read_line(prompt);
        match line.parse() {
            Ok(value) => return value,
            Err(_) => println!("'{line}' is not a valid number. Try again."),
        }
    }
}

/// Reads a number inside `min..=max`
pub fn read_number_in<T>(prompt: &str, min: T, max: T) -> T
where
    T: FromStr + PartialOrd + Display + Copy,
{
    let prompt = format!("{prompt} ({min}-{max})");
    loop {
        let value: T = read_number(&prompt);
        if value >= min && value <= max {
            return value;
        }
        println!("[{value}] is not between {min} and {max}.");
    }
}

/// Reads a number that may be skipped. None when the user just presses enter
/// (Java returned 0 for that).
pub fn read_optional_number(prompt: &str) -> Option<u32> {
    loop {
        let line = read_line(&format!("{prompt} (leave empty to skip)"));
        if line.is_empty() {
            return None;
        }
        match line.parse() {
            Ok(value) => return Some(value),
            Err(_) => println!("'{line}' is not a valid number. Try again."),
        }
    }
}

/// Reads a yes or no answer, in English or Turkish
pub fn read_yes_no(prompt: &str) -> bool {
    loop {
        let line = read_line(&format!("{prompt} (y/n)")).to_lowercase();
        // `match` on a string slice with `|` for several values
        match line.as_str() {
            "y" | "yes" | "e" | "evet" => return true,
            "n" | "no" | "h" | "hayir" => return false,
            _ => println!("Please answer y or n."),
        }
    }
}

/// Reads a clock time such as 10:00
pub fn read_time(prompt: &str) -> Time {
    loop {
        let line = read_line(&format!("{prompt} (HH:MM)"));
        match Time::parse(&line) {
            Some(time) => return time,
            None => println!("'{line}' is not a time like 10:00. Try again."),
        }
    }
}

/// Reads a weekday number, 1 is Monday and 5 is Friday
pub fn read_day(prompt: &str) -> Weekday {
    println!("{DAY_MENU}");
    let number = read_number_in(prompt, 1u32, 5);
    // 1..=5 was just checked, so this can't be None
    Weekday::from_number(number).expect("1-5 is always a weekday")
}

/// Reads a weekday that may be skipped, None when the user skips it
pub fn read_optional_day(prompt: &str) -> Option<Weekday> {
    println!("{DAY_MENU}");
    loop {
        let number = read_optional_number(prompt)?; // skipped -> return None
        if (1..=5).contains(&number) {
            return Weekday::from_number(number);
        }
        println!("[{number}] is not a weekday between 1 and 5.");
    }
}

/// Reads a room type from the menu
pub fn read_room_type(prompt: &str) -> RoomType {
    println!("  {}", RoomType::menu());
    loop {
        if let Some(room_type) = RoomType::parse(&read_line(prompt)) {
            return room_type;
        }
        println!("That is not a room type on the list. Try again.");
    }
}

// ------------------------------------------------------ new after v1.0

/// Reads a line, or gives `default` when the user just presses enter
pub fn read_text_or(prompt: &str, default: &str) -> String {
    let line = read_line(&format!("{prompt} [{default}]"));
    if line.is_empty() {
        default.to_string()
    } else {
        line
    }
}

/// Reads a list of equipment such as "1,3". Empty means none.
pub fn read_equipment_list(prompt: &str) -> Vec<Equipment> {
    println!("  {}", Equipment::menu());
    loop {
        let line = read_line(&format!("{prompt} (e.g. 1,3 - leave empty for none)"));
        match Equipment::parse_list(&line) {
            Some(list) => return list,
            None => println!("'{line}' has an item that is not on the list. Try again."),
        }
    }
}

/// Reads "unavailable" or "preferred"
pub fn read_availability_kind(prompt: &str) -> AvailabilityKind {
    println!(
        "  [1] {}  [2] {}",
        AvailabilityKind::Unavailable.label(),
        AvailabilityKind::Preferred.label()
    );
    loop {
        if let Some(kind) = AvailabilityKind::parse(&read_line(prompt)) {
            return kind;
        }
        println!("Please choose 1 or 2.");
    }
}

/// Reads a user role from the menu
pub fn read_role(prompt: &str) -> Role {
    println!("  {}", Role::menu());
    loop {
        if let Some(role) = Role::parse(&read_line(prompt)) {
            return role;
        }
        println!("That is not a role on the list. Try again.");
    }
}
