use crate::app::ImgZipApp;
use crate::assets::icons;
use crate::model::{
    RightPanelMode, entry_basename, entry_parent, format_bytes, format_multiplier,
    format_timestamp_ms,
};
use crate::theme::IdeaPalette;
use crate::ui::{badge_pill, format_colors, icon_svg, island_container};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

impl ImgZipApp {
    pub fn render_right_island(&self, p: &IdeaPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.right_panel_mode;

        let tab_btn = |id: &'static str, label: &'static str, active: bool| {
            div()
                .id(id)
                .px(px(8.0))
                .py(px(3.5))
                .rounded(px(5.0))
                .cursor_pointer()
                .text_size(px(11.5))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .bg(if active {
                    p.surface
                } else {
                    Hsla::transparent_black()
                })
                .text_color(if active { p.text_bright } else { p.text_muted })
                .hover(|s| s.text_color(p.text_bright))
                .child(label)
        };

        island_container(p, p.tool_island_bg)
            .child(
                div()
                    .h(px(34.0))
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
                            .gap(px(4.0))
                            .child(
                                tab_btn(
                                    "right-tab-preview",
                                    "实时预览",
                                    mode == RightPanelMode::Preview,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.right_panel_mode = RightPanelMode::Preview;
                                    cx.notify();
                                })),
                            )
                            .child(
                                tab_btn(
                                    "right-tab-stats",
                                    "统计与属性",
                                    mode == RightPanelMode::Stats,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.right_panel_mode = RightPanelMode::Stats;
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        div()
                            .id("right-island-hide")
                            .size(px(22.0))
                            .rounded(px(5.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.surface_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_right_island = false;
                                cx.notify();
                            }))
                            .child(icon_svg(icons::MINUS, px(13.0), p.text_muted)),
                    ),
            )
            .child(match mode {
                RightPanelMode::Preview => self.render_preview_pane(p, cx).into_any_element(),
                RightPanelMode::Stats => self.render_stats_pane(p, cx).into_any_element(),
            })
    }

    fn render_preview_pane(&self, p: &IdeaPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(entry) = self.selected_photo_entry().cloned() else {
            return div()
                .flex_1()
                .p(px(18.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .child(icon_svg(icons::EYE, px(28.0), p.text_subtle))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(p.text_muted)
                        .text_center()
                        .child("在中间列表选中任意照片\n即可实时 GPU 硬件解码预览"),
                )
                .into_any_element();
        };

        // O(1) lookup from precomputed selection cache!
        let counter_label = match self.cached_selected_pos {
            Some(pos) => format!("{} / {}", pos + 1, self.cached_visible_indices.len()),
            None => format!("Frame #{}", entry.frame_index),
        };

        let (fmt_fg, fmt_bg) = format_colors(entry.orig_format, p);
        let preview_img = self.current_preview_image();
        let meta = self
            .selected_meta
            .as_ref()
            .filter(|m| m.entry_name == entry.name);

        let zoom_pct = (self.preview_zoom * 100.0).round() as u32;
        let stage_h = (250.0 * self.preview_zoom).clamp(180.0, 620.0);

        div()
            .id("right-preview-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .p(px(10.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            // Image Preview Stage
            .child(
                div()
                    .w_full()
                    .h(px(stage_h))
                    .rounded(px(8.0))
                    .bg(p.canvas)
                    .border_1()
                    .border_color(p.island_border)
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(6.0))
                    .child(if let Some(render_img) = preview_img {
                        img(render_img)
                            .w_full()
                            .h_full()
                            .object_fit(ObjectFit::Contain)
                            .rounded(px(5.0))
                            .into_any_element()
                    } else if self.preview_loading {
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(6.0))
                            .child(icon_svg(icons::SPARKLES, px(22.0), p.accent))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(p.text_muted)
                                    .child(format!(
                                        "正在解码 Chunk #{} ({}×{})...",
                                        entry.chunk_id, entry.orig_width, entry.orig_height
                                    )),
                            )
                            .into_any_element()
                    } else if let Some(ref err) = self.preview_error {
                        div()
                            .p(px(12.0))
                            .text_size(px(11.5))
                            .text_color(p.danger)
                            .child(format!("解码失败：{err}"))
                            .into_any_element()
                    } else {
                        div()
                            .text_size(px(11.5))
                            .text_color(p.text_subtle)
                            .child("无预览")
                            .into_any_element()
                    }),
            )
            // Scrubber + Zoom Toolbar
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .id("preview-prev-btn")
                                    .size(px(24.0))
                                    .rounded(px(5.0))
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.island_border)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.surface_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.step_selected_photo(-1, cx);
                                    }))
                                    .child(icon_svg(icons::CHEVRON_LEFT, px(13.0), p.text)),
                            )
                            .child(
                                div()
                                    .px(px(6.0))
                                    .text_size(px(11.0))
                                    .text_color(p.text_muted)
                                    .child(counter_label),
                            )
                            .child(
                                div()
                                    .id("preview-next-btn")
                                    .size(px(24.0))
                                    .rounded(px(5.0))
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.island_border)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.surface_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.step_selected_photo(1, cx);
                                    }))
                                    .child(icon_svg(icons::CHEVRON_RIGHT, px(13.0), p.text)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .id("preview-zoom-out")
                                    .size(px(24.0))
                                    .rounded(px(5.0))
                                    .bg(p.surface)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.surface_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.preview_zoom = (this.preview_zoom - 0.25).max(0.75);
                                        cx.notify();
                                    }))
                                    .child(icon_svg(icons::ZOOM_OUT, px(13.0), p.text_muted)),
                            )
                            .child(
                                div()
                                    .id("preview-zoom-reset")
                                    .px(px(6.0))
                                    .h(px(24.0))
                                    .rounded(px(5.0))
                                    .bg(p.surface)
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .text_size(px(11.0))
                                    .text_color(p.text_muted)
                                    .hover(|s| s.bg(p.surface_hover).text_color(p.text_bright))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.preview_zoom = 1.0;
                                        cx.notify();
                                    }))
                                    .child(format!("{zoom_pct}%")),
                            )
                            .child(
                                div()
                                    .id("preview-zoom-in")
                                    .size(px(24.0))
                                    .rounded(px(5.0))
                                    .bg(p.surface)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.surface_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.preview_zoom = (this.preview_zoom + 0.25).min(2.5);
                                        cx.notify();
                                    }))
                                    .child(icon_svg(icons::ZOOM_IN, px(13.0), p.text_muted)),
                            ),
                    ),
            )
            // Selected Photo Identity Card
            .child(
                div()
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.island_border)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_bright)
                                    .child(entry_basename(&entry.name).to_string()),
                            )
                            .child(badge_pill(
                                entry.orig_format.as_str().to_uppercase(),
                                fmt_fg,
                                fmt_bg,
                            )),
                    )
                    .when(!entry_parent(&entry.name).is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(p.text_subtle)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(format!("目录：{}", entry_parent(&entry.name))),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(5.0))
                            .child(badge_pill(
                                format!("{}×{}", entry.orig_width, entry.orig_height),
                                p.text,
                                p.island_bg,
                            ))
                            .child(badge_pill(
                                format_bytes(entry.orig_size_bytes),
                                p.text,
                                p.island_bg,
                            ))
                            .child(badge_pill(
                                format!("Chunk #{} · F{}", entry.chunk_id, entry.frame_index),
                                p.purple,
                                p.purple_bg,
                            ))
                            .when(entry.has_alpha, |el| {
                                el.child(badge_pill("RGBA Alpha", p.teal, p.teal_bg))
                            })
                            .when(entry.exif_blob_id.is_some(), |el| {
                                let label = meta
                                    .and_then(|m| m.exif_bytes)
                                    .map(|b| format!("EXIF {}", format_bytes(b as u64)))
                                    .unwrap_or_else(|| "EXIF".to_string());
                                el.child(badge_pill(label, p.warning, p.warning_bg))
                            })
                            .when(entry.icc_blob_id.is_some(), |el| {
                                let label = meta
                                    .and_then(|m| m.icc_bytes)
                                    .map(|b| format!("ICC {}", format_bytes(b as u64)))
                                    .unwrap_or_else(|| "ICC".to_string());
                                el.child(badge_pill(label, p.info, p.info_bg))
                            }),
                    )
                    .child(
                        div()
                            .pt(px(6.0))
                            .border_t_1()
                            .border_color(p.divider)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(p.text_subtle)
                                    .child(format_timestamp_ms(entry.mtime_unix_ms)),
                            )
                            .child(
                                div()
                                    .id("preview-extract-single")
                                    .h(px(26.0))
                                    .px(px(10.0))
                                    .rounded(px(6.0))
                                    .bg(p.accent)
                                    .text_color(rgb(0xFFFFFF))
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.accent_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.extract_single_selected_photo(cx);
                                    }))
                                    .child(icon_svg(
                                        icons::EXTRACT,
                                        px(13.0),
                                        rgb(0xFFFFFF).into(),
                                    ))
                                    .child("导出此图..."),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_stats_pane(&self, p: &IdeaPalette, _cx: &mut Context<Self>) -> impl IntoElement {
        let Some(ref arch) = self.archive else {
            return div()
                .flex_1()
                .p(px(18.0))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.0))
                .text_color(p.text_muted)
                .text_center()
                .child("打开归档以查看压缩比分析与容器元数据")
                .into_any_element();
        };

        let s = &arch.stats;
        let total = s.archive_total_bytes.max(1) as f32;
        let payload_pct = (s.payload_bytes as f32 / total).clamp(0.02, 1.0);
        let meta_pct = (s.metadata_bytes as f32 / total).clamp(0.0, 1.0);
        let index_pct = (s.index_bytes as f32 / total).clamp(0.02, 1.0);
        let saved_bar = (s.space_savings_percent as f32 / 100.0).clamp(0.0, 1.0);

        let kv_row = |label: &'static str, value: String| {
            div()
                .py(px(4.5))
                .border_b_1()
                .border_color(p.divider)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(div().text_size(px(11.5)).text_color(p.text_muted).child(label))
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_bright)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(value),
                )
        };

        div()
            .id("right-stats-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .p(px(10.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            // Hero Compression Efficiency Card
            .child(
                div()
                    .p(px(12.0))
                    .rounded(px(8.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.island_border)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(p.text_muted)
                                    .child("空间节省效率"),
                            )
                            .child(badge_pill(
                                format_multiplier(s.original_total_bytes, s.archive_total_bytes),
                                p.run_green,
                                p.run_green_bg,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(26.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.run_green)
                                    .child(format!("{:.1}%", s.space_savings_percent.max(0.0))),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(p.text_muted)
                                    .child(format!(
                                        "{} → {}",
                                        format_bytes(s.original_total_bytes),
                                        format_bytes(s.archive_total_bytes)
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(6.0))
                            .rounded(px(99.0))
                            .bg(p.island_bg)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(saved_bar))
                                    .rounded(px(99.0))
                                    .bg(linear_gradient(
                                        90.0,
                                        linear_color_stop(p.accent, 0.0),
                                        linear_color_stop(p.run_green, 1.0),
                                    )),
                            ),
                    ),
            )
            // Container Byte Composition Breakdown
            .child(
                div()
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.island_border)
                    .flex()
                    .flex_col()
                    .gap(px(7.0))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_bright)
                            .child("容器体积构成"),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(7.0))
                            .rounded(px(99.0))
                            .bg(p.island_bg)
                            .overflow_hidden()
                            .flex()
                            .flex_row()
                            .gap(px(1.5))
                            .child(div().h_full().w(relative(payload_pct)).bg(p.accent))
                            .when(meta_pct > 0.0, |el| {
                                el.child(div().h_full().w(relative(meta_pct)).bg(p.warning))
                            })
                            .child(div().h_full().w(relative(index_pct)).bg(p.purple)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .text_size(px(11.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .child(div().size(px(7.0)).rounded(px(2.0)).bg(p.accent))
                                            .child(div().text_color(p.text_muted).child("帧间压缩载荷")),
                                    )
                                    .child(
                                        div()
                                            .text_color(p.text_bright)
                                            .child(format_bytes(s.payload_bytes)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .text_size(px(11.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .child(div().size(px(7.0)).rounded(px(2.0)).bg(p.warning))
                                            .child(
                                                div()
                                                    .text_color(p.text_muted)
                                                    .child("去重 EXIF/ICC 块"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_color(p.text_bright)
                                            .child(format_bytes(s.metadata_bytes)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .text_size(px(11.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .child(div().size(px(7.0)).rounded(px(2.0)).bg(p.purple))
                                            .child(
                                                div()
                                                    .text_color(p.text_muted)
                                                    .child("尾部索引 (Zstd)"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_color(p.text_bright)
                                            .child(format_bytes(s.index_bytes)),
                                    ),
                            ),
                    ),
            )
            // Archive Specifications
            .child(
                div()
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.island_border)
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .pb(px(6.0))
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_bright)
                            .child("归档参数"),
                    )
                    .child(kv_row("容器版本", format!("IMGZ v{}", s.version)))
                    .child(kv_row("压缩预设", s.preset.clone()))
                    .child(kv_row("照片总数", format!("{} 张", s.photo_count)))
                    .child(kv_row(
                        "分桶 / 分块",
                        format!("{} 桶 / {} 块", s.bucket_count, s.chunk_count),
                    ))
                    .child(kv_row("生成器", s.generator.clone()))
                    .child(kv_row(
                        "创建时间",
                        format_timestamp_ms(Some(s.created_at_unix_ms as i64)),
                    )),
            )
            .into_any_element()
    }
}
