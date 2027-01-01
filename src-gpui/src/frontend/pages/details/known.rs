//! Two notices of the details pane (VietTask): what a well-known program is
//! (`argus_view_logic::known_programs`), and signs that one may not be what
//! it seems (`argus_view_logic::suspicion`). Both only tell.
use super::*;
use argus_core::i18n::{Locale, locale};
use argus_view_logic::{known_programs, suspicion};

impl Desktop {
    /// What the program is and whether ending it is a good idea. The texts
    /// are in Vietnamese only.
    pub(super) fn known_card(&self, process: &argus_core::ProcessRow) -> Option<AnyElement> {
        if locale() != Locale::ViVn {
            return None;
        }
        let known = known_programs::of(process)?;
        let p = self.nav.palette;
        let advice = match known.advice {
            known_programs::Advice::Keep => p.io,
            known_programs::Advice::Careful | known_programs::Advice::Ok => p.muted,
        };
        Some(
            div()
                .id("known-card")
                .mt(px(14.))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(6.))
                .border_1()
                .border_color(p.stroke)
                .bg(p.layer)
                .text_size(theme::font(12.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(icon("InfoIcon", p.accent).size(px(14.)).flex_shrink_0())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(theme::font(13.))
                                .font_weight(theme::LABEL_WEIGHT)
                                .text_color(p.ink)
                                .child(label("processes.known.title")),
                        ),
                )
                .child(div().mt(px(6.)).text_color(p.ink).child(known.text.clone()))
                .child(
                    div()
                        .mt(px(6.))
                        .text_color(advice)
                        .child(label(known.advice.key())),
                )
                .into_any_element(),
        )
    }

    /// The signs seen, each as a sentence, and what to do about them. For an
    /// app the members' signs are told together.
    pub(super) fn suspicion_card(
        &self,
        key: &str,
        members: &[&argus_core::ProcessRow],
    ) -> Option<AnyElement> {
        let mut told: Vec<suspicion::Reason> = Vec::new();
        for member in members {
            let found = match (&member.signature, self.held.signatures.get(key)) {
                // Checked for the pane only: the sample does not tell it.
                (None, Some(signature)) if members.len() == 1 => {
                    suspicion::reasons(&argus_core::ProcessRow {
                        signature: Some(std::sync::Arc::new(signature.clone())),
                        ..(*member).clone()
                    })
                }
                _ => suspicion::reasons(member),
            };
            for reason in found {
                if !told.contains(&reason) {
                    told.push(reason);
                }
            }
        }
        if told.is_empty() {
            return None;
        }
        let p = self.nav.palette;
        Some(
            div()
                .id("suspicion-card")
                .mt(px(14.))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(6.))
                .border_1()
                .border_color(p.io.opacity(0.35))
                .bg(p.io.opacity(0.07))
                .text_size(theme::font(12.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(icon("WarningIcon", p.io).size(px(14.)).flex_shrink_0())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(theme::font(13.))
                                .font_weight(theme::LABEL_WEIGHT)
                                .text_color(p.ink)
                                .child(label("processes.suspicion.title")),
                        ),
                )
                .children(told.into_iter().map(|reason| {
                    div()
                        .mt(px(6.))
                        .text_color(p.ink)
                        .child(label(reason.key()))
                }))
                .child(
                    div()
                        .mt(px(8.))
                        .text_color(p.muted)
                        .child(label("processes.suspicion.advice")),
                )
                .into_any_element(),
        )
    }
}
