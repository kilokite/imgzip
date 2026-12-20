use crate::app::ImgZipApp;
use crate::model::{format_bytes, format_multiplier};
use crate::theme::IdeaPalette;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

impl ImgZipApp {
    /// Borderless IntelliJ IDEA Islands Status Bar (26px) — pure status, progress & telemetry.
    pub fn render_statusbar(&self, p: &IdeaPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let prog = &self.progress_snapshot;
        let frac = prog.fraction();

        let visible_len = self.cached_visible_indices.len();
        let archive_telemetry = self.archive.as_ref().map(|a| {
            let count_part = if visible_len != a.stats.photo_count {
                format!("显示 {visible_len} / {} 张", a.stats.photo_count)
            } else {
                format!("{} 张", a.stats.photo_count)
            };
            format!(
                "{count_part} · {} → {}（{}）",
                format_bytes(a.stats.original_total_bytes),
                format_bytes(a.stats.archive_total_bytes),
                format_multiplier(a.stats.original_total_bytes, a.stats.archive_total_bytes),
            )
        });

        div()
            .h(px(26.0))
            .w_full()
            .px(px(12.0))
            .bg(p.canvas)
            .flex()
            .items_center()
            .justify_between()
            .text_size(px(11.0))
            .text_color(p.text_muted)
            // Left: Live progress bar when active, or clickable status log toggle
            .child(if prog.active {
                let pct_text = if prog.total > 0 {
                    format!(
                        "{} · {}/{} ({:.0}%)",
                        prog.phase_label,
                        prog.completed,
                        prog.total,
                        frac * 100.0
                    )
                } else {
                    format!("{} · {}", prog.title, prog.phase_label)
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().size(px(7.0)).rounded(px(99.0)).bg(p.accent))
                    .child(div().text_color(p.text_bright).child(pct_text))
                    .child(
                        div()
                            .w(px(140.0))
                            .h(px(5.0))
                            .rounded(px(99.0))
                            .bg(p.surface)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(if prog.total > 0 { frac.max(0.05) } else { 0.4 }))
                                    .rounded(px(99.0))
                                    .bg(p.accent),
                            ),
                    )
                    .when(!prog.current_item.is_empty(), |el| {
                        el.child(
                            div()
                                .max_w(px(240.0))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_color(p.text_subtle)
                                .child(prog.current_item.clone()),
                        )
                    })
                    .into_any_element()
            } else {
                div()
                    .id("status-open-console")
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.text_color(p.text_bright))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_bottom_island = !this.show_bottom_island;
                        if this.show_bottom_island {
                            this.unread_console_error = false;
                        }
                        cx.notify();
                    }))
                    .child(div().size(px(6.5)).rounded(px(99.0)).bg(
                        if self.unread_console_error {
                            p.danger
                        } else {
                            p.run_green
                        },
                    ))
                    .child(
                        div()
                            .max_w(px(540.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(self.status_message.clone()),
                    )
                    .into_any_element()
            })
            // Right: Selection count + Archive telemetry + Format version pill
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .when(!self.checked_entries.is_empty(), |el| {
                        el.child(
                            div()
                                .text_color(p.accent)
                                .font_weight(FontWeight::MEDIUM)
                                .child(format!("已勾选 {} 项", self.checked_entries.len())),
                        )
                    })
                    .when_some(archive_telemetry, |el, text| el.child(text))
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded(px(4.0))
                            .bg(p.surface)
                            .text_size(px(10.5))
                            .text_color(p.text_subtle)
                            .child("IMGZ v1 · AV1"),
                    ),
            )
    }
}
