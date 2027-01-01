//! "Check this computer" (VieTask): settings that commonly hold a computer
//! back or leave it unsafe, each with what to do. It only tells; nothing is
//! changed. What is looked at comes from `src-gpui/src/health.rs`.
//!
//! It is for any computer: where something may well be meant (a laptop's
//! screen on its processor's graphics, a faster rate the cable cannot carry)
//! it says so or stays silent.

/// One graphics card, and how many screens it shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub name: String,
    /// Its own memory, in bytes.
    pub memory: u64,
    pub screens: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screen {
    pub name: String,
    pub rate: u32,
    /// The fastest rate it offers at the size it is used at.
    pub best: u32,
}

/// What was found out; None where Windows does not say.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub cards: Vec<Card>,
    pub battery: bool,
    pub screens: Vec<Screen>,
    /// For each memory module, the speed it runs at and the one it is for.
    pub memory: Vec<(u32, u32)>,
    /// Modules in, and places there are.
    pub slots: (u32, u32),
    pub updates_off: bool,
    /// Windows' build and its revision.
    pub windows: Option<(u32, u32)>,
    /// An edition with years of updates of its own (LTSC, a server).
    pub long_term: bool,
    pub antivirus: Option<bool>,
    /// The system drive: bytes free, and in all.
    pub drive: Option<(u64, u64)>,
    pub uptime_hours: u64,
    /// Programs that let others use this computer and run in the background.
    pub remote: Vec<String>,
    /// The taskbar is clear while Windows writes on it in black.
    pub dark_on_clear: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    WrongCard,
    Rate,
    MemorySpeed,
    OneModule,
    UpdatesOff,
    OldWindows,
    NoAntivirus,
    DriveFull,
    Uptime,
    Remote,
    DarkOnClear,
}

impl Kind {
    pub const ALL: [Self; 11] = [
        Self::WrongCard,
        Self::Rate,
        Self::MemorySpeed,
        Self::OneModule,
        Self::UpdatesOff,
        Self::OldWindows,
        Self::NoAntivirus,
        Self::DriveFull,
        Self::Uptime,
        Self::Remote,
        Self::DarkOnClear,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::WrongCard => "wrongCard",
            Self::Rate => "rate",
            Self::MemorySpeed => "memorySpeed",
            Self::OneModule => "oneModule",
            Self::UpdatesOff => "updatesOff",
            Self::OldWindows => "oldWindows",
            Self::NoAntivirus => "noAntivirus",
            Self::DriveFull => "driveFull",
            Self::Uptime => "uptime",
            Self::Remote => "remote",
            Self::DarkOnClear => "darkOnClear",
        }
    }

    /// Worth doing soon; the others are suggestions.
    pub const fn urgent(self) -> bool {
        matches!(
            self,
            Self::NoAntivirus | Self::OldWindows | Self::UpdatesOff | Self::DriveFull
        )
    }

    /// The page of Windows' settings where it is changed, if there is one.
    pub const fn page(self) -> Option<&'static str> {
        match self {
            Self::Rate => Some("ms-settings:display-advanced"),
            Self::UpdatesOff | Self::OldWindows => Some("ms-settings:windowsupdate"),
            Self::NoAntivirus => Some("windowsdefender://threat"),
            Self::DriveFull => Some("ms-settings:storagesense"),
            Self::Remote => Some("ms-settings:appsfeatures"),
            Self::DarkOnClear => Some("ms-settings:colors"),
            Self::WrongCard | Self::MemorySpeed | Self::OneModule | Self::Uptime => None,
        }
    }
}

/// One thing found, with the two words its text takes (`{a}`, `{b}`).
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub kind: Kind,
    pub a: String,
    pub b: String,
}

const GIB: u64 = 1 << 30;
/// The last revision of Windows 10 that every computer got. Later ones come
/// only to those enrolled for longer updates.
const LAST_10: (u32, u32) = (19045, 6456);
const WINDOWS_11: u32 = 22000;

pub fn findings(facts: &Facts) -> Vec<Finding> {
    let mut found = Vec::new();
    let mut tell = |kind, a: String, b: String| found.push(Finding { kind, a, b });
    if facts.antivirus == Some(false) {
        tell(Kind::NoAntivirus, String::new(), String::new());
    }
    match facts.windows {
        Some((build, revision))
            if !facts.long_term
                && (10240..WINDOWS_11).contains(&build)
                && (build, revision) <= LAST_10 =>
        {
            tell(
                Kind::OldWindows,
                format!("{build}.{revision}"),
                String::new(),
            );
        }
        _ if facts.updates_off => tell(Kind::UpdatesOff, String::new(), String::new()),
        _ => {}
    }
    if let Some((free, total)) = facts.drive
        && total > 0
        && (free < 10 * GIB || free * 20 < total)
    {
        tell(Kind::DriveFull, (free / GIB).to_string(), String::new());
    }
    // A laptop's own screen is meant to be on its processor's graphics.
    if !facts.battery
        && let Some(idle) = facts
            .cards
            .iter()
            .filter(|card| card.screens == 0 && card.memory >= 2 * GIB)
            .max_by_key(|card| card.memory)
        && let Some(used) = facts
            .cards
            .iter()
            .find(|card| card.screens > 0 && card.memory < 2 * GIB)
    {
        tell(Kind::WrongCard, used.name.clone(), idle.name.clone());
    }
    for screen in &facts.screens {
        // Rates like 59 and 60 are one and the same.
        if screen.rate > 1 && screen.best > screen.rate + 10 {
            tell(Kind::Rate, screen.rate.to_string(), screen.best.to_string());
            break;
        }
    }
    if let Some((runs, made)) = facts
        .memory
        .iter()
        .find(|(runs, made)| *runs > 0 && u64::from(*runs) * 10 < u64::from(*made) * 9)
    {
        tell(Kind::MemorySpeed, runs.to_string(), made.to_string());
    }
    if facts.slots.0 == 1 && facts.slots.1 >= 2 {
        tell(Kind::OneModule, String::new(), String::new());
    }
    if !facts.remote.is_empty() {
        tell(Kind::Remote, facts.remote.join(", "), String::new());
    }
    if facts.dark_on_clear {
        tell(Kind::DarkOnClear, String::new(), String::new());
    }
    if facts.uptime_hours >= 24 * 7 {
        tell(
            Kind::Uptime,
            (facts.uptime_hours / 24).to_string(),
            String::new(),
        );
    }
    found
}

/// One of each, for an interface shown with made-up data.
pub fn samples() -> Vec<Finding> {
    Kind::ALL
        .into_iter()
        .map(|kind| {
            let (a, b) = match kind {
                Kind::WrongCard => ("AMD Radeon(TM) Graphics", "NVIDIA GeForce RTX 5060 Ti"),
                Kind::Rate => ("60", "144"),
                Kind::MemorySpeed => ("4800", "6000"),
                Kind::OldWindows => ("19045.6456", ""),
                Kind::Remote => ("UltraViewer, AnyDesk", ""),
                Kind::DriveFull | Kind::Uptime => ("9", ""),
                _ => ("", ""),
            };
            Finding {
                kind,
                a: a.to_owned(),
                b: b.to_owned(),
            }
        })
        .collect()
}

/// Programs that let others use the computer, by executable.
const REMOTE: [(&str, &str); 9] = [
    ("ultraviewer_service.exe", "UltraViewer"),
    ("ultraviewer_desktop.exe", "UltraViewer"),
    ("anydesk.exe", "AnyDesk"),
    ("teamviewer_service.exe", "TeamViewer"),
    ("teamviewer.exe", "TeamViewer"),
    ("remoting_host.exe", "Chrome Remote Desktop"),
    ("rustdesk.exe", "RustDesk"),
    ("parsecd.exe", "Parsec"),
    ("supremo.exe", "Supremo"),
];

/// The remote-control programs among the processes of these names, once each.
pub fn remote<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for name in names {
        if let Some((_, title)) = REMOTE
            .iter()
            .find(|(exe, _)| exe.eq_ignore_ascii_case(name))
            && !found.iter().any(|had| had == title)
        {
            found.push((*title).to_owned());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Card, Facts, GIB, Kind, Screen, findings, remote};

    fn card(name: &str, gib: u64, screens: usize) -> Card {
        Card {
            name: name.into(),
            memory: gib * GIB,
            screens,
        }
    }

    fn kinds(facts: &Facts) -> Vec<Kind> {
        findings(facts).iter().map(|found| found.kind).collect()
    }

    #[test]
    fn a_computer_in_order_has_nothing_told() {
        assert!(findings(&Facts::default()).is_empty());
        let good = Facts {
            cards: vec![card("RTX", 16, 1), card("Radeon", 0, 0)],
            screens: vec![Screen {
                name: "x".into(),
                rate: 144,
                best: 144,
            }],
            memory: vec![(6000, 6000); 2],
            slots: (2, 4),
            windows: Some((26200, 1)),
            antivirus: Some(true),
            drive: Some((300 * GIB, 900 * GIB)),
            uptime_hours: 20,
            ..Facts::default()
        };
        assert!(findings(&good).is_empty());
    }

    #[test]
    fn the_screen_on_the_wrong_card_is_told_on_a_desktop_only() {
        let mut facts = Facts {
            cards: vec![card("RTX", 16, 0), card("Radeon", 0, 1)],
            ..Facts::default()
        };
        let found = findings(&facts);
        assert_eq!(found[0].kind, Kind::WrongCard);
        assert_eq!((&*found[0].a, &*found[0].b), ("Radeon", "RTX"));
        facts.battery = true;
        assert!(findings(&facts).is_empty());
        // One card, or a second screen on purpose.
        facts.battery = false;
        facts.cards = vec![card("Radeon", 0, 1)];
        assert!(findings(&facts).is_empty());
        facts.cards = vec![card("RTX", 16, 1), card("Radeon", 0, 1)];
        assert!(findings(&facts).is_empty());
    }

    #[test]
    fn windows_10_without_longer_updates_is_told_and_with_them_is_not() {
        let at = |build, revision, updates_off| {
            kinds(&Facts {
                windows: Some((build, revision)),
                updates_off,
                ..Facts::default()
            })
        };
        assert_eq!(at(19045, 6456, true), [Kind::OldWindows]);
        assert!(at(19045, 7000, false).is_empty());
        assert_eq!(at(19045, 7000, true), [Kind::UpdatesOff]);
        assert_eq!(at(22631, 1, true), [Kind::UpdatesOff]);
        assert!(at(26100, 1, false).is_empty());
        let long_term = Facts {
            windows: Some((17763, 8000)),
            long_term: true,
            ..Facts::default()
        };
        assert!(findings(&long_term).is_empty());
    }

    #[test]
    fn rates_memory_and_the_drive_have_room_for_small_differences() {
        let rate = |rate, best| {
            kinds(&Facts {
                screens: vec![Screen {
                    name: "x".into(),
                    rate,
                    best,
                }],
                ..Facts::default()
            })
        };
        assert_eq!(rate(60, 144), [Kind::Rate]);
        assert!(rate(59, 60).is_empty() && rate(143, 144).is_empty());
        let memory = |runs, made| {
            kinds(&Facts {
                memory: vec![(runs, made)],
                ..Facts::default()
            })
        };
        assert_eq!(memory(2133, 3200), [Kind::MemorySpeed]);
        assert!(memory(3200, 3200).is_empty() && memory(0, 3200).is_empty());
        let drive = |free, total| {
            kinds(&Facts {
                drive: Some((free * GIB, total * GIB)),
                ..Facts::default()
            })
        };
        assert_eq!(drive(5, 120), [Kind::DriveFull]);
        assert_eq!(drive(30, 1000), [Kind::DriveFull]);
        assert!(drive(60, 240).is_empty() && drive(0, 0).is_empty());
    }

    #[test]
    fn remote_programs_are_told_once_each() {
        let names = [
            "AnyDesk.exe",
            "anydesk.exe",
            "chrome.exe",
            "UltraViewer_Service.exe",
        ];
        assert_eq!(remote(names), ["AnyDesk", "UltraViewer"]);
    }
}
