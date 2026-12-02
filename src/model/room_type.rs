// Ported from RoomType.java
// The kinds of room a lesson can be given in.

/// Java enums carry fields through a constructor (`CLASSROOM("Derslik")`).
/// A Rust enum is just the variants; the label comes from a `match` instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoomType {
    Classroom,
    Laboratory,
    ComputerLab,
}

impl RoomType {
    /// Java: values()
    pub const ALL: [RoomType; 3] = [
        RoomType::Classroom,
        RoomType::Laboratory,
        RoomType::ComputerLab,
    ];

    /// The Turkish name shown on the menu
    pub fn label(self) -> &'static str {
        match self {
            RoomType::Classroom => "Derslik",
            RoomType::Laboratory => "Laboratuvar",
            RoomType::ComputerLab => "Bilgisayar Laboratuvari",
        }
    }

    /// Java: name(), e.g. "COMPUTER_LAB"
    pub fn name(self) -> &'static str {
        match self {
            RoomType::Classroom => "CLASSROOM",
            RoomType::Laboratory => "LABORATORY",
            RoomType::ComputerLab => "COMPUTER_LAB",
        }
    }

    /// Turns menu text like "1" or "CLASSROOM" into a RoomType, None when unknown
    pub fn parse(text: &str) -> Option<RoomType> {
        let clean = text.trim().to_uppercase();
        if let Some(found) = Self::ALL.into_iter().find(|t| t.name() == clean) {
            return Some(found);
        }
        match clean.as_str() {
            "1" => Some(RoomType::Classroom),
            "2" => Some(RoomType::Laboratory),
            "3" => Some(RoomType::ComputerLab),
            _ => None,
        }
    }

    /// The choices for the menu: "[1] Derslik  [2] Laboratuvar  ..."
    pub fn menu() -> String {
        Self::ALL
            .iter()
            .enumerate()
            .map(|(i, t)| format!("[{}] {}", i + 1, t.label()))
            .collect::<Vec<_>>()
            .join("  ")
    }
}
