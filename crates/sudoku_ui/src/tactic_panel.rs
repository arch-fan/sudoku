//! The tactic card shown in place of the number pad. It teaches one step in
//! three stages: the idea behind the technique → where it is on this board →
//! what it gives (with a button that applies it).

use gpui::{AnimationExt as _, Context, FontWeight, MouseButton, div, prelude::*, px};

use crate::anim::{self, ms};
use crate::app::{Metrics, SHEET_INSET, SudokuApp, TACTIC_STAGES};
use crate::assets::{Icon, icon};
use crate::theme::alpha;

impl SudokuApp {
    pub fn render_tactic_panel(&self, m: &Metrics, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *self.theme();
        let lang = self.lang();
        let t = self.t();
        let session = self.tactic.as_ref().expect("tactic panel without a tactic");
        let s = &session.step;
        let stage = session.stage;
        let last = stage + 1 == TACTIC_STAGES;
        let body = lang.tactic_text(s, stage);
        let primary_label: String = if last { lang.tactic_apply(s) } else { t.next.into() };
        let warm = theme.warm;
        let level = s.tactic.level();
        let level_color = match level {
            0 => theme.success,
            1 => theme.accent,
            2 => warm,
            _ => theme.wrong,
        };

        let dots = div().flex().gap_1p5().children((0..TACTIC_STAGES).map(|k| {
            div()
                .h(px(6.))
                .w(px(if k == stage { 18. } else { 6. }))
                .rounded_full()
                .bg(if k <= stage { theme.accent } else { theme.surface_hover })
        }));

        // Portrait: docked to the bottom edge. Where it also runs along the side
        // edges (phones), its bottom corners follow the display's rounded corners
        // (concentric: display radius minus the gap), and its content clears the
        // home indicator.
        let docked = !m.landscape;
        // In a browser tab the sheet is short (the toolbar takes the room below it):
        // tighter padding lets a three-line explanation fit without scrolling.
        let compact = docked && m.viewport.height - m.sheet_top < px(190.);
        let along_sides = m.viewport.width - m.board <= px(2.0 * SHEET_INSET + 2.0);
        let bottom_radius = if docked && along_sides && m.screen_radius > px(SHEET_INSET + 22.0) {
            m.screen_radius - px(SHEET_INSET)
        } else {
            px(22.)
        };
        let bottom_pad = if docked {
            (m.safe_bottom - px(SHEET_INSET)).max(px(0.)) + px(if compact { 10. } else { 14. })
        } else {
            px(12.)
        };

        div()
            .id("tactic-panel")
            .size_full()
            .px(if docked { px(20.) } else { px(16.) })
            .pt(if docked && !compact { px(16.) } else { px(12.) })
            .pb(bottom_pad)
            .rounded_t(px(if docked { 26. } else { 22. }))
            .rounded_b(bottom_radius)
            .bg(theme.surface)
            .border_1()
            .border_color(alpha(theme.accent, 0.35))
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(if compact { 4. } else { 6. }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            // header: icon, technique name, difficulty level, close
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .child(
                        div()
                            .size(px(28.))
                            .flex_none()
                            .rounded_full()
                            .bg(alpha(warm, 0.18))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(Icon::Bulb, px(16.), warm)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(lang.tactic_title(s)),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .px_2()
                                    .h(px(20.))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .bg(alpha(level_color, 0.16))
                                    .text_color(level_color)
                                    .child(lang.tactic_level(s)),
                            ),
                    )
                    .child(
                        div()
                            .id("tactic-close")
                            .size(px(28.))
                            .flex_none()
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.surface_hover))
                            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.tactic_close(cx)
                            }))
                            .child(icon(Icon::X, px(16.), theme.text_muted)),
                    ),
            )
            // explanation: slides in on every stage, scrolls if it's long
            .child(
                div()
                    .id("tactic-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .relative()
                            .text_size(px(14.))
                            .line_height(px(19.))
                            .text_color(theme.text)
                            .child(body)
                            .with_animation(
                                anim::id("tactic-body", stage, session.generation),
                                gpui::Animation::new(ms(320)).with_easing(anim::ease_out_cubic),
                                |d, t| d.left(px((1.0 - t) * 18.)).opacity(t),
                            ),
                    ),
            )
            // footer
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w(px(30.)).child(dots))
                    .when(stage > 0, |row| {
                        row.child(
                            div()
                                .id("tactic-back")
                                .size(px(36.))
                                .flex_none()
                                .rounded_xl()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .bg(theme.bg)
                                .hover(|s| s.bg(theme.surface_hover))
                                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.tactic_stage(-1, cx)
                                }))
                                .child(icon(Icon::Back, px(18.), theme.text_muted)),
                        )
                    })
                    .child(
                        div()
                            .id("tactic-next")
                            .min_w_0()
                            .flex_shrink(1.)
                            .overflow_hidden()
                            .px_4()
                            .h(px(36.))
                            .rounded_xl()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .cursor_pointer()
                            .bg(theme.accent)
                            .text_color(theme.accent_text)
                            .font_weight(FontWeight::SEMIBOLD)
                            .hover(|s| s.opacity(0.9))
                            .active(|s| s.opacity(0.7))
                            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.tactic_stage(1, cx)
                            }))
                            .child(div().min_w_0().truncate().child(primary_label))
                            .child(icon(if last { Icon::Check } else { Icon::Arrow }, px(16.), theme.accent_text)),
                    ),
            )
            .with_animation(
                anim::id("tactic-card", 0, 0),
                gpui::Animation::new(ms(380)).with_easing(anim::ease_out_back),
                |d, t| d.relative().top(px((1.0 - t) * 40.)).opacity(t.clamp(0.0, 1.0)),
            )
    }
}
