//! Game mode (VietTask): while it is on, the programs the user chose run at
//! a priority below normal, so that the game gets the processor first. Off,
//! each process gets back the priority it had.
//!
//! This decides who is lowered and raised; `src-gpui/src/game_mode.rs` does
//! it. Parts of Windows, input methods, anti-cheat programs and Argus itself
//! are never touched, nor is a program while its window is in front: that
//! may be the game.

use crate::known_programs::in_windows;
use argus_core::ProcessRow;
use argus_core::actions::Priority;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The preference holding the programs' names (`Vec<String>`).
pub const PROGRAMS: &str = "gameMode.programs";
/// At most this many programs are kept.
pub const LIMIT: usize = 100;
/// What a program is lowered to.
pub const LOWERED: Priority = Priority::BelowNormal;

/// Programs that games, typing or Argus itself depend on.
const NEVER: [&str; 21] = [
    "argus.exe",
    "argus-service.exe",
    "argus-admin.exe",
    "argus-taskmgr-ui.exe",
    "unikey.exe",
    "unikeynt.exe",
    "evkey.exe",
    "evkey32.exe",
    "evkey64.exe",
    "openkey.exe",
    "openkey32.exe",
    "openkey64.exe",
    "vgc.exe",
    "vgtray.exe",
    "easyanticheat.exe",
    "easyanticheat_eos.exe",
    "easyanticheat_x64.exe",
    "beservice.exe",
    "beservice_x64.exe",
    "faceitservice.exe",
    "nvcontainer.exe",
];

/// A process whose priority was lowered, and what it was. Kept in a file
/// until it is undone, so that a start after a crash can undo it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lowered {
    pub pid: u32,
    /// When the process began: with the pid it names one process, also after
    /// the pid was given to another.
    pub create_time: i64,
    pub priority: Priority,
    /// A sample has shown it lowered. Until then a sample from before says
    /// nothing about what became of it.
    #[serde(skip)]
    pub seen: bool,
}

/// Notes which of `held` the sample shows lowered.
pub fn confirm(held: &mut [Lowered], processes: &[ProcessRow]) {
    for lowered in held.iter_mut().filter(|lowered| !lowered.seen) {
        lowered.seen = processes.iter().any(|process| {
            process.pid == lowered.pid
                && process.create_time.0 == lowered.create_time
                && class(process.base_priority) == Some(LOWERED)
        });
    }
}

/// What to do after a sample.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub lower: Vec<Lowered>,
    pub raise: Vec<Lowered>,
    /// Ended, or given another priority by someone else since: no longer ours.
    pub forget: Vec<Lowered>,
}

/// Whether game mode may touch a program of this name.
pub fn allowed_name(name: &str) -> bool {
    !NEVER.iter().any(|never| name.eq_ignore_ascii_case(never))
}

/// Whether game mode may lower `process`.
pub fn allowed(process: &ProcessRow) -> bool {
    allowed_name(&process.name)
        && process.create_time.0 > 0
        && process.session_id != 0
        && !process.windows_process
        && process.path.as_deref().and_then(in_windows) != Some(true)
}

/// The priority class a base priority stands for. None for one in between,
/// which the program or Windows chose apart from the classes.
fn class(base: i32) -> Option<Priority> {
    Some(match base {
        4 => Priority::Idle,
        6 => Priority::BelowNormal,
        8 => Priority::Normal,
        10 => Priority::AboveNormal,
        13 => Priority::High,
        _ => return None,
    })
}

/// What to do so that the processes of `programs` (names in lower case) are
/// lowered, but for the one whose window is in front (`front`, a pid).
/// `held` are those lowered so far; with game mode off `programs` is empty.
pub fn plan(
    processes: &[ProcessRow],
    programs: &BTreeSet<String>,
    front: Option<u32>,
    held: &[Lowered],
) -> Plan {
    let in_front = front
        .and_then(|pid| processes.iter().find(|process| process.pid == pid))
        .map(|process| process.name.to_lowercase());
    let wanted = |process: &ProcessRow| {
        let name = process.name.to_lowercase();
        programs.contains(&name) && in_front.as_ref() != Some(&name) && allowed(process)
    };
    let mut plan = Plan::default();
    for lowered in held {
        let process = processes
            .iter()
            .find(|p| p.pid == lowered.pid && p.create_time.0 == lowered.create_time);
        match process {
            None => plan.forget.push(lowered.clone()),
            Some(process) if lowered.seen && class(process.base_priority) != Some(LOWERED) => {
                plan.forget.push(lowered.clone());
            }
            Some(process) if !wanted(process) => plan.raise.push(lowered.clone()),
            Some(_) => {}
        }
    }
    let ours = |process: &ProcessRow| {
        held.iter().any(|lowered| {
            lowered.pid == process.pid && lowered.create_time == process.create_time.0
        })
    };
    for process in processes
        .iter()
        .filter(|process| wanted(process) && !ours(process))
    {
        let Some(priority @ (Priority::Normal | Priority::AboveNormal | Priority::High)) =
            class(process.base_priority)
        else {
            continue;
        };
        plan.lower.push(Lowered {
            pid: process.pid,
            create_time: process.create_time.0,
            priority,
            seen: false,
        });
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::{Lowered, Plan, allowed, confirm, plan};
    use argus_core::actions::Priority;
    use argus_core::{ProcessBirthMs, ProcessRow};
    use std::collections::BTreeSet;

    fn process(pid: u32, name: &str, base_priority: i32) -> ProcessRow {
        ProcessRow {
            pid,
            create_time: ProcessBirthMs(1000 + i64::from(pid)),
            name: name.into(),
            path: Some(format!(r"C:\Apps\{name}").into()),
            session_id: 1,
            base_priority,
            ..Default::default()
        }
    }

    fn lowered(pid: u32, priority: Priority) -> Lowered {
        Lowered {
            pid,
            create_time: 1000 + i64::from(pid),
            priority,
            seen: false,
        }
    }

    fn programs(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn chosen_programs_are_lowered_from_normal_and_above_only() {
        let processes = [
            process(1, "Chrome.exe", 8),
            process(2, "chrome.exe", 10),
            process(3, "chrome.exe", 4),
            process(4, "chrome.exe", 24),
            process(5, "game.exe", 8),
        ];
        let plan = plan(&processes, &programs(&["chrome.exe"]), Some(5), &[]);
        assert_eq!(
            plan.lower,
            [
                lowered(1, Priority::Normal),
                lowered(2, Priority::AboveNormal)
            ]
        );
        assert!(plan.raise.is_empty() && plan.forget.is_empty());
    }

    #[test]
    fn the_program_in_front_is_left_alone_and_raised_again() {
        let held = [lowered(1, Priority::Normal)];
        let processes = [process(1, "chrome.exe", 6), process(2, "chrome.exe", 8)];
        let plan = plan(&processes, &programs(&["chrome.exe"]), Some(2), &held);
        assert_eq!(plan.raise, held);
        assert!(plan.lower.is_empty());
    }

    #[test]
    fn turned_off_everything_ours_goes_back_and_nothing_else() {
        let mut held = [
            lowered(1, Priority::High),
            // Ended, and its pid given to another process.
            Lowered {
                create_time: 5,
                ..lowered(2, Priority::Normal)
            },
            // The user chose another priority meanwhile.
            lowered(3, Priority::Normal),
        ];
        let processes = [
            process(1, "a.exe", 6),
            process(2, "b.exe", 6),
            process(3, "c.exe", 4),
        ];
        held[2].seen = true;
        let plan = plan(&processes, &BTreeSet::new(), None, &held);
        assert_eq!(
            plan,
            Plan {
                lower: vec![],
                raise: vec![held[0].clone()],
                forget: vec![held[1].clone(), held[2].clone()],
            }
        );
    }

    #[test]
    fn a_sample_from_before_the_change_does_not_make_it_forgotten() {
        let mut held = [lowered(1, Priority::Normal)];
        let before = [process(1, "a.exe", 8)];
        let after = [process(1, "a.exe", 6)];
        let on = programs(&["a.exe"]);
        // Still wanted: neither lowered again nor given up.
        assert_eq!(plan(&before, &on, None, &held), Plan::default());
        // Turned off at once: it goes back all the same.
        assert_eq!(plan(&before, &BTreeSet::new(), None, &held).raise, held);
        confirm(&mut held, &before);
        assert!(!held[0].seen);
        confirm(&mut held, &after);
        assert!(held[0].seen);
        // Seen lowered and now normal: someone else did that.
        assert_eq!(plan(&before, &BTreeSet::new(), None, &held).forget, held);
    }

    #[test]
    fn windows_input_methods_and_anti_cheat_are_never_lowered() {
        assert!(allowed(&process(1, "chrome.exe", 8)));
        assert!(!allowed(&process(1, "UniKeyNT.exe", 8)));
        assert!(!allowed(&process(1, "vgc.exe", 8)));
        assert!(!allowed(&process(1, "argus.exe", 8)));
        let service = ProcessRow {
            session_id: 0,
            ..process(1, "a.exe", 8)
        };
        assert!(!allowed(&service));
        let windows = ProcessRow {
            windows_process: true,
            ..process(1, "a.exe", 8)
        };
        assert!(!allowed(&windows));
        let placed = ProcessRow {
            path: Some(r"C:\Windows\System32\a.exe".into()),
            ..process(1, "a.exe", 8)
        };
        assert!(!allowed(&placed));
        let pending = ProcessRow {
            create_time: ProcessBirthMs(-1),
            ..process(1, "a.exe", 8)
        };
        assert!(!allowed(&pending));
    }
}
