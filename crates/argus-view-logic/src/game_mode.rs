//! Game mode (VieTask): while it is on, the programs the user chose run at
//! a priority below normal, so that the game gets the processor first. Off,
//! each process gets back the priority it had.
//!
//! This decides who is lowered and raised; `src-gpui/src/game_mode.rs` does
//! it. Parts of Windows, input methods, anti-cheat programs and Argus itself
//! are never touched, nor is a program while its window is in front: that
//! may be the game. A program that plays or records sound is left alone as
//! long as it does: music, a call, a stream.
//!
//! It may turn on by itself while a game runs (`Auto`).

use crate::known_programs::in_windows;
use crate::smoothing::{is_game, is_guarded};
use argus_core::ProcessRow;
use argus_core::actions::Priority;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The preference holding the programs' names (`Vec<String>`).
pub const PROGRAMS: &str = "gameMode.programs";
/// Whether it turns on by itself while a game runs (`bool`, off by default).
pub const AUTO: &str = "gameMode.auto";
/// Programs the user says are games (`Vec<String>`).
pub const GAMES: &str = "gameMode.games";
/// Programs the user says are none (`Vec<String>`).
pub const NO_GAMES: &str = "gameMode.noGames";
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
/// lowered, but for the one whose window is in front (`front`, a pid) and
/// those `spared` (names in lower case).
/// `held` are those lowered so far; with game mode off `programs` is empty.
pub fn plan(
    processes: &[ProcessRow],
    programs: &BTreeSet<String>,
    spared: &BTreeSet<String>,
    front: Option<u32>,
    held: &[Lowered],
) -> Plan {
    let in_front = front
        .and_then(|pid| processes.iter().find(|process| process.pid == pid))
        .map(|process| process.name.to_lowercase());
    let wanted = |process: &ProcessRow| {
        let name = process.name.to_lowercase();
        programs.contains(&name)
            && !spared.contains(&name)
            && in_front.as_ref() != Some(&name)
            && allowed(process)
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

/// Programs in the games' folders, or close to games, that are none.
const LAUNCHERS: [&str; 26] = [
    "leagueclient.exe",
    "leagueclientux.exe",
    "leagueclientuxrender.exe",
    "riotclientservices.exe",
    "riotclientux.exe",
    "riotclientuxrender.exe",
    "riot client.exe",
    "garena.exe",
    "gxxclient.exe",
    "battle.net.exe",
    "battle.net launcher.exe",
    "ealauncher.exe",
    "ubisoftconnect.exe",
    "steam.exe",
    "steamwebhelper.exe",
    "wallpaper32.exe",
    "wallpaper64.exe",
    "ui32.exe",
    "webwallpaper32.exe",
    "soundpad.exe",
    "vtube studio.exe",
    "losslessscaling.exe",
    "crosshairx.exe",
    "obs64.exe",
    "vrmonitor.exe",
    "robloxstudiobeta.exe",
];

/// Games that run from no folder of games: phones on the computer, mostly.
const GAMES_BY_NAME: [&str; 8] = [
    "dnplayer.exe",
    "ld9boxheadless.exe",
    "hd-player.exe",
    "nox.exe",
    "memu.exe",
    "minecraft.windows.exe",
    "gta5.exe",
    "osu!.exe",
];

/// What the user says of programs, by name in lower case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    pub games: BTreeSet<String>,
    pub no_games: BTreeSet<String>,
}

/// Whether `process` is a game: as the user says, by its name or by its
/// folder.
pub fn plays(process: &ProcessRow, told: &Told) -> bool {
    let name = process.name.to_lowercase();
    if process.session_id == 0 || process.windows_process {
        return false;
    }
    told.games.contains(&name)
        || (!told.no_games.contains(&name)
            && !LAUNCHERS.contains(&name.as_str())
            && (is_guarded(&name)
                || GAMES_BY_NAME.contains(&name.as_str())
                || process.path.as_deref().is_some_and(is_game)))
}

/// Turns game mode on while a game runs. A game counts from the moment its
/// window is in front until it ends, so that looking something up meanwhile
/// changes nothing.
#[derive(Debug, Default)]
pub struct Auto {
    /// The game's pid and birth.
    game: Option<(u32, i64)>,
    name: String,
    /// The user turned game mode off during this game: off until it ends.
    dismissed: bool,
}

impl Auto {
    /// Whether game mode is to be on after this sample.
    pub fn sample(&mut self, processes: &[ProcessRow], told: &Told, front: Option<u32>) -> bool {
        let still = self.game.is_some_and(|(pid, birth)| {
            processes
                .iter()
                .any(|p| p.pid == pid && p.create_time.0 == birth)
        });
        if !still {
            *self = Self::default();
            let begun = processes
                .iter()
                .find(|p| Some(p.pid) == front && p.create_time.0 > 0 && plays(p, told));
            if let Some(game) = begun {
                self.game = Some((game.pid, game.create_time.0));
                self.name = game.name.to_string();
            }
        }
        self.game.is_some() && !self.dismissed
    }

    pub fn dismiss(&mut self) {
        self.dismissed = self.game.is_some();
    }

    /// The game that runs, if one does.
    pub fn game(&self) -> Option<&str> {
        self.game.map(|_| self.name.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::{Auto, Lowered, Plan, Told, allowed, confirm, plan, plays};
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
        let plan = plan(
            &processes,
            &programs(&["chrome.exe"]),
            &BTreeSet::new(),
            Some(5),
            &[],
        );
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
        let plan = plan(
            &processes,
            &programs(&["chrome.exe"]),
            &BTreeSet::new(),
            Some(2),
            &held,
        );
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
        let plan = plan(&processes, &BTreeSet::new(), &BTreeSet::new(), None, &held);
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
        assert_eq!(
            plan(&before, &on, &BTreeSet::new(), None, &held),
            Plan::default()
        );
        // Turned off at once: it goes back all the same.
        assert_eq!(
            plan(&before, &BTreeSet::new(), &BTreeSet::new(), None, &held).raise,
            held
        );
        confirm(&mut held, &before);
        assert!(!held[0].seen);
        confirm(&mut held, &after);
        assert!(held[0].seen);
        // Seen lowered and now normal: someone else did that.
        assert_eq!(
            plan(&before, &BTreeSet::new(), &BTreeSet::new(), None, &held).forget,
            held
        );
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

    #[test]
    fn a_program_that_makes_sound_is_left_alone_and_raised_again() {
        let held = [lowered(1, Priority::Normal)];
        let processes = [process(1, "chrome.exe", 6), process(2, "zalo.exe", 8)];
        let on = programs(&["chrome.exe", "zalo.exe"]);
        let plan = plan(&processes, &on, &programs(&["chrome.exe"]), None, &held);
        assert_eq!(plan.raise, held);
        assert_eq!(plan.lower, [lowered(2, Priority::Normal)]);
    }

    fn placed(pid: u32, name: &str, path: &str) -> ProcessRow {
        ProcessRow {
            path: Some(path.into()),
            ..process(pid, name, 8)
        }
    }

    #[test]
    fn games_are_games_and_their_launchers_are_not() {
        let none = Told::default();
        let riot = |name: &str| placed(1, name, &format!(r"C:\Riot Games\x\{name}"));
        assert!(plays(&riot("League of Legends.exe"), &none));
        assert!(!plays(&riot("LeagueClientUx.exe"), &none));
        assert!(!plays(&riot("RiotClientServices.exe"), &none));
        let steam = |name: &str| {
            placed(
                1,
                name,
                &format!(r"E:\SteamLibrary\steamapps\common\x\{name}"),
            )
        };
        assert!(plays(&steam("eldenring.exe"), &none));
        assert!(!plays(&steam("wallpaper64.exe"), &none));
        assert!(plays(&process(1, "dnplayer.exe", 8), &none));
        assert!(!plays(&process(1, "chrome.exe", 8), &none));
        let told = Told {
            games: programs(&["mygame.exe"]),
            no_games: programs(&["tool.exe"]),
        };
        assert!(plays(&process(1, "MyGame.exe", 8), &told));
        assert!(plays(&steam("tool.exe"), &none) && !plays(&steam("tool.exe"), &told));
    }

    #[test]
    fn it_turns_on_with_the_game_and_off_when_the_game_ends() {
        let none = Told::default();
        let game = placed(7, "x.exe", r"D:\steamapps\common\x\x.exe");
        let chrome = process(1, "chrome.exe", 8);
        let both = [chrome.clone(), game];
        let mut auto = Auto::default();
        // Loading behind another window: not yet.
        assert!(!auto.sample(&both, &none, Some(1)));
        assert!(auto.sample(&both, &none, Some(7)));
        assert_eq!(auto.game(), Some("x.exe"));
        // Looking something up does not end it; the game's end does.
        assert!(auto.sample(&both, &none, Some(1)));
        assert!(!auto.sample(std::slice::from_ref(&chrome), &none, Some(1)));
        assert_eq!(auto.game(), None);
        // Turned off by hand: off for this game, on again for the next.
        assert!(auto.sample(&both, &none, Some(7)));
        auto.dismiss();
        assert!(!auto.sample(&both, &none, Some(7)));
        assert!(!auto.sample(std::slice::from_ref(&chrome), &none, Some(1)));
        assert!(auto.sample(&both, &none, Some(7)));
    }
}
