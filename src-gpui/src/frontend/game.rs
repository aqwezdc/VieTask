//! Game mode's controls (VieTask; `crate::game_mode`): the button in the
//! process page's bar, a process's menu item, and the list of programs. The
//! list's card is in the settings (`pages/settings/game.rs`).
use super::layout::anchor_probe;
use super::*;
use argus_view_logic::game_mode::{
    AUTO, GAMES, LIMIT, NO_GAMES, PROGRAMS, Told, allowed, allowed_name, plays,
};

/// The button's anchor; tests reach it there (`clickAnchor`).
const GAME: &str = "toolbar-game";

impl Desktop {
    /// The programs game mode lowers, as added.
    pub(in crate::frontend) fn game_programs(&self) -> Vec<String> {
        let mut programs: Vec<String> = self.prefs.get(PROGRAMS, Vec::new());
        programs.retain(|name| allowed_name(name));
        programs
    }

    /// Turns game mode on or off. Without a program to lower it has nothing
    /// to do: the list comes first.
    pub(in crate::frontend) fn set_game_mode(
        &mut self,
        on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let programs = self.game_programs();
        if on && programs.is_empty() {
            self.locate_setting("rules", "gameMode", window, cx);
            cx.notify();
            return;
        }
        crate::game_mode::set(self.game_choice(on), !on, self.snapshot.clone());
        cx.notify();
    }

    fn game_choice(&self, on: bool) -> crate::game_mode::Choice {
        crate::game_mode::Choice {
            on,
            auto: self.game_auto(),
            programs: lower(self.game_programs()),
            told: self.games_told(),
        }
    }

    pub(in crate::frontend) fn game_auto(&self) -> bool {
        self.prefs.get(AUTO, false)
    }

    /// Takes up a change to the choices: what was turned on by hand stays.
    pub(in crate::frontend) fn apply_game_mode(&self) {
        let on = crate::game_mode::by_hand() && !self.game_programs().is_empty();
        crate::game_mode::set(self.game_choice(on), false, self.snapshot.clone());
    }

    /// Has it turn on by itself while a game runs, or no longer. Without any
    /// program to lower, the running ones it would offer are taken: they are
    /// listed above the switch and can be removed there.
    pub(in crate::frontend) fn set_game_auto(&mut self, on: bool, cx: &mut Context<Self>) {
        if on && self.game_programs().is_empty() {
            let offers = self.game_offers(&[]);
            self.set_game_programs(&offers, true, cx);
        }
        self.prefs.set(AUTO, on);
        self.apply_game_mode();
        cx.notify();
    }

    pub(in crate::frontend) fn games_told(&self) -> Told {
        Told {
            games: lower(self.prefs.get(GAMES, Vec::new())),
            no_games: lower(self.prefs.get(NO_GAMES, Vec::new())),
        }
    }

    /// Takes `name` for a game, or for none.
    pub(in crate::frontend) fn set_game_told(
        &mut self,
        name: &str,
        game: bool,
        cx: &mut Context<Self>,
    ) {
        for (key, has) in [(GAMES, game), (NO_GAMES, !game)] {
            let mut names: Vec<String> = self.prefs.get(key, Vec::new());
            names.retain(|had| !had.eq_ignore_ascii_case(name));
            if has && names.len() < LIMIT {
                names.push(name.to_owned());
            }
            self.prefs.set(key, &names);
        }
        self.apply_game_mode();
        cx.notify();
    }

    /// A process row's menu item while game mode turns on by itself: whether
    /// the program is a game.
    pub(in crate::frontend) fn game_told_menu_item(
        &self,
        members: &[&argus_core::ProcessRow],
    ) -> Option<MenuItem> {
        let [process] = members else { return None };
        if !self.game_auto() || process.session_id == 0 || process.windows_process {
            return None;
        }
        let game = plays(process, &self.games_told());
        let text = if game {
            "processes.game.noGame"
        } else {
            "processes.game.isGame"
        };
        Some(
            MenuItem::new(
                label(text),
                FrontendAction::GameTold(process.name.to_string(), !game),
            )
            .icon("PlayIcon"),
        )
    }

    /// Adds `names` to the programs, or with false removes them; a change
    /// while game mode is on holds at once.
    pub(in crate::frontend) fn set_game_programs(
        &mut self,
        names: &[String],
        keep: bool,
        cx: &mut Context<Self>,
    ) {
        let mut programs = self.game_programs();
        for name in names {
            let known = programs.iter().any(|had| had.eq_ignore_ascii_case(name));
            if keep && !known && allowed_name(name) && programs.len() < LIMIT {
                programs.push(name.clone());
            } else if !keep {
                programs.retain(|had| !had.eq_ignore_ascii_case(name));
            }
        }
        self.prefs.set(PROGRAMS, &programs);
        // The last program removed: nothing is left to do.
        if crate::game_mode::on() || self.game_auto() {
            self.apply_game_mode();
        }
        cx.notify();
    }

    /// What game mode does now, in a sentence.
    pub(in crate::frontend) fn game_status(&self) -> String {
        if !crate::game_mode::on() {
            return label("processes.game.off");
        }
        let now = crate::game_mode::status().unwrap_or_default();
        let mut status = tr!("processes.game.active", count = now.lowered);
        let mut add = |more: String| {
            status.push(' ');
            status.push_str(&more);
        };
        if let Some(game) = now.game {
            add(tr!("processes.game.playing", name = game));
        }
        if !now.spared.is_empty() {
            add(tr!("processes.game.spared", names = now.spared.join(", ")));
        }
        if now.refused > 0 {
            add(tr!("processes.game.refused", count = now.refused));
        }
        status
    }

    /// The button in the process page's bar, lit while game mode is on.
    pub(in crate::frontend) fn game_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.nav.palette;
        let on = crate::game_mode::on();
        let title = label(if on {
            "processes.game.turnOff"
        } else {
            "processes.game.turnOn"
        });
        let tip = if on {
            format!("{title}\n{}", self.game_status())
        } else {
            format!("{title}\n{}", label("processes.game.hint"))
        };
        // Whether it would come on without a click.
        let tip = format!(
            "{tip}\n{}",
            label(if self.game_auto() {
                "processes.game.autoOn"
            } else {
                "processes.game.autoOff"
            })
        );
        div()
            .relative()
            .flex_shrink_0()
            .child(
                self.tool_button(
                    GAME,
                    "",
                    Some("GameIcon"),
                    FrontendAction::GameMode(!on),
                    on,
                    cx,
                )
                .selected(on)
                .when(on, |b| b.bg(p.accent.opacity(0.14)).border_color(p.accent))
                .accessibility_label(title)
                .tooltip(move |window, cx| {
                    widgets::wrapping_tooltip(tip.clone().into(), px(320.), window, cx)
                }),
            )
            .child(anchor_probe(GAME, self.nav.anchors.clone()))
            .into_any_element()
    }

    /// A process row's menu item: whether game mode lowers its program. None
    /// for one it may not touch.
    pub(in crate::frontend) fn game_menu_item(
        &self,
        members: &[&argus_core::ProcessRow],
    ) -> Option<MenuItem> {
        let mut names: Vec<String> = Vec::new();
        for member in members.iter().filter(|member| allowed(member)) {
            if !names.iter().any(|n| n.eq_ignore_ascii_case(&member.name)) {
                names.push(member.name.to_string());
            }
        }
        if names.is_empty() {
            return None;
        }
        let programs = self.game_programs();
        let has = |name: &String| programs.iter().any(|had| had.eq_ignore_ascii_case(name));
        let item = if names.iter().all(has) {
            MenuItem::new(
                label("processes.game.removeProcess"),
                FrontendAction::GameProgram(names, false),
            )
        } else {
            let full = programs.len() + names.len() > LIMIT;
            MenuItem::new(
                label("processes.game.addProcess"),
                FrontendAction::GameProgram(names, true),
            )
            .disabled(full)
        };
        Some(item.icon("GameIcon"))
    }
}

fn lower(names: Vec<String>) -> std::collections::BTreeSet<String> {
    names.iter().map(|name| name.to_lowercase()).collect()
}
