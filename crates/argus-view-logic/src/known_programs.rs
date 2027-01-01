//! What well-known programs are, in Vietnamese, for the details pane
//! (VietTask). The texts are in `resources/known-programs.json`, one line for
//! each program. A program is known by its file name only, so one that is
//! part of Windows counts only where Windows keeps its programs: elsewhere
//! another program goes under its name (`suspicion`).

use argus_core::ProcessRow;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Whether ending the program is a good idea.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Advice {
    /// Windows or a game depends on it.
    Keep,
    /// Something stops working, or unsaved work is lost.
    Careful,
    Ok,
}

impl Advice {
    pub const fn key(self) -> &'static str {
        match self {
            Self::Keep => "processes.known.keep",
            Self::Careful => "processes.known.careful",
            Self::Ok => "processes.known.ok",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Known {
    /// The executable's name, in lower case.
    name: String,
    /// It is part of Windows, and runs from the Windows folder only.
    #[serde(default)]
    pub windows: bool,
    pub advice: Advice,
    /// It usually runs beside a game without being needed: offered for game
    /// mode, never chosen by itself.
    #[serde(default)]
    pub background: bool,
    pub text: String,
}

fn programs() -> &'static HashMap<&'static str, Known> {
    static PROGRAMS: OnceLock<HashMap<&'static str, Known>> = OnceLock::new();
    PROGRAMS.get_or_init(|| {
        let list: Vec<Known> =
            serde_json::from_str(include_str!("../../../resources/known-programs.json"))
                .expect("known programs");
        list.into_iter()
            .map(|known| (&*String::leak(known.name.clone()), known))
            .collect()
    })
}

/// The program of that name, whatever its place.
pub fn named(name: &str) -> Option<&'static Known> {
    programs().get(name.to_lowercase().as_str())
}

/// What `process` runs. None for a program that is not known, and for one
/// that only has the name of a part of Windows.
pub fn of(process: &ProcessRow) -> Option<&'static Known> {
    named(&process.name).filter(|known| {
        !known.windows
            || process
                .path
                .as_deref()
                .is_none_or(|path| in_windows(path) != Some(false))
    })
}

/// The Windows folder, in lower case and without a closing backslash.
fn windows_folder() -> &'static str {
    static FOLDER: OnceLock<String> = OnceLock::new();
    FOLDER.get_or_init(|| {
        std::env::var("SystemRoot")
            .ok()
            .filter(|folder| folder.as_bytes().get(1) == Some(&b':'))
            .unwrap_or_else(|| r"C:\Windows".into())
            .trim_end_matches('\\')
            .to_lowercase()
    })
}

/// Whether the file at `path` is in the Windows folder. None for a path that
/// does not say, as one without a drive letter.
pub fn in_windows(path: &str) -> Option<bool> {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    if path.as_bytes().get(1) != Some(&b':') {
        return None;
    }
    let path = path.to_lowercase();
    Some(
        path.strip_prefix(windows_folder())
            .is_some_and(|rest| rest.starts_with('\\')),
    )
}

#[cfg(test)]
mod tests {
    use super::{in_windows, named, of, programs};
    use argus_core::ProcessRow;

    fn process(name: &str, path: Option<&str>) -> ProcessRow {
        ProcessRow {
            name: name.into(),
            path: path.map(Into::into),
            ..Default::default()
        }
    }

    #[test]
    fn every_program_has_a_text_and_a_lowercase_name() {
        assert!(programs().len() > 150);
        for (name, known) in programs() {
            assert_eq!(*name, name.to_lowercase());
            assert!(name.ends_with(".exe"), "{name}");
            assert!(known.text.ends_with('.'), "{name}");
            // Nothing that is part of Windows is offered for game mode.
            assert!(!(known.windows && known.background), "{name}");
        }
    }

    #[test]
    fn a_part_of_windows_is_known_only_in_its_folder() {
        assert!(
            of(&process(
                "SvcHost.exe",
                Some(r"C:\Windows\System32\svchost.exe")
            ))
            .is_some()
        );
        assert!(of(&process("svchost.exe", Some(r"C:\Users\a\svchost.exe"))).is_none());
        // Its place could not be read: nothing speaks against it.
        assert!(of(&process("csrss.exe", None)).is_some());
        assert!(of(&process("chrome.exe", Some(r"D:\Apps\chrome.exe"))).is_some());
        assert!(named("no-such-program.exe").is_none());
    }

    #[test]
    fn folders_that_only_begin_like_windows_are_not_it() {
        assert_eq!(in_windows(r"c:\WINDOWS\explorer.exe"), Some(true));
        assert_eq!(in_windows(r"\\?\C:\Windows\explorer.exe"), Some(true));
        assert_eq!(in_windows(r"C:\Windows.old\explorer.exe"), Some(false));
        assert_eq!(in_windows(r"C:\WindowsApps\a.exe"), Some(false));
        assert_eq!(in_windows(r"\Device\HarddiskVolume3\a.exe"), None);
    }
}
