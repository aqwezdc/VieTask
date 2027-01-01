//! Game mode (VieTask): the switch, the programs it lowers, and running ones
//! it could. Nothing is chosen for the user.
use super::super::section_rail::SectionCard;
use super::*;
use argus_view_logic::{game_mode, known_programs};
use std::collections::BTreeMap;

/// At most this many running programs are offered.
const OFFERED: usize = 10;
/// And at most this many of the others that run.
const OTHERS: usize = 40;

/// A program that runs: one of its processes, and how many there are.
struct Running<'a> {
    process: &'a argus_core::ProcessRow,
    count: usize,
}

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
        let running = self.running_programs();
        let offered = self.game_offers(&programs);
        let mut body = div()
            .pt(px(10.))
            .pl(px(cards::BODY_INDENT))
            .flex()
            .flex_col()
            .gap(px(8.));
        let heading = |text: String| {
            div()
                .text_size(theme::font(12.))
                .text_color(p.ink)
                .child(text)
        };
        if on {
            body = body.child(heading(self.game_status()).text_color(p.muted));
        }
        if programs.is_empty() {
            body = body.child(heading(label("settings.game.none")).text_color(p.muted));
        } else {
            body = body
                .child(heading(tr!("settings.game.list", count = programs.len())))
                .child(self.game_list(&programs, &running, false, cx));
        }
        if !offered.is_empty() {
            body = body
                .child(heading(label("settings.game.offers")).pt(px(6.)))
                .child(self.game_list(&offered, &running, true, cx));
        }
        // Every other program that runs, to choose from.
        let others: Vec<String> = running
            .values()
            .map(|program| program.process.name.to_string())
            .filter(|name| {
                !programs
                    .iter()
                    .chain(&offered)
                    .any(|had| had.eq_ignore_ascii_case(name))
            })
            .take(OTHERS)
            .collect();
        if !others.is_empty() {
            let open = self.game_others;
            body = body.child(
                div().flex().pt(px(2.)).child(
                    self.btn_small(
                        "game-others",
                        if open {
                            label("settings.game.othersHide")
                        } else {
                            tr!("settings.game.othersShow", count = others.len())
                        },
                        Some(if open { "ChevronUp" } else { "ChevronDown" }),
                        Tone::Plain,
                    )
                    .aria_expanded(open)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.game_others = !this.game_others;
                        cx.notify();
                    })),
                ),
            );
            if open {
                body = body.child(self.game_list(&others, &running, true, cx));
            }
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

    /// The running programs game mode may lower, by name in lower case.
    fn running_programs(&self) -> BTreeMap<String, Running<'_>> {
        let mut running: BTreeMap<String, Running> = BTreeMap::new();
        let told = self.games_told();
        for process in self.snapshot.iter().flat_map(|now| &now.processes) {
            if !game_mode::allowed(process) || game_mode::plays(process, &told) {
                continue;
            }
            running
                .entry(process.name.to_lowercase())
                .and_modify(|program| program.count += 1)
                .or_insert(Running { process, count: 1 });
        }
        running
    }

    /// `names` one below the other: icon, name, how many processes, what
    /// game mode does with it now, and a button to add or remove it.
    fn game_list(
        &self,
        names: &[String],
        running: &BTreeMap<String, Running>,
        add: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.nav.palette;
        let on = crate::game_mode::on();
        let now = crate::game_mode::status().unwrap_or_default();
        let rows = names.iter().enumerate().map(|(index, name)| {
            let key = name.to_lowercase();
            let program = running.get(&key);
            let title = program
                .and_then(|program| program.process.description.as_deref())
                .filter(|text| !text.trim().is_empty())
                .unwrap_or(name)
                .to_owned();
            let detail = match program {
                Some(program) => format!(
                    "{name} · {}",
                    tr!("settings.game.processes", count = program.count)
                ),
                None => name.clone(),
            };
            // What is done with it, in the colour of something that happens
            // now or of a mere remark.
            let (state, lively) = if add {
                (None, false)
            } else if program.is_none() {
                (Some("settings.game.state.closed"), false)
            } else if !on {
                (Some("settings.game.state.waiting"), false)
            } else if now.programs.contains(&key) {
                (Some("settings.game.state.lowered"), true)
            } else if now.spared.contains(&key) {
                (Some("settings.game.state.spared"), true)
            } else if now.front.as_ref() == Some(&key) {
                (Some("settings.game.state.front"), false)
            } else {
                (Some("settings.game.state.low"), false)
            };
            let (id, text, glyph, named) = if add {
                (
                    format!("game-add-{key}"),
                    "settings.game.addShort",
                    "PlusIcon",
                    tr!("settings.game.add", name = name),
                )
            } else {
                (
                    format!("game-remove-{key}"),
                    "settings.game.removeShort",
                    "DismissIcon",
                    tr!("settings.game.remove", name = name),
                )
            };
            let button = self
                .btn_small(id, label(text), Some(glyph), Tone::Plain)
                .flex_shrink_0()
                .accessibility_label(named)
                .on_click(cx.listener({
                    let names = vec![name.clone()];
                    move |this, _, _, cx| this.set_game_programs(&names, add, cx)
                }));
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(10.))
                .py(px(6.))
                .when(index > 0, |row| row.border_t_1().border_color(p.stroke))
                .child(self.process_icon(program.map(|program| program.process), 20., cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().child(title))
                        .child(
                            div()
                                .truncate()
                                .text_size(theme::font(12.))
                                .text_color(p.muted)
                                .child(detail),
                        ),
                )
                .children(state.map(|state| {
                    div()
                        .flex_shrink_0()
                        .text_size(theme::font(12.))
                        .text_color(if lively { p.accent } else { p.muted })
                        .child(label(state))
                }))
                .child(button)
        });
        let rows: Vec<_> = rows.collect();
        div()
            .flex()
            .flex_col()
            .rounded(px(6.))
            .border_1()
            .border_color(p.stroke)
            .overflow_hidden()
            .text_size(theme::font(13.))
            .text_color(p.ink)
            .children(rows)
            .into_any_element()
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
