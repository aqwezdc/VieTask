//! Smoothing Windows (VieTask): the gliding wheel, and the taskbar's
//! background and place of its buttons. All off until turned on here.
use super::super::section_rail::SectionCard;
use super::*;
use argus_view_logic::smoothing::{CENTRE, DIM, LEVEL, Level, RIPPLE, SCROLL, TASKBAR, Taskbar};

impl Desktop {
    pub(super) fn smooth_cards(
        &self,
        cards: &mut Vec<SectionCard>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cards.push(self.smooth_wheel_card(window, cx));
        cards.push(self.smooth_switch(
            RIPPLE,
            "RippleIcon",
            (
                label("settings.smooth.ripple.title"),
                label("settings.smooth.ripple.desc"),
            ),
            true,
            window,
            cx,
        ));
        let drawn = crate::smooth::taskbar_supported();
        let desc = |key: &str| {
            if drawn {
                label(key)
            } else {
                format!("{} {}", label(key), label("settings.smooth.only10"))
            }
        };
        let look = Taskbar::of(&self.prefs.get(TASKBAR, String::new()));
        let looks = self.segments(
            "setting-smoothTaskbar",
            Taskbar::ALL
                .into_iter()
                .map(|choice| {
                    (
                        label(&format!("settings.smooth.taskbar.{}", choice.key())),
                        None,
                        FrontendAction::Preference(TASKBAR.into(), json!(choice.key())),
                        choice == look,
                    )
                })
                .collect(),
            cx,
        );
        let title = label("settings.smooth.taskbar.title");
        let text = desc("settings.smooth.taskbar.desc");
        cards.push(SectionCard::new(
            self.setting(
                "smoothTaskbar",
                self.glyph("TaskbarIcon"),
                title.clone(),
                Some(text.clone().into_any_element()),
                // Black on the wallpaper is hard to read.
                (drawn && look == Taskbar::Clear && crate::smooth::dark_text())
                    .then(|| label("settings.health.darkOnClear.text").into_any_element()),
                if drawn { vec![looks] } else { Vec::new() },
            ),
            [title, text],
        ));
        for (key, glyph, name, usable) in [
            (DIM, "ThemeIcon", "dim", drawn && look != Taskbar::Own),
            (CENTRE, "CentreIcon", "centre", drawn),
        ] {
            let texts = (
                label(&format!("settings.smooth.{name}.title")),
                desc(&format!("settings.smooth.{name}.desc")),
            );
            cards.push(self.smooth_switch(key, glyph, texts, usable, window, cx));
        }
    }

    /// A card with one switch; off and grey where it cannot be used.
    fn smooth_switch(
        &self,
        key: &'static str,
        glyph: &str,
        (title, desc): (String, String),
        usable: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> SectionCard {
        let switch = self.toggle(
            key,
            title.clone(),
            usable && self.prefs.get(key, false),
            !usable,
            move |this, on, window, cx| this.preference(key, json!(on), window, cx),
            window,
            cx,
        );
        SectionCard::new(
            self.setting(
                key,
                self.glyph(glyph),
                title.clone(),
                Some(desc.clone().into_any_element()),
                None,
                vec![switch],
            ),
            [title, desc],
        )
    }

    fn smooth_wheel_card(&self, window: &mut Window, cx: &mut Context<Self>) -> SectionCard {
        let p = self.nav.palette;
        let on = self.smooth_scroll();
        let title = label("settings.smooth.scroll.title");
        let desc = label("settings.smooth.scroll.desc");
        let switch = self.toggle(
            SCROLL,
            title.clone(),
            on,
            false,
            |this, on, window, cx| this.preference(SCROLL, json!(on), window, cx),
            window,
            cx,
        );
        let muted = |text: String| {
            div()
                .text_size(theme::font(12.))
                .text_color(p.muted)
                .child(text)
        };
        let mut body = div()
            .pt(px(10.))
            .pl(px(cards::BODY_INDENT))
            .flex()
            .flex_col()
            .gap(px(8.));
        if crate::smooth::failed() {
            body = body.child(
                div()
                    .text_size(theme::font(12.))
                    .text_color(p.danger)
                    .child(label("settings.smooth.failed")),
            );
        }
        let skips = self.smooth_skips();
        if on {
            let level = Level::of(&self.prefs.get(LEVEL, String::new()));
            let levels = self.segments(
                "setting-smoothLevel",
                Level::ALL
                    .into_iter()
                    .map(|choice| {
                        (
                            label(&format!("settings.smooth.level.{}", choice.key())),
                            None,
                            FrontendAction::Preference(LEVEL.into(), json!(choice.key())),
                            choice == level,
                        )
                    })
                    .collect(),
                cx,
            );
            body = body
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(muted(label("settings.smooth.level.title")))
                        .child(levels),
                )
                .child(muted(label(if skips.is_empty() {
                    "settings.smooth.skip.none"
                } else {
                    "settings.smooth.skip.list"
                })));
            if !skips.is_empty() {
                let chips: Vec<AnyElement> = skips
                    .iter()
                    .map(|name| {
                        let names = vec![name.clone()];
                        self.btn_small(
                            format!("smooth-skip-{name}"),
                            name.clone(),
                            Some("DismissIcon"),
                            Tone::Ghost,
                        )
                        .accessibility_label(tr!("settings.game.remove", name = name.clone()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_smooth_skip(&names, false, cx);
                        }))
                        .into_any_element()
                    })
                    .collect();
                body = body.child(div().flex().flex_wrap().gap(px(6.)).children(chips));
            }
        }
        let element = self.setting_frame(
            "smoothScroll",
            self.glyph("SmoothIcon"),
            title.clone(),
            Some(desc.clone().into_any_element()),
            None,
            vec![switch],
            (on || crate::smooth::failed()).then(|| body.into_any_element()),
        );
        SectionCard::new(element, [title, desc])
    }
}
