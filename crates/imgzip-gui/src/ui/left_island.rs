use crate::app::ImgZipApp;
use crate::assets::icons;
use crate::model::{LeftPanelMode, WorkspaceTab, format_bytes};
use crate::theme::IdeaPalette;
use crate::ui::{badge_pill, icon_svg, island_container};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use imgzip_core::CodecKind;
use std::ops::Range;

impl ImgZipApp {
    pub fn render_left_island(&self, p: &IdeaPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.left_panel_mode;
        let has_nested_folders = self
            .archive
            .as_ref()
            .is_some_and(|a| !a.folder_tree.children.is_empty());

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
            // Tool Window Header (IDEA Islands style)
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
                                tab_btn("left-tab-tree", "归档目录", mode == LeftPanelMode::Tree)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.left_panel_mode = LeftPanelMode::Tree;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                tab_btn(
                                    "left-tab-buckets",
                                    "分桶分块",
                                    mode == LeftPanelMode::Buckets,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.left_panel_mode = LeftPanelMode::Buckets;
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .when(mode == LeftPanelMode::Tree && has_nested_folders, |el| {
                                el.child(
                                    div()
                                        .id("left-tree-expand-toggle")
                                        .size(px(22.0))
                                        .rounded(px(5.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(p.surface_hover))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.expand_or_collapse_all_folders(cx);
                                        }))
                                        .child(icon_svg(
                                            icons::CHEVRON_DOWN,
                                            px(12.0),
                                            p.text_muted,
                                        )),
                                )
                            })
                            .child(
                                div()
                                    .id("left-island-hide")
                                    .size(px(22.0))
                                    .rounded(px(5.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.surface_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_left_island = false;
                                        cx.notify();
                                    }))
                                    .child(icon_svg(icons::MINUS, px(13.0), p.text_muted)),
                            ),
                    ),
            )
            // Scrollable Body
            .child(match mode {
                LeftPanelMode::Tree => self.render_left_tree_body(p, cx).into_any_element(),
                LeftPanelMode::Buckets => self.render_left_buckets_body(p, cx).into_any_element(),
            })
            // Compact archive summary footer
            .when_some(self.archive.as_ref(), |el, arch| {
                el.child(
                    div()
                        .px(px(10.0))
                        .py(px(7.0))
                        .border_t_1()
                        .border_color(p.divider)
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(11.0))
                        .text_color(p.text_muted)
                        .child(format!(
                            "{} 分桶 · {} GOP 块",
                            arch.stats.bucket_count, arch.stats.chunk_count
                        ))
                        .child(badge_pill(
                            format!("省 {:.1}%", arch.stats.space_savings_percent),
                            p.run_green,
                            p.run_green_bg,
                        )),
                )
            })
    }

    fn render_left_tree_body(&self, p: &IdeaPalette, cx: &mut Context<Self>) -> impl IntoElement {
        if self.archive.is_none() {
            return div()
                .flex_1()
                .p(px(16.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .child(icon_svg(icons::ARCHIVE, px(26.0), p.text_subtle))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(p.text_muted)
                        .text_center()
                        .child("打开 .imgz 归档后\n在此浏览虚拟目录树"),
                )
                .into_any_element();
        }

        let row_count = self.cached_folder_rows.len();

        div()
            .relative()
            .flex_1()
            .min_h_0()
            .p(px(5.0))
            .child(
                uniform_list(
                    "left-folder-tree-vlist",
                    row_count,
                    cx.processor(|this, range: Range<usize>, _window, cx| {
                        let p = this.palette();
                        let row_h = if this.compact_mode {
                            px(24.0)
                        } else {
                            px(28.0)
                        };

                        range
                            .filter_map(|idx| {
                                let row = this.cached_folder_rows.get(idx)?;
                                let is_selected = this.current_folder == row.path
                                    && this.active_bucket_filter.is_none()
                                    && this.active_tab == WorkspaceTab::Archive;
                                let indent = px((row.depth as f32) * 14.0 + 6.0);
                                let path_for_click = row.path.clone();
                                let path_for_toggle = row.path.clone();
                                let is_root = row.path.is_empty();

                                Some(
                                    div()
                                        .id(("tree-row", idx))
                                        .h(row_h)
                                        .pl(indent)
                                        .pr(px(8.0))
                                        .rounded(px(6.0))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(4.0))
                                        .cursor_pointer()
                                        .bg(if is_selected {
                                            p.selection_bg
                                        } else {
                                            Hsla::transparent_black()
                                        })
                                        .hover(|s| {
                                            s.bg(if is_selected {
                                                p.selection_bg
                                            } else {
                                                p.surface_hover
                                            })
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.set_folder_filter(path_for_click.clone(), cx);
                                        }))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .flex()
                                                .items_center()
                                                .gap(px(5.0))
                                                .child(if row.has_children && !is_root {
                                                    div()
                                                        .id(("tree-chev", idx))
                                                        .size(px(16.0))
                                                        .rounded(px(3.0))
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .hover(|s| s.bg(p.surface_active))
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                cx.stop_propagation();
                                                                this.toggle_folder_expanded(
                                                                    path_for_toggle.clone(),
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        .child(icon_svg(
                                                            if row.expanded {
                                                                icons::CHEVRON_DOWN
                                                            } else {
                                                                icons::CHEVRON_RIGHT
                                                            },
                                                            px(11.0),
                                                            p.text_muted,
                                                        ))
                                                        .into_any_element()
                                                } else {
                                                    div().w(px(16.0)).into_any_element()
                                                })
                                                .child(icon_svg(
                                                    if is_root {
                                                        icons::ARCHIVE
                                                    } else if row.expanded && row.has_children {
                                                        icons::FOLDER_OPEN
                                                    } else {
                                                        icons::FOLDER
                                                    },
                                                    px(14.0),
                                                    if is_root { p.accent } else { p.info },
                                                ))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .overflow_hidden()
                                                        .whitespace_nowrap()
                                                        .text_ellipsis()
                                                        .text_size(px(12.0))
                                                        .font_weight(if is_root || is_selected {
                                                            FontWeight::MEDIUM
                                                        } else {
                                                            FontWeight::NORMAL
                                                        })
                                                        .text_color(if is_selected {
                                                            p.text_bright
                                                        } else {
                                                            p.text
                                                        })
                                                        .child(row.name.clone()),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .text_size(px(10.0))
                                                .text_color(if is_selected {
                                                    p.text_bright
                                                } else {
                                                    p.text_subtle
                                                })
                                                .child(format!(
                                                    "{} · {}",
                                                    row.photo_count,
                                                    format_bytes(row.total_orig_bytes)
                                                )),
                                        ),
                                )
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .size_full()
                .track_scroll(&self.folder_tree_scroll),
            )
            .vertical_scrollbar(&self.folder_tree_scroll)
            .into_any_element()
    }

    fn render_left_buckets_body(&self, p: &IdeaPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(ref arch) = self.archive else {
            return div()
                .flex_1()
                .p(px(16.0))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.0))
                .text_color(p.text_muted)
                .text_center()
                .child("打开归档后查看分辨率分桶与 GOP 块")
                .into_any_element();
        };

        let buckets = arch.reader.buckets();
        let chunks = arch.reader.chunks();

        div()
            .id("left-buckets-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .p(px(8.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            // "All Buckets" reset pill
            .child(
                div()
                    .id("bucket-filter-all")
                    .px(px(9.0))
                    .py(px(6.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(if self.active_bucket_filter.is_none() {
                        p.selection_bg
                    } else {
                        p.surface
                    })
                    .hover(|s| s.bg(p.surface_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_bucket_filter(None, cx);
                    }))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_bright)
                            .child("全部分桶"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(p.text_muted)
                            .child(format!("{} 张", arch.stats.photo_count)),
                    ),
            )
            .children(buckets.iter().map(|bucket| {
                let is_active = self.active_bucket_filter == Some(bucket.id);
                let bucket_chunks: Vec<_> =
                    chunks.iter().filter(|c| c.bucket_id == bucket.id).collect();
                let frame_total: u32 = bucket_chunks.iter().map(|c| c.frame_count).sum();
                let payload_total: u64 = bucket_chunks
                    .iter()
                    .map(|c| c.byte_len + c.alpha_byte_len.unwrap_or(0))
                    .sum();
                let bid = bucket.id;
                let (codec_label, codec_fg, codec_bg) = match bucket.codec {
                    CodecKind::Av1 => ("AV1", p.purple, p.purple_bg),
                    CodecKind::LosslessDeltaZstd => ("Lossless", p.run_green, p.run_green_bg),
                };

                div()
                    .id(("bucket-card", bid as usize))
                    .p(px(9.0))
                    .rounded(px(7.0))
                    .border_1()
                    .border_color(if is_active {
                        p.accent
                    } else {
                        p.island_border
                    })
                    .bg(if is_active {
                        p.selection_soft
                    } else {
                        p.surface
                    })
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_bucket_filter(Some(bid), cx);
                    }))
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_bright)
                                    .child(format!(
                                        "#{} · {}×{}",
                                        bucket.id, bucket.orig_width, bucket.orig_height
                                    )),
                            )
                            .child(badge_pill(codec_label, codec_fg, codec_bg)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .flex_wrap()
                            .child(badge_pill(
                                bucket.chroma.as_str().to_uppercase(),
                                p.info,
                                p.info_bg,
                            ))
                            .when(bucket.has_alpha, |el| {
                                el.child(badge_pill("Alpha 无损", p.teal, p.teal_bg))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_size(px(11.0))
                            .text_color(p.text_muted)
                            .child(format!(
                                "{} 帧 · {} 块",
                                frame_total,
                                bucket_chunks.len()
                            ))
                            .child(format_bytes(payload_total)),
                    )
            }))
            .into_any_element()
    }
}
