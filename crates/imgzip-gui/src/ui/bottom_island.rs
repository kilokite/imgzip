use crate::app::ImgZipApp;
use crate::assets::icons;
use crate::model::LogLevel;
use crate::theme::IdeaPalette;
use crate::ui::{badge_pill, icon_svg, island_container};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::*;
use std::ops::Range;

impl ImgZipApp {
    /// Bottom IntelliJ IDEA `Run / Build Output` Console Island (virtualized via `uniform_list`).
    pub fn render_bottom_island(&self, p: &IdeaPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let log_count = self.logs.len();

        island_container(p, p.tool_island_bg)
            .child(
                div()
                    .h(px(32.0))
                    .px(px(10.0))
                    .border_b_1()
                    .border_color(p.divider)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(icon_svg(icons::TERMINAL, px(14.0), p.accent))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_bright)
                                    .child("任务控制台"),
                            )
                            .child(badge_pill(
                                format!("{log_count} 条日志"),
                                p.text_muted,
                                p.surface,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .id("console-clear-btn")
                                    .px(px(7.0))
                                    .py(px(2.5))
                                    .rounded(px(5.0))
                                    .text_size(px(11.0))
                                    .text_color(p.text_muted)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.surface_hover).text_color(p.text_bright))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.logs.clear();
                                        this.unread_console_error = false;
                                        cx.notify();
                                    }))
                                    .child("清空"),
                            )
                            .child(
                                div()
                                    .id("console-hide-btn")
                                    .size(px(22.0))
                                    .rounded(px(5.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.surface_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_bottom_island = false;
                                        cx.notify();
                                    }))
                                    .child(icon_svg(icons::CLOSE, px(13.0), p.text_muted)),
                            ),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .px(px(10.0))
                    .py(px(6.0))
                    .child(
                        uniform_list(
                            "console-log-vlist",
                            log_count,
                            cx.processor(|this, range: Range<usize>, _window, _cx| {
                                let p = this.palette();
                                let total = this.logs.len();
                                range
                                    .filter_map(|i| {
                                        // Show newest logs at top
                                        let rev_idx = total.checked_sub(1 + i)?;
                                        let log = this.logs.get(rev_idx)?;
                                        let (tag, fg, bg) = match log.level {
                                            LogLevel::Info => ("INFO", p.info, p.info_bg),
                                            LogLevel::Success => {
                                                ("DONE", p.run_green, p.run_green_bg)
                                            }
                                            LogLevel::Warning => {
                                                ("WARN", p.warning, p.warning_bg)
                                            }
                                            LogLevel::Error => ("FAIL", p.danger, p.danger_bg),
                                        };
                                        Some(
                                            div()
                                                .id(("log-row", i))
                                                .h(px(22.0))
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .text_size(px(11.5))
                                                .child(
                                                    div()
                                                        .text_color(p.text_subtle)
                                                        .flex_shrink_0()
                                                        .child(log.timestamp.clone()),
                                                )
                                                .child(badge_pill(tag, fg, bg))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .overflow_hidden()
                                                        .whitespace_nowrap()
                                                        .text_ellipsis()
                                                        .text_color(
                                                            if log.level == LogLevel::Error {
                                                                p.danger
                                                            } else {
                                                                p.text
                                                            },
                                                        )
                                                        .child(log.message.clone()),
                                                ),
                                        )
                                    })
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .size_full()
                        .track_scroll(&self.console_list_scroll),
                    )
                    .vertical_scrollbar(&self.console_list_scroll),
            )
    }
}
