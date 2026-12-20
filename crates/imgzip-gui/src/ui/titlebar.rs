use crate::app::{ActiveModal, ExtractTargetMode, ImgZipApp};
use crate::assets::icons;
use crate::model::{WorkspaceTab, format_bytes, preset_title};
use crate::theme::{IdeaPalette, IslandsMode};
use crate::ui::{badge_pill, icon_svg};
use gpui_kit::component::{Icon, IconName, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

impl ImgZipApp {
    /// Authentic IntelliJ IDEA New UI Window Header (`40px`).
    ///
    /// Crucial Windows hit-testing design:
    /// - Left & right interactive control groups live in normal `HTCLIENT` space so every button,
    ///   dropdown, and toggle receives 100% reliable clicks without Windows `HTCAPTION` swallowing mouse-up.
    /// - Only the flexible middle spacer carries `WindowControlArea::Drag` (`HTCAPTION`), providing
    ///   native window dragging, Aero Snap, and double-click maximize.
    /// - Far-right minimize / maximize / close buttons carry native `WindowControlArea::{Min, Max, Close}`
    ///   for native Windows 11 Snap Layouts & window actions.
    pub fn render_titlebar(
        &self,
        p: &IdeaPalette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let has_archive = self.archive.is_some();
        let busy = self.is_busy();
        let checked_count = self.checked_entries.len();
        let is_maximized = window.is_maximized();

        let (project_initials, project_title, project_subtitle) = match &self.archive {
            Some(arch) => {
                let initials: String = arch
                    .display_name
                    .chars()
                    .filter(|c| c.is_alphanumeric())
                    .take(2)
                    .collect::<String>()
                    .to_uppercase();
                let initials = if initials.is_empty() {
                    "IZ".to_string()
                } else {
                    initials
                };
                let sub = format!(
                    "{} 张 · {}",
                    arch.stats.photo_count,
                    format_bytes(arch.stats.archive_total_bytes)
                );
                (initials, arch.display_name.clone(), sub)
            }
            None => (
                "IZ".to_string(),
                "imgzip Studio".to_string(),
                "点击切换 / 打开".to_string(),
            ),
        };

        let (preset_badge, run_label) = match self.active_tab {
            WorkspaceTab::PackStudio => (
                preset_title(self.pack_config.preset).to_string(),
                if self.staging_items.is_empty() {
                    "添加目录".to_string()
                } else {
                    format!("打包 {} 张", self.staging_items.len())
                },
            ),
            WorkspaceTab::Archive => match &self.archive {
                Some(arch) => (
                    format!("Preset: {}", arch.stats.preset),
                    "全部解压".to_string(),
                ),
                None => ("AV1 · Zstd".to_string(), "新建压缩".to_string()),
            },
        };

        let toolbar_btn = |id: &'static str, icon: &'static str, label: String, icon_color: Hsla| {
            div()
                .id(id)
                .h(px(26.0))
                .px(px(8.0))
                .rounded(px(6.0))
                .flex()
                .items_center()
                .gap(px(5.0))
                .text_size(px(12.0))
                .text_color(if busy { p.text_subtle } else { p.text })
                .when(!busy, |el| {
                    el.cursor_pointer()
                        .hover(|s| s.bg(p.surface_hover).text_color(p.text_bright))
                        .active(|s| s.bg(p.surface_active))
                })
                .child(icon_svg(
                    icon,
                    px(14.0),
                    if busy { p.text_subtle } else { icon_color },
                ))
                .child(label)
        };

        div()
            .id("idea-titlebar")
            .h(px(40.0))
            .w_full()
            .flex_shrink_0()
            .bg(p.canvas)
            .flex()
            .flex_row()
            .items_center()
            .pl(px(10.0))
            // 1. Left Interactive Controls (HTCLIENT — clicks always fire immediately!)
            .child(
                div()
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    // Brand Logo
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(24.0))
                            .rounded(px(6.0))
                            .child(img(icons::LOGO).size(px(22.0))),
                    )
                    // JetBrains Project Switcher Dropdown Trigger
                    .child(
                        div()
                            .id("tb-project-pill")
                            .h(px(28.0))
                            .px(px(7.0))
                            .rounded(px(7.0))
                            .bg(if self.project_menu_open {
                                p.surface_hover
                            } else {
                                p.surface
                            })
                            .border_1()
                            .border_color(if self.project_menu_open {
                                p.accent
                            } else {
                                p.island_border
                            })
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(p.surface_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.project_menu_open = !this.project_menu_open;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .size(px(18.0))
                                    .rounded(px(5.0))
                                    .bg(linear_gradient(
                                        135.0,
                                        linear_color_stop(p.accent, 0.0),
                                        linear_color_stop(p.purple, 1.0),
                                    ))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(9.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(0xFFFFFF))
                                    .child(project_initials),
                            )
                            .child(
                                div()
                                    .max_w(px(180.0))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_bright)
                                    .child(project_title),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(p.text_subtle)
                                    .child(project_subtitle),
                            )
                            .child(icon_svg(icons::CHEVRON_DOWN, px(12.0), p.text_muted)),
                    )
                    .child(div().w(px(1.0)).h(px(16.0)).mx(px(2.0)).bg(p.divider))
                    // Contextual Live Actions (Zero disabled dead buttons, zero duplicates!)
                    .when(has_archive, |el| {
                        let extract_label = if checked_count > 0 {
                            format!("提取已选 ({checked_count})")
                        } else {
                            "提取当前".to_string()
                        };
                        el.child(
                            toolbar_btn(
                                "tb-open-another",
                                icons::FOLDER_OPEN,
                                "打开".to_string(),
                                p.info,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.prompt_open_archive(cx);
                            })),
                        )
                        .child(
                            toolbar_btn(
                                "tb-extract-sel",
                                icons::EXTRACT,
                                extract_label,
                                p.teal,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.is_busy() {
                                    return;
                                }
                                if !this.checked_entries.is_empty() {
                                    this.active_modal = Some(ActiveModal::ExtractOptions {
                                        mode: ExtractTargetMode::Selected,
                                    });
                                    cx.notify();
                                } else {
                                    this.extract_single_selected_photo(cx);
                                }
                            })),
                        )
                        .child(
                            toolbar_btn(
                                "tb-verify",
                                icons::SHIELD_CHECK,
                                "CRC32 校验".to_string(),
                                p.warning,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.run_verify_archive(cx);
                            })),
                        )
                    })
                    .when(!has_archive, |el| {
                        el.child(
                            toolbar_btn(
                                "tb-open-empty",
                                icons::FOLDER_OPEN,
                                "打开归档".to_string(),
                                p.info,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.prompt_open_archive(cx);
                            })),
                        )
                    }),
            )
            // 2. Flexible Middle Drag Region (HTCAPTION — native Windows drag & double-click maximize!)
            .child(
                div()
                    .id("tb-drag-spacer")
                    .flex_1()
                    .min_w(px(24.0))
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            // 3. Right Interactive Controls (HTCLIENT — Run Widget + Compact + Theme Switcher)
            .child(
                div()
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .pr(px(8.0))
                    // Iconic JetBrains Run Widget Pill
                    .child(
                        div()
                            .h(px(28.0))
                            .pl(px(9.0))
                            .pr(px(3.0))
                            .rounded(px(7.0))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.island_border)
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(p.text_muted)
                                    .child(preset_badge),
                            )
                            .child(div().w(px(1.0)).h(px(14.0)).bg(p.divider))
                            .child(
                                div()
                                    .id("tb-run-widget-btn")
                                    .h(px(22.0))
                                    .px(px(8.0))
                                    .rounded(px(5.0))
                                    .bg(if busy {
                                        p.surface_active
                                    } else {
                                        p.run_green_bg
                                    })
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .when(!busy, |el| {
                                        el.cursor_pointer().hover(|s| s.bg(p.run_green))
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if this.is_busy() {
                                            return;
                                        }
                                        this.project_menu_open = false;
                                        match this.active_tab {
                                            WorkspaceTab::PackStudio => {
                                                if this.staging_items.is_empty() {
                                                    this.prompt_add_folder_to_pack(cx);
                                                } else {
                                                    this.start_pack_job(cx);
                                                }
                                            }
                                            WorkspaceTab::Archive => {
                                                if this.archive.is_some() {
                                                    this.active_modal =
                                                        Some(ActiveModal::ExtractOptions {
                                                            mode: ExtractTargetMode::All,
                                                        });
                                                    cx.notify();
                                                } else {
                                                    this.active_tab = WorkspaceTab::PackStudio;
                                                    cx.notify();
                                                }
                                            }
                                        }
                                    }))
                                    .child(icon_svg(
                                        icons::PLAY,
                                        px(12.0),
                                        if busy { p.text_subtle } else { p.run_green },
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(if busy {
                                                p.text_subtle
                                            } else {
                                                p.text_bright
                                            })
                                            .child(run_label),
                                    ),
                            ),
                    )
                    // Compact density toggle
                    .child(
                        div()
                            .id("tb-compact-toggle")
                            .h(px(26.0))
                            .px(px(7.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(if self.compact_mode {
                                p.accent_muted
                            } else {
                                Hsla::transparent_black()
                            })
                            .hover(|s| s.bg(p.surface_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_compact_mode(cx);
                            }))
                            .child(icon_svg(
                                icons::COMPACT,
                                px(13.5),
                                if self.compact_mode {
                                    p.accent
                                } else {
                                    p.text_muted
                                },
                            )),
                    )
                    // Islands Dark / Light Theme Switcher
                    .child(
                        div()
                            .id("tb-theme-toggle")
                            .h(px(26.0))
                            .px(px(7.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.surface_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_theme(cx);
                            }))
                            .child(icon_svg(
                                match self.theme_mode {
                                    IslandsMode::Dark => icons::MOON,
                                    IslandsMode::Light => icons::SUN,
                                },
                                px(14.0),
                                match self.theme_mode {
                                    IslandsMode::Dark => p.info,
                                    IslandsMode::Light => p.warning,
                                },
                            )),
                    ),
            )
            // 4. Native Windows Minimize / Maximize / Close Controls
            .child(
                div()
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .id("win-ctrl-min")
                            .w(px(42.0))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(p.text_muted)
                            .hover(|s| s.bg(p.surface_hover).text_color(p.text_bright))
                            .active(|s| s.bg(p.surface_active))
                            .window_control_area(WindowControlArea::Min)
                            .child(Icon::new(IconName::WindowMinimize).small()),
                    )
                    .child(
                        div()
                            .id("win-ctrl-max")
                            .w(px(42.0))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(p.text_muted)
                            .hover(|s| s.bg(p.surface_hover).text_color(p.text_bright))
                            .active(|s| s.bg(p.surface_active))
                            .window_control_area(WindowControlArea::Max)
                            .child(
                                Icon::new(if is_maximized {
                                    IconName::WindowRestore
                                } else {
                                    IconName::WindowMaximize
                                })
                                .small(),
                            ),
                    )
                    .child(
                        div()
                            .id("win-ctrl-close")
                            .w(px(44.0))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(p.text_muted)
                            .hover(|s| s.bg(p.danger).text_color(rgb(0xFFFFFF)))
                            .active(|s| s.bg(p.danger))
                            .window_control_area(WindowControlArea::Close)
                            .child(Icon::new(IconName::WindowClose).small()),
                    ),
            )
    }

    /// Floating JetBrains Project Switcher Popover Menu anchored below the top-left project pill.
    pub fn render_project_dropdown(
        &self,
        p: &IdeaPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let menu_item = |id: &'static str,
                         icon: &'static str,
                         icon_color: Hsla,
                         label: &'static str,
                         shortcut: Option<&'static str>| {
            div()
                .id(id)
                .h(px(30.0))
                .px(px(10.0))
                .rounded(px(6.0))
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .hover(|s| s.bg(p.surface_hover))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(icon_svg(icon, px(14.0), icon_color))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(p.text_bright)
                                .child(label),
                        ),
                )
                .when_some(shortcut, |el, sc| {
                    el.child(badge_pill(sc, p.text_subtle, p.island_bg))
                })
        };

        div()
            .id("project-menu-dismiss")
            .absolute()
            .inset_0()
            .on_click(cx.listener(|this, _, _, cx| {
                this.project_menu_open = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("project-menu-card")
                    .absolute()
                    .top(px(42.0))
                    .left(px(38.0))
                    .w(px(290.0))
                    .p(px(6.0))
                    .rounded(px(10.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.control_border)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        menu_item(
                            "pm-open",
                            icons::FOLDER_OPEN,
                            p.info,
                            "打开 .imgz 归档...",
                            Some("Ctrl+O"),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.prompt_open_archive(cx);
                        })),
                    )
                    .child(
                        menu_item(
                            "pm-new-pack",
                            icons::PACKAGE_PLUS,
                            p.run_green,
                            "新建压缩工作台",
                            Some("Ctrl+N"),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.project_menu_open = false;
                            this.active_tab = WorkspaceTab::PackStudio;
                            cx.notify();
                        })),
                    )
                    .child(
                        menu_item(
                            "pm-demo",
                            icons::SPARKLES,
                            p.purple,
                            "生成并打开演示归档",
                            None,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.generate_and_open_demo(cx);
                        })),
                    )
                    .when(self.archive.is_some(), |el| {
                        el.child(div().h(px(1.0)).my(px(4.0)).bg(p.divider))
                            .child(
                                menu_item(
                                    "pm-verify",
                                    icons::SHIELD_CHECK,
                                    p.warning,
                                    "CRC32 完整性校验",
                                    Some("Ctrl+Shift+V"),
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.run_verify_archive(cx);
                                })),
                            )
                            .child(
                                menu_item(
                                    "pm-close",
                                    icons::CLOSE,
                                    p.danger,
                                    "关闭当前归档",
                                    None,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_archive(cx);
                                })),
                            )
                    })
                    .when(!self.recent_archives.is_empty(), |el| {
                        el.child(div().h(px(1.0)).my(px(4.0)).bg(p.divider))
                            .child(
                                div()
                                    .px(px(10.0))
                                    .py(px(3.0))
                                    .text_size(px(10.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_subtle)
                                    .child("最近打开"),
                            )
                            .children(self.recent_archives.iter().enumerate().map(|(i, path)| {
                                let name = path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| path.display().to_string());
                                let open_path = path.clone();
                                div()
                                    .id(("pm-recent", i))
                                    .h(px(28.0))
                                    .px(px(10.0))
                                    .rounded(px(6.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(7.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.surface_hover))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_archive_path(open_path.clone(), cx);
                                    }))
                                    .child(icon_svg(icons::ARCHIVE, px(13.0), p.accent))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(11.5))
                                            .text_color(p.text)
                                            .child(name),
                                    )
                            }))
                    }),
            )
    }
}
