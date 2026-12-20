use crate::app::{ActiveModal, ExtractTargetMode, ImgZipApp};
use crate::assets::icons;
use crate::model::{
    SortColumn, SortOrder, ViewMode, WorkspaceTab, entry_basename, entry_parent, format_bytes,
    format_timestamp_ms, preset_desc, preset_title,
};
use crate::theme::IdeaPalette;
use crate::ui::{badge_pill, format_colors, icon_svg, island_container};
use gpui_kit::component::Sizable;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use imgzip_core::{ChromaMode, QualityPreset};
use std::ops::Range;

const GRID_COLUMNS: usize = 4;

impl ImgZipApp {
    pub fn render_center_island(
        &self,
        p: &IdeaPalette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let archive_tab_label = self
            .archive
            .as_ref()
            .map(|a| a.display_name.clone())
            .unwrap_or_else(|| "欢迎 · 归档浏览".to_string());

        let is_archive_tab = self.active_tab == WorkspaceTab::Archive;
        let is_pack_tab = self.active_tab == WorkspaceTab::PackStudio;

        island_container(p, p.island_bg)
            // IntelliJ IDEA Editor Tab Bar
            .child(
                div()
                    .h(px(36.0))
                    .px(px(8.0))
                    .border_b_1()
                    .border_color(p.divider)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .h_full()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            // Tab 1: Open Archive / Welcome
                            .child(
                                div()
                                    .id("editor-tab-archive")
                                    .relative()
                                    .h_full()
                                    .px(px(10.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.surface.opacity(0.6)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_tab = WorkspaceTab::Archive;
                                        cx.notify();
                                    }))
                                    .child(icon_svg(
                                        icons::ARCHIVE,
                                        px(14.0),
                                        if is_archive_tab { p.accent } else { p.text_muted },
                                    ))
                                    .child(
                                        div()
                                            .max_w(px(220.0))
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(12.0))
                                            .font_weight(if is_archive_tab {
                                                FontWeight::MEDIUM
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(if is_archive_tab {
                                                p.text_bright
                                            } else {
                                                p.text_muted
                                            })
                                            .child(archive_tab_label),
                                    )
                                    .when(self.archive.is_some(), |el| {
                                        el.child(
                                            div()
                                                .id("editor-tab-close-archive")
                                                .size(px(16.0))
                                                .rounded(px(4.0))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .hover(|s| s.bg(p.surface_hover))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.close_archive(cx);
                                                }))
                                                .child(icon_svg(
                                                    icons::CLOSE,
                                                    px(11.0),
                                                    p.text_muted,
                                                )),
                                        )
                                    })
                                    .when(is_archive_tab, |el| {
                                        el.child(
                                            div()
                                                .absolute()
                                                .left(px(6.0))
                                                .right(px(6.0))
                                                .bottom(px(0.0))
                                                .h(px(2.5))
                                                .rounded_t(px(2.0))
                                                .bg(p.accent),
                                        )
                                    }),
                            )
                            // Tab 2: Pack Studio
                            .child(
                                div()
                                    .id("editor-tab-pack")
                                    .relative()
                                    .h_full()
                                    .px(px(10.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.surface.opacity(0.6)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_tab = WorkspaceTab::PackStudio;
                                        cx.notify();
                                    }))
                                    .child(icon_svg(
                                        icons::PACKAGE_PLUS,
                                        px(14.0),
                                        if is_pack_tab {
                                            p.run_green
                                        } else {
                                            p.text_muted
                                        },
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(if is_pack_tab {
                                                FontWeight::MEDIUM
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(if is_pack_tab {
                                                p.text_bright
                                            } else {
                                                p.text_muted
                                            })
                                            .child("新建压缩工作台"),
                                    )
                                    .when(!self.staging_items.is_empty(), |el| {
                                        el.child(badge_pill(
                                            format!("{}", self.staging_items.len()),
                                            p.run_green,
                                            p.run_green_bg,
                                        ))
                                    })
                                    .when(is_pack_tab, |el| {
                                        el.child(
                                            div()
                                                .absolute()
                                                .left(px(6.0))
                                                .right(px(6.0))
                                                .bottom(px(0.0))
                                                .h(px(2.5))
                                                .rounded_t(px(2.0))
                                                .bg(p.run_green),
                                        )
                                    }),
                            ),
                    )
                    // Right quick badge inside tab bar
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .when_some(self.archive.as_ref(), |el, arch| {
                                el.when(is_archive_tab, |el| {
                                    el.child(badge_pill(
                                        format!(
                                            "{} → {} · 省 {:.1}%",
                                            format_bytes(arch.stats.original_total_bytes),
                                            format_bytes(arch.stats.archive_total_bytes),
                                            arch.stats.space_savings_percent
                                        ),
                                        p.run_green,
                                        p.run_green_bg,
                                    ))
                                })
                            }),
                    ),
            )
            // Main Tab Content
            .child(match self.active_tab {
                WorkspaceTab::Archive => {
                    if self.archive.is_some() {
                        self.render_archive_browser(p, cx).into_any_element()
                    } else {
                        self.render_welcome_screen(p, cx).into_any_element()
                    }
                }
                WorkspaceTab::PackStudio => self.render_pack_studio(p, cx).into_any_element(),
            })
    }

    /// JetBrains IntelliJ IDEA-inspired Welcome Screen when no archive is open.
    fn render_welcome_screen(&self, p: &IdeaPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let action_card = |id: &'static str,
                           icon: &'static str,
                           icon_fg: Hsla,
                           icon_bg: Hsla,
                           title: &'static str,
                           desc: &'static str,
                           shortcut: &'static str| {
            div()
                .id(id)
                .flex_1()
                .min_w(px(165.0))
                .p(px(14.0))
                .rounded(px(10.0))
                .bg(p.surface)
                .border_1()
                .border_color(p.island_border)
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent).bg(p.surface_hover))
                .flex()
                .flex_col()
                .gap(px(9.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .size(px(34.0))
                                .rounded(px(8.0))
                                .bg(icon_bg)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon_svg(icon, px(18.0), icon_fg)),
                        )
                        .child(badge_pill(shortcut, p.text_subtle, p.island_bg)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_bright)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(p.text_muted)
                                .child(desc),
                        ),
                )
        };

        div()
            .id("welcome-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .px(px(28.0))
            .py(px(36.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(22.0))
            // Hero Logo & Title
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.0))
                    .child(img(icons::LOGO).size(px(74.0)))
                    .child(
                        div()
                            .text_size(px(22.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_bright)
                            .child("imgzip Studio"),
                    )
                    .child(
                        div()
                            .max_w(px(520.0))
                            .text_center()
                            .text_size(px(12.5))
                            .text_color(p.text_muted)
                            .child("面向连续照片序列的 AV1 帧间预测与无损差分归档管理器 · 节省 85%–98% 空间，完整保留 EXIF / ICC / Alpha 透明通道"),
                    ),
            )
            // Primary Action Cards
            .child(
                div()
                    .w_full()
                    .max_w(px(660.0))
                    .flex()
                    .flex_row()
                    .gap(px(12.0))
                    .child(
                        action_card(
                            "welcome-open",
                            icons::FOLDER_OPEN,
                            p.info,
                            p.info_bg,
                            "打开 .imgz 归档",
                            "毫秒级读取索引、目录树浏览、随机预览与解包",
                            "Ctrl+O",
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.prompt_open_archive(cx);
                        })),
                    )
                    .child(
                        action_card(
                            "welcome-pack",
                            icons::PACKAGE_PLUS,
                            p.run_green,
                            p.run_green_bg,
                            "新建照片压缩包",
                            "选择照片目录，按 AV1 或无损差分打包为 .imgz",
                            "Ctrl+N",
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.active_tab = WorkspaceTab::PackStudio;
                            cx.notify();
                        })),
                    )
                    .child(
                        action_card(
                            "welcome-demo",
                            icons::SPARKLES,
                            p.purple,
                            p.purple_bg,
                            "一键生成演示归档",
                            "立即合成 18 张延时 + 透明 PNG 双分桶示例体验",
                            "Demo",
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.generate_and_open_demo(cx);
                        })),
                    ),
            )
            // Drag & Drop Zone Hint
            .child(
                div()
                    .w_full()
                    .max_w(px(660.0))
                    .px(px(16.0))
                    .py(px(13.0))
                    .rounded(px(9.0))
                    .border_1()
                    .border_dashed()
                    .border_color(p.control_border)
                    .bg(p.tool_island_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .child(icon_svg(icons::ARCHIVE, px(15.0), p.accent))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(p.text_muted)
                            .child("支持直接拖放 .imgz 文件打开，或拖放照片文件夹 / 图片文件开始压缩"),
                    ),
            )
            // Recent Archives Section
            .when(!self.recent_archives.is_empty(), |el| {
                el.child(
                    div()
                        .w_full()
                        .max_w(px(660.0))
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_muted)
                                .child("最近打开的归档"),
                        )
                        .children(self.recent_archives.iter().enumerate().map(|(i, path)| {
                            let fname = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| path.display().to_string());
                            let full_path = path.display().to_string();
                            let open_path = path.clone();

                            div()
                                .id(("recent-arch", i))
                                .px(px(10.0))
                                .py(px(7.0))
                                .rounded(px(7.0))
                                .bg(p.surface)
                                .border_1()
                                .border_color(p.island_border)
                                .cursor_pointer()
                                .hover(|s| s.bg(p.surface_hover).border_color(p.accent))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_archive_path(open_path.clone(), cx);
                                }))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(icon_svg(icons::ARCHIVE, px(15.0), p.accent))
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(p.text_bright)
                                                .child(fname),
                                        ),
                                )
                                .child(
                                    div()
                                        .max_w(px(340.0))
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_size(px(11.0))
                                        .text_color(p.text_subtle)
                                        .child(full_path),
                                )
                        })),
                )
            })
    }

    /// O(1) virtualized Archive File Browser (Breadcrumbs + Search Filter + List/Grid Views).
    fn render_archive_browser(&self, p: &IdeaPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(ref arch) = self.archive else {
            return div().into_any_element();
        };

        let crumbs: Vec<(String, String)> = {
            let mut out = vec![(String::new(), arch.display_name.clone())];
            if !self.current_folder.is_empty() {
                let mut acc = String::new();
                for seg in self.current_folder.split('/') {
                    if !acc.is_empty() {
                        acc.push('/');
                    }
                    acc.push_str(seg);
                    out.push((acc.clone(), seg.to_string()));
                }
            }
            out
        };

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            // Breadcrumb + Filter + View Mode Toolbar
            .child(
                div()
                    .px(px(10.0))
                    .py(px(7.0))
                    .border_b_1()
                    .border_color(p.divider)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    // Left: Up button + Path Breadcrumbs + Active Bucket Chip
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .when(!self.current_folder.is_empty(), |el| {
                                el.child(
                                    div()
                                        .id("nav-up-btn")
                                        .size(px(24.0))
                                        .rounded(px(5.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(p.surface_hover))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let parent =
                                                entry_parent(&this.current_folder).to_string();
                                            this.set_folder_filter(parent, cx);
                                        }))
                                        .child(icon_svg(icons::ARROW_UP, px(13.0), p.text)),
                                )
                            })
                            .children(crumbs.into_iter().enumerate().map(|(i, (path, label))| {
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(3.0))
                                    .when(i > 0, |el| {
                                        el.child(icon_svg(
                                            icons::CHEVRON_RIGHT,
                                            px(11.0),
                                            p.text_subtle,
                                        ))
                                    })
                                    .child(
                                        div()
                                            .id(("crumb", i))
                                            .px(px(6.0))
                                            .py(px(2.5))
                                            .rounded(px(5.0))
                                            .cursor_pointer()
                                            .text_size(px(11.5))
                                            .text_color(if path == self.current_folder {
                                                p.text_bright
                                            } else {
                                                p.text_muted
                                            })
                                            .hover(|s| {
                                                s.bg(p.surface_hover).text_color(p.text_bright)
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.set_folder_filter(path.clone(), cx);
                                            }))
                                            .child(label),
                                    )
                            }))
                            .when_some(self.active_bucket_filter, |el, bid| {
                                el.child(
                                    div()
                                        .id("clear-bucket-chip")
                                        .ml(px(4.0))
                                        .px(px(7.0))
                                        .py(px(2.0))
                                        .rounded(px(5.0))
                                        .bg(p.purple_bg)
                                        .text_color(p.purple)
                                        .text_size(px(11.0))
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.set_bucket_filter(None, cx);
                                        }))
                                        .child(format!("Bucket #{bid}"))
                                        .child(icon_svg(icons::CLOSE, px(10.0), p.purple)),
                                )
                            }),
                    )
                    // Right: Live Search Input + List/Grid Toggle
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div().w(px(235.0)).child(
                                    Input::new(&self.search_input)
                                        .small()
                                        .cleanable(true)
                                        .prefix(icon_svg(icons::SEARCH, px(13.0), p.text_muted)),
                                ),
                            )
                            .child(
                                div()
                                    .h(px(26.0))
                                    .p(px(2.0))
                                    .rounded(px(6.0))
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.island_border)
                                    .flex()
                                    .items_center()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .id("view-mode-list")
                                            .size(px(22.0))
                                            .rounded(px(4.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .bg(if self.view_mode == ViewMode::List {
                                                p.selection_bg
                                            } else {
                                                Hsla::transparent_black()
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.view_mode = ViewMode::List;
                                                cx.notify();
                                            }))
                                            .child(icon_svg(
                                                icons::LIST,
                                                px(13.0),
                                                if self.view_mode == ViewMode::List {
                                                    p.text_bright
                                                } else {
                                                    p.text_muted
                                                },
                                            )),
                                    )
                                    .child(
                                        div()
                                            .id("view-mode-grid")
                                            .size(px(22.0))
                                            .rounded(px(4.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .bg(if self.view_mode == ViewMode::Grid {
                                                p.selection_bg
                                            } else {
                                                Hsla::transparent_black()
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.view_mode = ViewMode::Grid;
                                                cx.notify();
                                            }))
                                            .child(icon_svg(
                                                icons::GRID,
                                                px(13.0),
                                                if self.view_mode == ViewMode::Grid {
                                                    p.text_bright
                                                } else {
                                                    p.text_muted
                                                },
                                            )),
                                    ),
                            ),
                    ),
            )
            // Virtualized Table or Virtualized Grid Content
            .child(match self.view_mode {
                ViewMode::List => self.render_archive_list_view(p, cx).into_any_element(),
                ViewMode::Grid => self.render_archive_grid_view(p, cx).into_any_element(),
            })
            // Selection Action Bar at Bottom of Editor Island when items are checked
            .when(!self.checked_entries.is_empty(), |el| {
                let count = self.checked_entries.len();
                el.child(
                    div()
                        .h(px(36.0))
                        .px(px(12.0))
                        .border_t_1()
                        .border_color(p.divider)
                        .bg(p.selection_soft)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_bright)
                                .child(format!("已勾选 {count} 张照片")),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .id("sel-clear-btn")
                                        .px(px(8.0))
                                        .py(px(3.5))
                                        .rounded(px(5.0))
                                        .text_size(px(11.5))
                                        .text_color(p.text_muted)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(p.surface_hover).text_color(p.text_bright))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.checked_entries.clear();
                                            this.refresh_selection_cache();
                                            cx.notify();
                                        }))
                                        .child("取消全选"),
                                )
                                .child(
                                    div()
                                        .id("sel-extract-btn")
                                        .px(px(10.0))
                                        .py(px(4.0))
                                        .rounded(px(5.0))
                                        .bg(p.accent)
                                        .text_color(rgb(0xFFFFFF))
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(p.accent_hover))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.active_modal = Some(ActiveModal::ExtractOptions {
                                                mode: ExtractTargetMode::Selected,
                                            });
                                            cx.notify();
                                        }))
                                        .child(format!("提取这 {count} 张...")),
                                ),
                        ),
                )
            })
            .into_any_element()
    }

    /// Virtualized 120 FPS archive file table (`uniform_list`) — renders only visible rows in O(1).
    fn render_archive_list_view(&self, p: &IdeaPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let item_count = self.cached_visible_indices.len();
        let all_visible_checked = self.cached_all_visible_checked;

        let sort_header = |id: &'static str, col: SortColumn, width: Option<Pixels>| {
            let active = self.sort_col == col;
            let arrow = if active {
                match self.sort_order {
                    SortOrder::Asc => " ↑",
                    SortOrder::Desc => " ↓",
                }
            } else {
                ""
            };
            div()
                .id(id)
                .when_some(width, |el, w| el.w(w).flex_shrink_0())
                .when(width.is_none(), |el| el.flex_1().min_w(px(120.0)))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if active { p.accent } else { p.text_subtle })
                .hover(|s| s.text_color(p.text_bright))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_sort_column(col, cx);
                }))
                .child(format!("{}{}", col.label(), arrow))
        };

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            // Column Headers
            .child(
                div()
                    .h(px(28.0))
                    .px(px(10.0))
                    .border_b_1()
                    .border_color(p.divider)
                    .bg(p.tool_island_bg)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .id("col-check-all")
                            .size(px(15.0))
                            .flex_shrink_0()
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(if all_visible_checked {
                                p.accent
                            } else {
                                p.control_border
                            })
                            .bg(if all_visible_checked {
                                p.accent
                            } else {
                                Hsla::transparent_black()
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_all_visible_checked(cx);
                            }))
                            .when(all_visible_checked, |el| {
                                el.child(icon_svg(icons::CHECK, px(11.0), rgb(0xFFFFFF).into()))
                            }),
                    )
                    .child(sort_header("hdr-name", SortColumn::Natural, None))
                    .child(sort_header("hdr-dim", SortColumn::Dimensions, Some(px(74.0))))
                    .child(sort_header("hdr-fmt", SortColumn::Format, Some(px(50.0))))
                    .child(sort_header("hdr-size", SortColumn::OrigSize, Some(px(68.0))))
                    .child(sort_header("hdr-chunk", SortColumn::Chunk, Some(px(62.0))))
                    .child(
                        div()
                            .w(px(74.0))
                            .flex_shrink_0()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_subtle)
                            .child("元数据"),
                    )
                    .child(sort_header("hdr-mtime", SortColumn::Modified, Some(px(108.0)))),
            )
            // Virtualized Rows
            .child(if item_count == 0 {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.5))
                    .text_color(p.text_muted)
                    .child("当前筛选条件下没有匹配的照片")
                    .into_any_element()
            } else {
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .px(px(5.0))
                    .py(px(4.0))
                    .child(
                        uniform_list(
                            "archive-table-vlist",
                            item_count,
                            cx.processor(|this, range: Range<usize>, _window, cx| {
                                let Some(ref arch) = this.archive else {
                                    return Vec::new();
                                };
                                let p = this.palette();
                                let row_h = p.row_height(this.compact_mode);
                                let entries = arch.reader.entries();
                                let show_parent = this.current_folder.is_empty();

                                range
                                    .filter_map(|vis_idx| {
                                        let &entry_idx = this.cached_visible_indices.get(vis_idx)?;
                                        let entry = entries.get(entry_idx)?;
                                        let is_selected = this.selected_entry.as_deref()
                                            == Some(entry.name.as_str());
                                        let is_checked = this.checked_entries.contains(&entry.name);
                                        let (fmt_fg, fmt_bg) = format_colors(entry.orig_format, &p);
                                        let name_select = entry.name.clone();
                                        let name_check = entry.name.clone();
                                        let parent_dir = entry_parent(&entry.name);

                                        Some(
                                            div()
                                                .id(("entry-row", vis_idx))
                                                .w_full()
                                                .h(row_h)
                                                .px(px(5.0))
                                                .rounded(px(6.0))
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .cursor_pointer()
                                                .bg(if is_selected {
                                                    p.selection_bg
                                                } else if is_checked {
                                                    p.selection_soft
                                                } else {
                                                    Hsla::transparent_black()
                                                })
                                                .hover(|s| {
                                                    s.bg(if is_selected {
                                                        p.selection_bg
                                                    } else {
                                                        p.surface
                                                    })
                                                })
                                                .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                                                    let double = ev.click_count() >= 2;
                                                    this.select_entry(name_select.clone(), double, cx);
                                                }))
                                                // Row Checkbox
                                                .child(
                                                    div()
                                                        .id(("row-chk", vis_idx))
                                                        .size(px(15.0))
                                                        .flex_shrink_0()
                                                        .rounded(px(4.0))
                                                        .border_1()
                                                        .border_color(if is_checked {
                                                            p.accent
                                                        } else {
                                                            p.control_border
                                                        })
                                                        .bg(if is_checked {
                                                            p.accent
                                                        } else {
                                                            Hsla::transparent_black()
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                cx.stop_propagation();
                                                                this.toggle_checked_entry(
                                                                    name_check.clone(),
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        .when(is_checked, |el| {
                                                            el.child(icon_svg(
                                                                icons::CHECK,
                                                                px(11.0),
                                                                rgb(0xFFFFFF).into(),
                                                            ))
                                                        }),
                                                )
                                                // File icon + filename + optional dim parent path
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w(px(120.0))
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(6.0))
                                                        .overflow_hidden()
                                                        .child(icon_svg(
                                                            icons::IMAGE,
                                                            px(14.0),
                                                            fmt_fg,
                                                        ))
                                                        .child(
                                                            div()
                                                                .flex_shrink_0()
                                                                .max_w(px(185.0))
                                                                .overflow_hidden()
                                                                .whitespace_nowrap()
                                                                .text_ellipsis()
                                                                .text_size(px(12.0))
                                                                .font_weight(if is_selected {
                                                                    FontWeight::MEDIUM
                                                                } else {
                                                                    FontWeight::NORMAL
                                                                })
                                                                .text_color(if is_selected {
                                                                    p.text_bright
                                                                } else {
                                                                    p.text
                                                                })
                                                                .child(
                                                                    entry_basename(&entry.name)
                                                                        .to_string(),
                                                                ),
                                                        )
                                                        .when(
                                                            show_parent && !parent_dir.is_empty(),
                                                            |el| {
                                                                el.child(
                                                                    div()
                                                                        .flex_1()
                                                                        .min_w_0()
                                                                        .text_size(px(10.5))
                                                                        .text_color(p.text_subtle)
                                                                        .overflow_hidden()
                                                                        .whitespace_nowrap()
                                                                        .text_ellipsis()
                                                                        .child(
                                                                            parent_dir.to_string(),
                                                                        ),
                                                                )
                                                            },
                                                        ),
                                                )
                                                // Dimensions
                                                .child(
                                                    div()
                                                        .w(px(74.0))
                                                        .flex_shrink_0()
                                                        .text_size(px(11.5))
                                                        .text_color(p.text_muted)
                                                        .child(format!(
                                                            "{}×{}",
                                                            entry.orig_width, entry.orig_height
                                                        )),
                                                )
                                                // Format pill
                                                .child(
                                                    div().w(px(50.0)).flex_shrink_0().flex().child(
                                                        badge_pill(
                                                            entry
                                                                .orig_format
                                                                .as_str()
                                                                .to_uppercase(),
                                                            fmt_fg,
                                                            fmt_bg,
                                                        ),
                                                    ),
                                                )
                                                // Original size
                                                .child(
                                                    div()
                                                        .w(px(68.0))
                                                        .flex_shrink_0()
                                                        .text_size(px(11.5))
                                                        .text_color(p.text)
                                                        .child(format_bytes(entry.orig_size_bytes)),
                                                )
                                                // Chunk / Frame
                                                .child(
                                                    div()
                                                        .w(px(62.0))
                                                        .flex_shrink_0()
                                                        .text_size(px(11.0))
                                                        .text_color(p.text_muted)
                                                        .child(format!(
                                                            "C{} · F{}",
                                                            entry.chunk_id, entry.frame_index
                                                        )),
                                                )
                                                // Metadata micro-badges
                                                .child(
                                                    div()
                                                        .w(px(74.0))
                                                        .flex_shrink_0()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(3.0))
                                                        .when(entry.has_alpha, |el| {
                                                            el.child(badge_pill(
                                                                "A", p.teal, p.teal_bg,
                                                            ))
                                                        })
                                                        .when(entry.exif_blob_id.is_some(), |el| {
                                                            el.child(badge_pill(
                                                                "EXIF",
                                                                p.warning,
                                                                p.warning_bg,
                                                            ))
                                                        })
                                                        .when(entry.icc_blob_id.is_some(), |el| {
                                                            el.child(badge_pill(
                                                                "ICC", p.info, p.info_bg,
                                                            ))
                                                        }),
                                                )
                                                // Modified timestamp
                                                .child(
                                                    div()
                                                        .w(px(108.0))
                                                        .flex_shrink_0()
                                                        .text_size(px(11.0))
                                                        .text_color(p.text_subtle)
                                                        .child(format_timestamp_ms(
                                                            entry.mtime_unix_ms,
                                                        )),
                                                ),
                                        )
                                    })
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .size_full()
                        .track_scroll(&self.archive_list_scroll),
                    )
                    .vertical_scrollbar(&self.archive_list_scroll)
                    .into_any_element()
            })
    }

    /// Virtualized 120 FPS Card Grid View (4 cards per virtualized row via `uniform_list`).
    fn render_archive_grid_view(&self, p: &IdeaPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let total_items = self.cached_visible_indices.len();
        if total_items == 0 {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.5))
                .text_color(p.text_muted)
                .child("当前筛选条件下没有匹配的照片")
                .into_any_element();
        }

        let row_count = total_items.div_ceil(GRID_COLUMNS);

        div()
            .relative()
            .flex_1()
            .min_h_0()
            .px(px(10.0))
            .py(px(8.0))
            .child(
                uniform_list(
                    "archive-grid-vlist",
                    row_count,
                    cx.processor(|this, range: Range<usize>, _window, cx| {
                        let Some(ref arch) = this.archive else {
                            return Vec::new();
                        };
                        let p = this.palette();
                        let entries = arch.reader.entries();

                        range
                            .map(|row_idx| {
                                let start = row_idx * GRID_COLUMNS;
                                let mut cards: Vec<AnyElement> = Vec::with_capacity(GRID_COLUMNS);

                                for col in 0..GRID_COLUMNS {
                                    let vis_idx = start + col;
                                    let Some(&entry_idx) = this.cached_visible_indices.get(vis_idx)
                                    else {
                                        cards.push(div().flex_1().into_any_element());
                                        continue;
                                    };
                                    let entry = &entries[entry_idx];
                                    let is_selected = this.selected_entry.as_deref()
                                        == Some(entry.name.as_str());
                                    let (fmt_fg, fmt_bg) = format_colors(entry.orig_format, &p);
                                    let cached_img = this.preview_cache.get(&entry.name).cloned();
                                    let name_select = entry.name.clone();

                                    cards.push(
                                        div()
                                            .id(("grid-card", vis_idx))
                                            .flex_1()
                                            .min_w_0()
                                            .p(px(8.0))
                                            .rounded(px(8.0))
                                            .bg(if is_selected {
                                                p.selection_soft
                                            } else {
                                                p.surface
                                            })
                                            .border_1()
                                            .border_color(if is_selected {
                                                p.accent
                                            } else {
                                                p.island_border
                                            })
                                            .cursor_pointer()
                                            .hover(|s| s.border_color(p.accent))
                                            .on_click(cx.listener(
                                                move |this, ev: &ClickEvent, _, cx| {
                                                    let double = ev.click_count() >= 2;
                                                    this.select_entry(
                                                        name_select.clone(),
                                                        double,
                                                        cx,
                                                    );
                                                },
                                            ))
                                            .flex()
                                            .flex_col()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .h(px(96.0))
                                                    .rounded(px(6.0))
                                                    .bg(p.canvas)
                                                    .overflow_hidden()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(if let Some(render_img) = cached_img {
                                                        img(render_img)
                                                            .size_full()
                                                            .object_fit(ObjectFit::Cover)
                                                            .into_any_element()
                                                    } else {
                                                        div()
                                                            .flex()
                                                            .flex_col()
                                                            .items_center()
                                                            .gap(px(4.0))
                                                            .child(icon_svg(
                                                                icons::IMAGE,
                                                                px(22.0),
                                                                fmt_fg,
                                                            ))
                                                            .child(
                                                                div()
                                                                    .text_size(px(10.0))
                                                                    .text_color(p.text_subtle)
                                                                    .child(format!(
                                                                        "{}×{}",
                                                                        entry.orig_width,
                                                                        entry.orig_height
                                                                    )),
                                                            )
                                                            .into_any_element()
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(p.text_bright)
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .text_ellipsis()
                                                    .child(entry_basename(&entry.name).to_string()),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .child(badge_pill(
                                                        entry.orig_format.as_str().to_uppercase(),
                                                        fmt_fg,
                                                        fmt_bg,
                                                    ))
                                                    .child(
                                                        div()
                                                            .text_size(px(10.5))
                                                            .text_color(p.text_muted)
                                                            .child(format_bytes(
                                                                entry.orig_size_bytes,
                                                            )),
                                                    ),
                                            )
                                            .into_any_element(),
                                    );
                                }

                                div()
                                    .id(("grid-row", row_idx))
                                    .w_full()
                                    .pb(px(10.0))
                                    .flex()
                                    .flex_row()
                                    .gap(px(10.0))
                                    .children(cards)
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .size_full()
                .track_scroll(&self.archive_grid_scroll),
            )
            .vertical_scrollbar(&self.archive_grid_scroll)
            .into_any_element()
    }

    /// Pack Studio: Virtualized queue + full interactive compression workbench.
    fn render_pack_studio(&self, p: &IdeaPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let total_staged_bytes: u64 = self.staging_items.iter().map(|i| i.size_bytes).sum();
        let staged_count = self.staging_items.len();
        let cfg = &self.pack_config;
        let busy = self.is_busy();
        let presets = [
            QualityPreset::Fast,
            QualityPreset::Balanced,
            QualityPreset::High,
            QualityPreset::Ultra,
            QualityPreset::Lossless,
        ];

        let toggle_chip = |id: &'static str, label: &'static str, active: bool| {
            div()
                .id(id)
                .px(px(10.0))
                .py(px(5.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(if active { p.accent } else { p.control_border })
                .bg(if active { p.selection_soft } else { p.surface })
                .text_size(px(11.5))
                .font_weight(if active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active { p.text_bright } else { p.text_muted })
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(label)
        };

        let out_display = cfg
            .output_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "尚未指定输出路径（点击右侧“选择路径...”）".to_string());

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_row()
            // Left Column: Virtualized Staging Photo Queue
            .child(
                div()
                    .w(px(320.0))
                    .h_full()
                    .border_r_1()
                    .border_color(p.divider)
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .p(px(10.0))
                            .border_b_1()
                            .border_color(p.divider)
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
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_bright)
                                            .child("待压缩照片队列"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(p.text_muted)
                                            .child(format!(
                                                "{staged_count} 张 · {}",
                                                format_bytes(total_staged_bytes)
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .id("pack-add-folder")
                                            .flex_1()
                                            .h(px(28.0))
                                            .px(px(8.0))
                                            .rounded(px(6.0))
                                            .bg(p.accent)
                                            .text_color(rgb(0xFFFFFF))
                                            .text_size(px(11.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .gap(px(5.0))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(p.accent_hover))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.prompt_add_folder_to_pack(cx);
                                            }))
                                            .child(icon_svg(
                                                icons::FOLDER_OPEN,
                                                px(13.0),
                                                rgb(0xFFFFFF).into(),
                                            ))
                                            .child("添加目录"),
                                    )
                                    .child(
                                        div()
                                            .id("pack-add-files")
                                            .flex_1()
                                            .h(px(28.0))
                                            .px(px(8.0))
                                            .rounded(px(6.0))
                                            .bg(p.surface)
                                            .border_1()
                                            .border_color(p.control_border)
                                            .text_color(p.text_bright)
                                            .text_size(px(11.5))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .gap(px(5.0))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(p.surface_hover))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.prompt_add_files_to_pack(cx);
                                            }))
                                            .child(icon_svg(icons::PLUS, px(13.0), p.text))
                                            .child("添加照片"),
                                    )
                                    .when(staged_count > 0, |el| {
                                        el.child(
                                            div()
                                                .id("pack-clear-queue")
                                                .size(px(28.0))
                                                .rounded(px(6.0))
                                                .bg(p.surface)
                                                .border_1()
                                                .border_color(p.island_border)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .hover(|s| s.bg(p.danger_bg))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.staging_items.clear();
                                                    cx.notify();
                                                }))
                                                .child(icon_svg(icons::TRASH, px(13.0), p.danger)),
                                        )
                                    }),
                            ),
                    )
                    .child(if staged_count == 0 {
                        div()
                            .flex_1()
                            .p(px(16.0))
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(10.0))
                            .child(icon_svg(icons::PACKAGE_PLUS, px(30.0), p.text_subtle))
                            .child(
                                div()
                                    .text_center()
                                    .text_size(px(12.0))
                                    .text_color(p.text_muted)
                                    .child("点击上方“添加目录 / 添加照片”\n或直接从资源管理器拖入照片文件夹"),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .p(px(6.0))
                            .child(
                                uniform_list(
                                    "pack-staging-vlist",
                                    staged_count,
                                    cx.processor(|this, range: Range<usize>, _window, cx| {
                                        let p = this.palette();
                                        range
                                            .filter_map(|idx| {
                                                let item = this.staging_items.get(idx)?;
                                                let (fg, bg) = format_colors(item.format, &p);
                                                Some(
                                                    div()
                                                        .id(("staged-row", idx))
                                                        .w_full()
                                                        .h(px(28.0))
                                                        .px(px(8.0))
                                                        .rounded(px(6.0))
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .gap(px(6.0))
                                                        .hover(|s| s.bg(p.surface))
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(6.0))
                                                                .child(badge_pill(
                                                                    item.format
                                                                        .as_str()
                                                                        .to_uppercase(),
                                                                    fg,
                                                                    bg,
                                                                ))
                                                                .child(
                                                                    div()
                                                                        .flex_1()
                                                                        .min_w_0()
                                                                        .overflow_hidden()
                                                                        .whitespace_nowrap()
                                                                        .text_ellipsis()
                                                                        .text_size(px(11.5))
                                                                        .text_color(p.text)
                                                                        .child(
                                                                            item.entry_name.clone(),
                                                                        ),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(5.0))
                                                                .child(
                                                                    div()
                                                                        .text_size(px(10.5))
                                                                        .text_color(p.text_subtle)
                                                                        .child(format_bytes(
                                                                            item.size_bytes,
                                                                        )),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .id(("rm-staged", idx))
                                                                        .size(px(18.0))
                                                                        .rounded(px(4.0))
                                                                        .flex()
                                                                        .items_center()
                                                                        .justify_center()
                                                                        .cursor_pointer()
                                                                        .hover(|s| {
                                                                            s.bg(p.danger_bg)
                                                                        })
                                                                        .on_click(cx.listener(
                                                                            move |this, _, _, cx| {
                                                                                if idx
                                                                                    < this
                                                                                        .staging_items
                                                                                        .len()
                                                                                {
                                                                                    this.staging_items
                                                                                        .remove(idx);
                                                                                    cx.notify();
                                                                                }
                                                                            },
                                                                        ))
                                                                        .child(icon_svg(
                                                                            icons::CLOSE,
                                                                            px(11.0),
                                                                            p.text_muted,
                                                                        )),
                                                                ),
                                                        ),
                                                )
                                            })
                                            .collect::<Vec<_>>()
                                    }),
                                )
                                .size_full()
                                .track_scroll(&self.staging_list_scroll),
                            )
                            .vertical_scrollbar(&self.staging_list_scroll)
                            .into_any_element()
                    }),
            )
            // Right Column: Compression Settings & Run Action
            .child(
                div()
                    .id("pack-settings-scroll")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scrollbar()
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    // Section 1: Compression Preset Cards
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_bright)
                                    .child("压缩预设 (Preset)"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(8.0))
                                    .children(presets.into_iter().enumerate().map(|(i, preset)| {
                                        let active = cfg.preset == preset;
                                        div()
                                            .id(("preset-card", i))
                                            .w(px(178.0))
                                            .p(px(10.0))
                                            .rounded(px(8.0))
                                            .border_1()
                                            .border_color(if active {
                                                p.accent
                                            } else {
                                                p.island_border
                                            })
                                            .bg(if active {
                                                p.selection_soft
                                            } else {
                                                p.surface
                                            })
                                            .cursor_pointer()
                                            .hover(|s| s.border_color(p.accent))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.pack_config.preset = preset;
                                                cx.notify();
                                            }))
                                            .flex()
                                            .flex_col()
                                            .gap(px(3.0))
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(if active {
                                                        p.text_bright
                                                    } else {
                                                        p.text
                                                    })
                                                    .child(preset_title(preset)),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.5))
                                                    .text_color(p.text_muted)
                                                    .child(preset_desc(preset)),
                                            )
                                    })),
                            ),
                    )
                    // Section 2: Output Path
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_bright)
                                    .child("输出归档路径 (.imgz)"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .h(px(30.0))
                                            .px(px(10.0))
                                            .rounded(px(6.0))
                                            .bg(p.surface)
                                            .border_1()
                                            .border_color(p.control_border)
                                            .flex()
                                            .items_center()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(11.5))
                                            .text_color(if cfg.output_path.is_some() {
                                                p.text_bright
                                            } else {
                                                p.text_subtle
                                            })
                                            .child(out_display),
                                    )
                                    .child(
                                        div()
                                            .id("pack-pick-output")
                                            .h(px(30.0))
                                            .px(px(12.0))
                                            .rounded(px(6.0))
                                            .bg(p.surface)
                                            .border_1()
                                            .border_color(p.control_border)
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .text_size(px(11.5))
                                            .text_color(p.text_bright)
                                            .hover(|s| s.bg(p.surface_hover))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.prompt_pack_output_path(cx);
                                            }))
                                            .child("选择路径..."),
                                    ),
                            ),
                    )
                    // Section 3: Fine-grained Encoder Options
                    .child(
                        div()
                            .p(px(12.0))
                            .rounded(px(8.0))
                            .bg(p.tool_island_bg)
                            .border_1()
                            .border_color(p.island_border)
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_bright)
                                    .child("编码器高级参数"),
                            )
                            // GOP Chunk Size Pills
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(p.text)
                                                    .child("封闭 GOP 块大小 (帧/块)"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.5))
                                                    .text_color(p.text_subtle)
                                                    .child("小块随机取图更快，大块压缩率更高"),
                                            ),
                                    )
                                    .child(div().flex().items_center().gap(px(4.0)).children(
                                        [16u32, 32, 48, 64, 96, 128].into_iter().map(|g| {
                                            let active = cfg.gop_size == g;
                                            div()
                                                .id(("gop-opt", g as usize))
                                                .px(px(8.0))
                                                .py(px(4.0))
                                                .rounded(px(5.0))
                                                .border_1()
                                                .border_color(if active {
                                                    p.accent
                                                } else {
                                                    p.control_border
                                                })
                                                .bg(if active {
                                                    p.selection_soft
                                                } else {
                                                    p.surface
                                                })
                                                .text_size(px(11.0))
                                                .text_color(if active {
                                                    p.text_bright
                                                } else {
                                                    p.text_muted
                                                })
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.pack_config.gop_size = g;
                                                    cx.notify();
                                                }))
                                                .child(format!("{g}"))
                                        }),
                                    )),
                            )
                            // Chroma Mode Override
                            .when(!cfg.preset.is_lossless(), |el| {
                                el.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(p.text)
                                                .child("色度抽样 (Chroma)"),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(5.0))
                                                .child(
                                                    toggle_chip(
                                                        "chroma-auto",
                                                        "跟随预设",
                                                        cfg.chroma.is_none(),
                                                    )
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.pack_config.chroma = None;
                                                        cx.notify();
                                                    })),
                                                )
                                                .child(
                                                    toggle_chip(
                                                        "chroma-420",
                                                        "YUV 4:2:0",
                                                        cfg.chroma == Some(ChromaMode::Yuv420),
                                                    )
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.pack_config.chroma =
                                                            Some(ChromaMode::Yuv420);
                                                        cx.notify();
                                                    })),
                                                )
                                                .child(
                                                    toggle_chip(
                                                        "chroma-444",
                                                        "YUV 4:4:4",
                                                        cfg.chroma == Some(ChromaMode::Yuv444),
                                                    )
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.pack_config.chroma =
                                                            Some(ChromaMode::Yuv444);
                                                        cx.notify();
                                                    })),
                                                ),
                                        ),
                                )
                            })
                            // Quality Override Stepper
                            .when(!cfg.preset.is_lossless(), |el| {
                                el.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(8.0))
                                        .child(
                                            toggle_chip(
                                                "pack-custom-q-toggle",
                                                if cfg.use_custom_quality {
                                                    "自定义画质：已开启"
                                                } else {
                                                    "自定义画质：跟随预设"
                                                },
                                                cfg.use_custom_quality,
                                            )
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.pack_config.use_custom_quality =
                                                    !this.pack_config.use_custom_quality;
                                                cx.notify();
                                            })),
                                        )
                                        .when(cfg.use_custom_quality, |el| {
                                            el.child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .child(
                                                        div()
                                                            .id("pack-q-dec")
                                                            .size(px(24.0))
                                                            .rounded(px(5.0))
                                                            .bg(p.surface)
                                                            .border_1()
                                                            .border_color(p.control_border)
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .hover(|s| s.bg(p.surface_hover))
                                                            .on_click(cx.listener(
                                                                |this, _, _, cx| {
                                                                    this.pack_config.quality = this
                                                                        .pack_config
                                                                        .quality
                                                                        .saturating_sub(5)
                                                                        .max(10);
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .child(icon_svg(
                                                                icons::MINUS,
                                                                px(12.0),
                                                                p.text,
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .w(px(52.0))
                                                            .text_center()
                                                            .text_size(px(12.0))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(p.text_bright)
                                                            .child(format!("Q {}", cfg.quality)),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("pack-q-inc")
                                                            .size(px(24.0))
                                                            .rounded(px(5.0))
                                                            .bg(p.surface)
                                                            .border_1()
                                                            .border_color(p.control_border)
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .hover(|s| s.bg(p.surface_hover))
                                                            .on_click(cx.listener(
                                                                |this, _, _, cx| {
                                                                    this.pack_config.quality = (this
                                                                        .pack_config
                                                                        .quality
                                                                        + 5)
                                                                    .min(100);
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .child(icon_svg(
                                                                icons::PLUS,
                                                                px(12.0),
                                                                p.text,
                                                            )),
                                                    ),
                                            )
                                        }),
                                )
                            })
                            // Speed Override Stepper
                            .when(!cfg.preset.is_lossless(), |el| {
                                el.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(8.0))
                                        .child(
                                            toggle_chip(
                                                "pack-custom-speed-toggle",
                                                if cfg.use_custom_speed {
                                                    "编码速度：自定义"
                                                } else {
                                                    "编码速度：跟随预设"
                                                },
                                                cfg.use_custom_speed,
                                            )
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.pack_config.use_custom_speed =
                                                    !this.pack_config.use_custom_speed;
                                                cx.notify();
                                            })),
                                        )
                                        .when(cfg.use_custom_speed, |el| {
                                            el.child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .child(
                                                        div()
                                                            .id("pack-spd-dec")
                                                            .size(px(24.0))
                                                            .rounded(px(5.0))
                                                            .bg(p.surface)
                                                            .border_1()
                                                            .border_color(p.control_border)
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .hover(|s| s.bg(p.surface_hover))
                                                            .on_click(cx.listener(
                                                                |this, _, _, cx| {
                                                                    this.pack_config.speed = this
                                                                        .pack_config
                                                                        .speed
                                                                        .saturating_sub(1);
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .child(icon_svg(
                                                                icons::MINUS,
                                                                px(12.0),
                                                                p.text,
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .w(px(56.0))
                                                            .text_center()
                                                            .text_size(px(12.0))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(p.text_bright)
                                                            .child(format!("S {}", cfg.speed)),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("pack-spd-inc")
                                                            .size(px(24.0))
                                                            .rounded(px(5.0))
                                                            .bg(p.surface)
                                                            .border_1()
                                                            .border_color(p.control_border)
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .hover(|s| s.bg(p.surface_hover))
                                                            .on_click(cx.listener(
                                                                |this, _, _, cx| {
                                                                    this.pack_config.speed = (this
                                                                        .pack_config
                                                                        .speed
                                                                        + 1)
                                                                    .min(10);
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .child(icon_svg(
                                                                icons::PLUS,
                                                                px(12.0),
                                                                p.text,
                                                            )),
                                                    ),
                                            )
                                        }),
                                )
                            })
                            // Smart Sort & Metadata Preservation toggles
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        toggle_chip(
                                            "pack-smart-sort",
                                            if cfg.smart_sort {
                                                "✓ 感知相似度重排 (Smart Sort)"
                                            } else {
                                                "○ 感知相似度重排 (Smart Sort)"
                                            },
                                            cfg.smart_sort,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.pack_config.smart_sort =
                                                !this.pack_config.smart_sort;
                                            cx.notify();
                                        })),
                                    )
                                    .child(
                                        toggle_chip(
                                            "pack-preserve-meta",
                                            if cfg.preserve_metadata {
                                                "✓ 无损保留 EXIF / ICC 元数据"
                                            } else {
                                                "○ 剥离 EXIF / ICC 元数据"
                                            },
                                            cfg.preserve_metadata,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.pack_config.preserve_metadata =
                                                !this.pack_config.preserve_metadata;
                                            cx.notify();
                                        })),
                                    ),
                            ),
                    )
                    // Run Compression CTA Footer
                    .child(
                        div()
                            .p(px(12.0))
                            .rounded(px(8.0))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.island_border)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_bright)
                                            .child(format!(
                                                "已就绪：{staged_count} 张照片 · {}",
                                                format_bytes(total_staged_bytes)
                                            )),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(p.text_muted)
                                            .child(format!(
                                                "预设 {} · GOP {} · 预计可压缩 {}",
                                                cfg.preset.as_str(),
                                                cfg.gop_size,
                                                if cfg.preset.is_lossless() {
                                                    "40%–85%"
                                                } else {
                                                    "85%–98%"
                                                }
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .id("pack-run-cta")
                                    .h(px(34.0))
                                    .px(px(16.0))
                                    .rounded(px(7.0))
                                    .bg(if busy || staged_count == 0 {
                                        p.surface_active
                                    } else {
                                        p.run_green
                                    })
                                    .text_color(if busy || staged_count == 0 {
                                        p.text_subtle
                                    } else {
                                        rgb(0xFFFFFF).into()
                                    })
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .when(!busy && staged_count > 0, |el| {
                                        el.cursor_pointer().hover(|s| s.bg(p.run_green_hover))
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_pack_job(cx);
                                    }))
                                    .child(icon_svg(
                                        icons::PLAY,
                                        px(13.0),
                                        if busy || staged_count == 0 {
                                            p.text_subtle
                                        } else {
                                            rgb(0xFFFFFF).into()
                                        },
                                    ))
                                    .child("开始压缩打包"),
                            ),
                    ),
            )
    }
}
