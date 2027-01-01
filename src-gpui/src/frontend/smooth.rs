//! Smoothing Windows, the interface's side (VieTask; `crate::smooth`): what
//! the preferences ask for, and a process's menu item. The cards are in the
//! settings (`pages/settings/smooth.rs`).
use super::*;
use argus_view_logic::smoothing::{
    CENTRE, DIM, LEVEL, LIMIT, Level, Orders, RIPPLE, SCROLL, SKIP, TASKBAR, Taskbar,
};

impl Desktop {
    pub(in crate::frontend) fn smooth_scroll(&self) -> bool {
        self.prefs.get(SCROLL, false)
    }

    /// The programs whose wheel is left alone, as added.
    pub(in crate::frontend) fn smooth_skips(&self) -> Vec<String> {
        self.prefs.get(SKIP, Vec::new())
    }

    /// Has the helper do what the preferences say: at start, and after each
    /// change.
    pub(in crate::frontend) fn apply_smoothing(&self) {
        let level = Level::of(&self.prefs.get(LEVEL, String::new()));
        let drawn = crate::smooth::taskbar_supported();
        crate::smooth::set(Orders {
            scroll: self.smooth_scroll().then_some(level),
            skip: self
                .smooth_skips()
                .iter()
                .map(|name| name.to_lowercase())
                .collect(),
            game_runs: false,
            taskbar: self.taskbar_look(),
            centre: drawn && self.prefs.get(CENTRE, false),
            dim: self.prefs.get(DIM, false),
            ripple: self.prefs.get(RIPPLE, false),
        });
    }

    /// The taskbar's look as chosen, Windows' own where it cannot be changed.
    pub(in crate::frontend) fn taskbar_look(&self) -> Taskbar {
        if crate::smooth::taskbar_supported() {
            Taskbar::of(&self.prefs.get(TASKBAR, String::new()))
        } else {
            Taskbar::Own
        }
    }

    /// Leaves the wheel alone in these programs, or with false smooths it
    /// there again.
    pub(in crate::frontend) fn set_smooth_skip(
        &mut self,
        names: &[String],
        skip: bool,
        cx: &mut Context<Self>,
    ) {
        let mut skips = self.smooth_skips();
        for name in names {
            let has = skips.iter().any(|had| had.eq_ignore_ascii_case(name));
            if skip && !has && skips.len() < LIMIT {
                skips.push(name.clone());
            } else if !skip {
                skips.retain(|had| !had.eq_ignore_ascii_case(name));
            }
        }
        self.prefs.set(SKIP, &skips);
        self.apply_smoothing();
        cx.notify();
    }

    /// A process row's menu item while the wheel is smoothed: whether it is
    /// in this program.
    pub(in crate::frontend) fn smooth_menu_item(
        &self,
        members: &[&argus_core::ProcessRow],
    ) -> Option<MenuItem> {
        if !self.smooth_scroll() {
            return None;
        }
        let mut names: Vec<String> = Vec::new();
        for member in members.iter().filter(|member| !member.windows_process) {
            if !names.iter().any(|n| n.eq_ignore_ascii_case(&member.name)) {
                names.push(member.name.to_string());
            }
        }
        if names.is_empty() {
            return None;
        }
        let skips = self.smooth_skips();
        let skipped = names
            .iter()
            .all(|name| skips.iter().any(|had| had.eq_ignore_ascii_case(name)));
        let text = if skipped {
            "processes.smooth.again"
        } else {
            "processes.smooth.skip"
        };
        Some(
            MenuItem::new(label(text), FrontendAction::SmoothSkip(names, !skipped))
                .icon("SmoothIcon"),
        )
    }
}
