//! Signs that a program may not be what it seems (VietTask): hints for the
//! user to look closer, never a verdict, and nothing is done about them.
//! They come from the program's name, its place and its signature as already
//! read; no file is opened here and nothing is looked up online.

use crate::known_programs::{in_windows, named};
use argus_core::ProcessRow;
use argus_core::signatures::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The name of a part of Windows, outside the Windows folder.
    Impostor,
    /// A name one slip away from that of a part of Windows.
    Lookalike,
    /// A name that passes the program off as a document (`hoa-don.pdf.exe`).
    Disguised,
    /// The file is not what was signed.
    Modified,
    /// Without a valid signature, run from a folder for temporary files.
    Temporary,
}

impl Reason {
    /// Worth a mark in the list; the others are told in the details only, as
    /// installers and portable programs do the same.
    pub const fn strong(self) -> bool {
        !matches!(self, Self::Temporary)
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::Impostor => "processes.suspicion.impostor",
            Self::Lookalike => "processes.suspicion.lookalike",
            Self::Disguised => "processes.suspicion.disguised",
            Self::Modified => "processes.suspicion.modified",
            Self::Temporary => "processes.suspicion.temporary",
        }
    }
}

/// The parts of Windows whose names are borrowed most, without `.exe`. Only
/// names long and odd enough that no honest program has one like them.
const BORROWED: [&str; 7] = [
    "svchost", "csrss", "lsass", "winlogon", "wininit", "explorer", "rundll32",
];

const DOCUMENTS: [&str; 16] = [
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "rtf", "jpg", "jpeg", "png", "gif",
    "mp3", "mp4", "zip",
];

const TEMPORARY: [&str; 3] = [
    r"\appdata\local\temp\",
    r"\windows\temp\",
    r"\$recycle.bin\",
];

pub fn reasons(process: &ProcessRow) -> Vec<Reason> {
    let name = process.name.to_lowercase();
    let state = process
        .signature
        .as_deref()
        .map(|signature| signature.state);
    // Signed by someone this computer trusts: its place and name say less.
    let verified = state.is_some_and(State::verified);
    let mut reasons = Vec::new();
    let path = process.path.as_deref();
    if path.and_then(in_windows) == Some(false) && named(&name).is_some_and(|known| known.windows) {
        reasons.push(Reason::Impostor);
    }
    let stem = name.strip_suffix(".exe").unwrap_or(&name);
    if !verified
        && named(&name).is_none()
        && BORROWED.iter().any(|borrowed| one_slip(stem, borrowed))
    {
        reasons.push(Reason::Lookalike);
    }
    if name.ends_with(".exe")
        && stem
            .rsplit_once('.')
            .is_some_and(|(_, extension)| DOCUMENTS.contains(&extension.trim()))
    {
        reasons.push(Reason::Disguised);
    }
    if state == Some(State::Modified) {
        reasons.push(Reason::Modified);
    }
    if state.is_some_and(|state| state == State::Unsigned || state.invalid())
        && path.is_some_and(|path| {
            let path = path.to_lowercase();
            TEMPORARY.iter().any(|folder| path.contains(folder))
        })
    {
        reasons.push(Reason::Temporary);
    }
    reasons
}

/// Whether `process` is marked in the list.
pub fn marked(process: &ProcessRow) -> bool {
    reasons(process).into_iter().any(Reason::strong)
}

/// Whether `a` becomes `b` by one letter changed, added, left out or swapped
/// with its neighbour. Equal names are none.
fn one_slip(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a == b || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let start = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let (a, b) = (&a[start..], &b[start..]);
    match a.len().cmp(&b.len()) {
        std::cmp::Ordering::Less => a == &b[1..],
        std::cmp::Ordering::Greater => &a[1..] == b,
        std::cmp::Ordering::Equal => {
            a[1..] == b[1..] || (a.len() >= 2 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Reason, marked, one_slip, reasons};
    use argus_core::ProcessRow;
    use argus_core::signatures::{Signature, State};
    use std::sync::Arc;

    fn process(name: &str, path: &str, state: Option<State>) -> ProcessRow {
        ProcessRow {
            name: name.into(),
            path: (!path.is_empty()).then(|| path.into()),
            signature: state.map(|state| Arc::new(Signature::unnamed(state))),
            ..Default::default()
        }
    }

    #[test]
    fn a_windows_name_elsewhere_is_an_impostor() {
        let fake = process("svchost.exe", r"C:\Users\a\AppData\svchost.exe", None);
        assert_eq!(reasons(&fake), [Reason::Impostor]);
        assert!(marked(&fake));
        for path in [
            r"C:\Windows\System32\svchost.exe",
            "",
            r"\Device\x\svchost.exe",
        ] {
            assert!(
                reasons(&process("svchost.exe", path, None)).is_empty(),
                "{path}"
            );
        }
    }

    #[test]
    fn names_one_slip_away_are_told_unless_signed() {
        for name in [
            "svch0st.exe",
            "scvhost.exe",
            "svchosts.exe",
            "lsas.exe",
            "expl0rer.exe",
        ] {
            let path = format!(r"C:\x\{name}");
            assert_eq!(
                reasons(&process(name, &path, None)),
                [Reason::Lookalike],
                "{name}"
            );
            let signed = process(name, &path, Some(State::Embedded));
            assert!(reasons(&signed).is_empty(), "{name}");
        }
        for name in [
            "lsaiso.exe",
            "iexplore.exe",
            "chrome.exe",
            "service.exe",
            "host.exe",
        ] {
            assert!(
                reasons(&process(name, r"C:\x\a.exe", None))
                    .iter()
                    .all(|reason| *reason != Reason::Lookalike),
                "{name}"
            );
        }
    }

    #[test]
    fn documents_that_run_are_told() {
        let told = |name| reasons(&process(name, r"C:\x\a.exe", None));
        assert_eq!(told("hoa-don.PDF.exe"), [Reason::Disguised]);
        assert_eq!(told("anh.jpg .exe"), [Reason::Disguised]);
        assert!(told("setup-1.2.exe").is_empty());
        assert!(told("battle.net.exe").is_empty());
        assert!(told("pdf.exe").is_empty());
    }

    #[test]
    fn temporary_folders_count_only_without_a_valid_signature() {
        let path = r"C:\Users\a\AppData\Local\Temp\x\setup.exe";
        let told = |state| reasons(&process("setup.exe", path, state));
        assert_eq!(told(Some(State::Unsigned)), [Reason::Temporary]);
        // Not checked yet, or signed: nothing is said.
        assert!(told(None).is_empty());
        assert!(told(Some(State::Embedded)).is_empty());
        assert!(!marked(&process("setup.exe", path, Some(State::Unsigned))));
        assert_eq!(
            told(Some(State::Modified)),
            [Reason::Modified, Reason::Temporary]
        );
    }

    #[test]
    fn a_slip_is_one_change() {
        assert!(one_slip("csrs", "csrss") && one_slip("csrsss", "csrss"));
        assert!(one_slip("crsss", "csrss") && one_slip("csrsa", "csrss"));
        assert!(!one_slip("csrss", "csrss") && !one_slip("cars", "csrss"));
        assert!(!one_slip("", "csrss"));
    }
}
