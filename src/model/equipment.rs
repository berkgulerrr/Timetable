// New after v1.0 (plan section 10.1: "Derslik ozelliklerinin daha ayrintili modellenmesi").
// The projector stays its own `bool` on Classroom and Course, as in the Java
// model. Everything else a room can have is listed here.

use std::fmt;

/// Extra things a classroom can have and a course can ask for.
/// `Ord` so a list can be sorted and de-duplicated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Equipment {
    Smartboard,
    SoundSystem,
    VideoConference,
    WheelchairAccess,
}

impl Equipment {
    pub const ALL: [Equipment; 4] = [
        Equipment::Smartboard,
        Equipment::SoundSystem,
        Equipment::VideoConference,
        Equipment::WheelchairAccess,
    ];

    /// The Turkish name shown on the menu
    pub fn label(self) -> &'static str {
        match self {
            Equipment::Smartboard => "Akilli tahta",
            Equipment::SoundSystem => "Ses sistemi",
            Equipment::VideoConference => "Video konferans",
            Equipment::WheelchairAccess => "Engelli erisimi",
        }
    }

    /// The fixed name used in saved files, e.g. "SMARTBOARD"
    pub fn name(self) -> &'static str {
        match self {
            Equipment::Smartboard => "SMARTBOARD",
            Equipment::SoundSystem => "SOUND_SYSTEM",
            Equipment::VideoConference => "VIDEO_CONFERENCE",
            Equipment::WheelchairAccess => "WHEELCHAIR_ACCESS",
        }
    }

    /// "1" or "SMARTBOARD" -> Smartboard, None when unknown
    pub fn parse(text: &str) -> Option<Equipment> {
        let clean = text.trim().to_uppercase();
        if let Some(found) = Self::ALL.into_iter().find(|e| e.name() == clean) {
            return Some(found);
        }
        let number: usize = clean.parse().ok()?;
        Self::ALL.get(number.checked_sub(1)?).copied()
    }

    /// Parses a list such as "1,3" or "SMARTBOARD|SOUND_SYSTEM".
    /// Blank text is an empty list. None when any item is unknown.
    pub fn parse_list(text: &str) -> Option<Vec<Equipment>> {
        let mut list = Vec::new();
        for part in text.split([',', '|', ' ']) {
            if part.trim().is_empty() {
                continue;
            }
            list.push(Equipment::parse(part)?);
        }
        Some(normalize(&list))
    }

    /// "SMARTBOARD|SOUND_SYSTEM", the form saved to files
    pub fn names(list: &[Equipment]) -> String {
        list.iter().map(|e| e.name()).collect::<Vec<_>>().join("|")
    }

    /// "Akilli tahta, Ses sistemi", the form shown to the user
    pub fn labels(list: &[Equipment]) -> String {
        list.iter().map(|e| e.label()).collect::<Vec<_>>().join(", ")
    }

    /// The choices for the menu: "[1] Akilli tahta  [2] Ses sistemi  ..."
    pub fn menu() -> String {
        Self::ALL
            .iter()
            .enumerate()
            .map(|(i, e)| format!("[{}] {}", i + 1, e.label()))
            .collect::<Vec<_>>()
            .join("  ")
    }
}

impl fmt::Display for Equipment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.label())
    }
}

/// Sorted and without repeats, so two lists can be compared item by item
pub(crate) fn normalize(list: &[Equipment]) -> Vec<Equipment> {
    let mut list = list.to_vec();
    list.sort();
    list.dedup();
    list
}
