//! "Check this computer" (VieTask; `argus_view_logic::health`): a button, and
//! a card for each thing found with what to do about it. Windows' own page
//! opens for the change; nothing is changed here.
use super::super::section_rail::SectionCard;
use super::*;
use argus_view_logic::health::{Finding, samples};
use argus_view_logic::smoothing::Taskbar;

/// What the last check found, and whether one runs.
#[derive(Default)]
pub(in crate::frontend) struct HealthCheck {
    found: Option<Vec<Finding>>,
    running: bool,
}

impl Desktop {
    fn check_health(&mut self, cx: &mut Context<Self>) {
        if self.health.running {
            return;
        }
        if self.options.fixture.is_some() {
            self.health.found = Some(samples());
            cx.notify();
            return;
        }
        self.health.running = true;
        let snapshot = self.snapshot.clone();
        let clear = self.taskbar_look() == Taskbar::Clear;
        let check = cx
            .background_executor()
            .spawn(async move { crate::health::check(snapshot.as_deref(), clear) });
        cx.spawn(async move |this, cx| {
            let found = check.await;
            let _ = this.update(cx, |this, cx| {
                this.health.running = false;
                this.health.found = Some(found);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn health_cards(&self, cards: &mut Vec<SectionCard>, cx: &mut Context<Self>) {
        let title = label("settings.health.title");
        let desc = match &self.health.found {
            Some(found) if found.is_empty() => label("settings.health.fine"),
            Some(found) => tr!("settings.health.found", count = found.len()),
            None => label("settings.health.desc"),
        };
        let button = self
            .btn_small(
                "health-check",
                label(if self.health.running {
                    "settings.health.running"
                } else {
                    "settings.health.check"
                }),
                Some("SearchIcon"),
                Tone::Ghost,
            )
            .disabled(self.health.running)
            .on_click(cx.listener(|this, _, _, cx| this.check_health(cx)));
        cards.push(SectionCard::new(
            self.setting(
                "health",
                self.glyph("PulseIcon"),
                title.clone(),
                Some(desc.clone().into_any_element()),
                None,
                vec![self.anchored("health-check", button)],
            ),
            [title, desc],
        ));
        for finding in self.health.found.iter().flatten() {
            cards.push(self.finding_card(finding, cx));
        }
    }

    fn finding_card(&self, finding: &Finding, cx: &mut Context<Self>) -> SectionCard {
        let p = self.nav.palette;
        let key = finding.kind.key();
        let title = label(&format!("settings.health.{key}.title"));
        let text = argus_core::i18n::format(
            &format!("settings.health.{key}.text"),
            &[("a", &finding.a), ("b", &finding.b)],
        );
        let (glyph, color) = if finding.kind.urgent() {
            ("WarningIcon", p.danger)
        } else {
            ("TipIcon", p.accent)
        };
        let id = format!("health-{key}");
        let open = finding.kind.page().map(|page| {
            self.btn_small(
                format!("{id}-open"),
                label("settings.health.open"),
                Some("ExternalIcon"),
                Tone::Ghost,
            )
            .on_click(cx.listener(move |_, _, _, cx| {
                // Off the interface thread: Windows may take its time.
                cx.background_executor()
                    .spawn(async move {
                        if let Err(error) = crate::shell::open_url(page) {
                            log::warn!("health: {page}: {error}");
                        }
                    })
                    .detach();
            }))
            .into_any_element()
        });
        SectionCard::new(
            self.setting(
                &id,
                icon(glyph, color).size(px(20.)).into_any_element(),
                title.clone(),
                Some(text.clone().into_any_element()),
                None,
                open.into_iter().collect(),
            ),
            [title, text],
        )
    }
}
