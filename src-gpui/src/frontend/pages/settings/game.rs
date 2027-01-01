//! Game mode (VieTask): the switch, the programs it lowers, and running ones
//! it could. Nothing is chosen for the user.
use super::super::section_rail::SectionCard;
use super::*;
use argus_view_logic::{game_mode, known_programs};
use std::collections::BTreeMap;

/// At most this many running programs are offered.
const OFFERED: usize = 10;

impl Desktop {
    pub(super) fn game_setting(&self, window: &mut Window, cx: &mut Context<Self>) -> SectionCard {
        let p = self.nav.palette;
        let title = label("settings.game.title");
        let desc = label("settings.game.desc");
        let programs = self.game_programs();
        let on = crate::game_mode::on();
        let switch = self.toggle(
            "game-mode",
            title.clone(),
            on,
            programs.is_empty(),
            |this, on, window, cx| this.set_game_mode(on, window, cx),
            window,
            cx,
        );
        let chip = |name: &str, keep: bool, cx: &mut Context<Self>| {
            let names = vec![name.to_owned()];
            let (id, glyph) = if keep {
                (format!("game-add-{name}"), "PlusIcon")
            } else {
                (format!("game-remove-{name}"), "DismissIcon")
            };
            let named = if keep {
                tr!("settings.game.add", name = name)
            } else {
                tr!("settings.game.remove", name = name)
            };
            self.btn_small(id, name.to_owned(), Some(glyph), Tone::Ghost)
                .accessibility_label(named)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_game_programs(&names, keep, cx);
                }))
                .into_any_element()
        };
        let heading = |text: String| {
            div()
                .text_size(theme::font(12.))
                .text_color(p.muted)
                .child(text)
        };
        let line = || div().flex().flex_wrap().gap(px(6.));
        let offered = self.game_offers(&programs);
        let mut body = div()
            .pt(px(10.))
            .pl(px(cards::BODY_INDENT))
            .flex()
            .flex_col()
            .gap(px(8.));
        if on {
            body = body.child(heading(self.game_status()));
        }
        if programs.is_empty() {
            body = body.child(heading(label("settings.game.none")));
        } else {
            let chips: Vec<AnyElement> =
                programs.iter().map(|name| chip(name, false, cx)).collect();
            body = body
                .child(heading(label("settings.game.list")))
                .child(line().children(chips));
        }
        if !offered.is_empty() {
            let chips: Vec<AnyElement> = offered.iter().map(|name| chip(name, true, cx)).collect();
            body = body
                .child(heading(label("settings.game.offers")))
                .child(line().children(chips));
        }
        let element = self.setting_frame(
            "gameMode",
            self.glyph("GameIcon"),
            title.clone(),
            Some(desc.clone().into_any_element()),
            None,
            vec![switch],
            Some(body.into_any_element()),
        );
        let terms: Vec<String> = [title, desc].into_iter().chain(programs).collect();
        SectionCard::new(element, terms)
    }

    /// The switch that turns it on by itself while a game runs.
    pub(super) fn game_auto_setting(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> SectionCard {
        let title = label("settings.game.auto.title");
        let desc = label("settings.game.auto.desc");
        let switch = self.toggle(
            game_mode::AUTO,
            title.clone(),
            self.game_auto(),
            false,
            |this, on, _, cx| this.set_game_auto(on, cx),
            window,
            cx,
        );
        SectionCard::new(
            self.setting(
                "gameAuto",
                self.glyph("PlayIcon"),
                title.clone(),
                Some(desc.clone().into_any_element()),
                None,
                vec![switch],
            ),
            [title, desc],
        )
    }

    /// Running programs that usually need not run beside a game, by name.
    pub(in crate::frontend) fn game_offers(&self, programs: &[String]) -> Vec<String> {
        let Some(snapshot) = self.snapshot.as_ref() else {
            return Vec::new();
        };
        let mut offers: BTreeMap<String, String> = BTreeMap::new();
        for process in &snapshot.processes {
            if known_programs::of(process).is_some_and(|known| known.background)
                && game_mode::allowed(process)
                && !programs
                    .iter()
                    .any(|had| had.eq_ignore_ascii_case(&process.name))
            {
                offers
                    .entry(process.name.to_lowercase())
                    .or_insert_with(|| process.name.to_string());
            }
        }
        offers.into_values().take(OFFERED).collect()
    }
}
