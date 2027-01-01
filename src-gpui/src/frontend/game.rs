//! Game mode's controls (VietTask; `crate::game_mode`): the button in the
//! process page's bar, a process's menu item, and the list of programs. The
//! list's card is in the settings (`pages/settings/game.rs`).
use super::layout::anchor_probe;
use super::*;
use argus_view_logic::game_mode::{LIMIT, PROGRAMS, allowed, allowed_name};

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
        crate::game_mode::set(on, &programs, self.snapshot.clone());
        cx.notify();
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
        if crate::game_mode::on() {
            // The last program removed: nothing is left to do.
            crate::game_mode::set(!programs.is_empty(), &programs, self.snapshot.clone());
        }
        cx.notify();
    }

    /// What game mode does now, in a sentence.
    pub(in crate::frontend) fn game_status(&self) -> String {
        if !crate::game_mode::on() {
            return label("processes.game.off");
        }
        let (lowered, refused) = crate::game_mode::counts();
        let status = tr!("processes.game.active", count = lowered);
        if refused == 0 {
            status
        } else {
            format!(
                "{status} {}",
                tr!("processes.game.refused", count = refused)
            )
        }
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
