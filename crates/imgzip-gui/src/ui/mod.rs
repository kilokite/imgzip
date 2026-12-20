mod bottom_island;
mod center_island;
mod left_island;
mod modals;
mod right_island;
mod statusbar;
mod stripes;
mod titlebar;

use crate::app::{
    CloseModalAction, ImgZipApp, NewPackAction, OpenArchiveAction, SelectNextPhoto,
    SelectPrevPhoto, ToggleThemeAction, UnpackAllAction, VerifyArchiveAction,
};
use crate::theme::IdeaPalette;
use gpui_kit::base::{
    ResizeHandleContext, ResizeHandleRenderer, ResizeHandleState,
    h_resizable as base_h_resizable, resizable_panel, v_resizable as base_v_resizable,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use imgzip_core::ImageFormatKind;
use std::rc::Rc;

/// Custom JetBrains Islands resize handle: invisible at rest so the dark outer canvas forms a clean
/// floating gutter between rounded islands, lighting up with a sleek JetBrains Blue pill on hover/drag.
fn islands_resize_handle(accent: Hsla, gap: Pixels) -> ResizeHandleRenderer {
    Rc::new(move |handle: &ResizeHandleContext, _window, _cx| {
        let state = handle.state();
        let active = !matches!(state, ResizeHandleState::Idle);
        let pill_len = match state {
            ResizeHandleState::Idle => px(0.0),
            ResizeHandleState::Hovered => px(26.0),
            ResizeHandleState::Pressed => px(34.0),
            ResizeHandleState::Dragging => px(48.0),
        };
        let pill_color = match state {
            ResizeHandleState::Dragging => accent,
            ResizeHandleState::Pressed => accent.opacity(0.85),
            _ => accent.opacity(0.55),
        };

        let el = match handle.axis() {
            Axis::Horizontal => div()
                .w(gap)
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .when(active, |d| {
                    d.child(
                        div()
                            .w(px(3.0))
                            .h(pill_len)
                            .rounded(px(99.0))
                            .bg(pill_color),
                    )
                }),
            Axis::Vertical => div()
                .h(gap)
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .when(active, |d| {
                    d.child(
                        div()
                            .h(px(3.0))
                            .w(pill_len)
                            .rounded(px(99.0))
                            .bg(pill_color),
                    )
                }),
        };
        Some(el.into_any_element())
    })
}

/// Render one of our custom ExpUI monochrome SVG icons at the given size and color.
pub fn icon_svg(path: &'static str, size: Pixels, color: Hsla) -> Svg {
    svg().path(path).size(size).text_color(color).flex_shrink_0()
}

/// Compact pill badge used for formats, presets, EXIF/ICC/Alpha tags, and chunk IDs.
pub fn badge_pill(label: impl Into<SharedString>, fg: Hsla, bg: Hsla) -> Div {
    div()
        .px(px(6.0))
        .py(px(1.5))
        .rounded(px(4.0))
        .bg(bg)
        .text_color(fg)
        .text_size(px(10.5))
        .font_weight(FontWeight::MEDIUM)
        .line_height(relative(1.2))
        .flex_shrink_0()
        .child(label.into())
}

/// Semantic format badge colors inspired by JetBrains file-type icons.
pub fn format_colors(fmt: ImageFormatKind, p: &IdeaPalette) -> (Hsla, Hsla) {
    match fmt {
        ImageFormatKind::Jpeg => (p.orange, p.orange_bg),
        ImageFormatKind::Png => (p.info, p.info_bg),
        ImageFormatKind::Webp => (p.teal, p.teal_bg),
        ImageFormatKind::Bmp => (p.purple, p.purple_bg),
        ImageFormatKind::Tiff => (p.warning, p.warning_bg),
    }
}

/// Standard floating rounded JetBrains "Island" container.
pub fn island_container(p: &IdeaPalette, bg: Hsla) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(p.island_radius())
        .bg(bg)
        .border_1()
        .border_color(p.island_border)
}

impl Render for ImgZipApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let gap = p.island_gap(self.compact_mode);
        let handle_renderer = islands_resize_handle(p.accent, gap);

        // Center column (main editor island + optional bottom console island)
        let center_column: AnyElement = if self.show_bottom_island {
            base_v_resizable("center-vertical-islands")
                .with_state(&self.vertical_resizable)
                .with_handle_appearance(handle_renderer.clone())
                .child(
                    resizable_panel()
                        .size_range(px(240.0)..px(2400.0))
                        .child(
                            div()
                                .size_full()
                                .pb(gap * 0.5)
                                .child(self.render_center_island(&p, window, cx)),
                        ),
                )
                .child(
                    resizable_panel()
                        .size(px(195.0))
                        .size_range(px(120.0)..px(460.0))
                        .child(
                            div()
                                .size_full()
                                .pt(gap * 0.5)
                                .child(self.render_bottom_island(&p, cx)),
                        ),
                )
                .into_any_element()
        } else {
            self.render_center_island(&p, window, cx).into_any_element()
        };

        // Main horizontal Islands workspace: [Left Tool Island] [Center Island(s)] [Right Inspector Island]
        let mut h_group = base_h_resizable("main-horizontal-islands")
            .with_state(&self.horizontal_resizable)
            .with_handle_appearance(handle_renderer);

        if self.show_left_island {
            h_group = h_group.child(
                resizable_panel()
                    .size(px(248.0))
                    .size_range(px(190.0)..px(420.0))
                    .child(
                        div()
                            .size_full()
                            .pr(gap * 0.5)
                            .child(self.render_left_island(&p, cx)),
                    ),
            );
        }

        h_group = h_group.child(
            resizable_panel()
                .size_range(px(420.0)..px(3200.0))
                .child(
                    div()
                        .size_full()
                        .when(self.show_left_island, |el| el.pl(gap * 0.5))
                        .when(self.show_right_island, |el| el.pr(gap * 0.5))
                        .child(center_column),
                ),
        );

        if self.show_right_island {
            h_group = h_group.child(
                resizable_panel()
                    .size(px(340.0))
                    .size_range(px(260.0)..px(560.0))
                    .child(
                        div()
                            .size_full()
                            .pl(gap * 0.5)
                            .child(self.render_right_island(&p, cx)),
                    ),
            );
        }

        div()
            .id("imgzip-root")
            .track_focus(&self.focus_handle)
            .key_context("ImgZipApp")
            .on_action(cx.listener(|this, _: &OpenArchiveAction, _, cx| {
                this.prompt_open_archive(cx);
            }))
            .on_action(cx.listener(|this, _: &NewPackAction, _, cx| {
                this.project_menu_open = false;
                this.active_tab = crate::model::WorkspaceTab::PackStudio;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &UnpackAllAction, _, cx| {
                this.project_menu_open = false;
                if this.archive.is_some() && !this.is_busy() {
                    this.active_modal = Some(crate::app::ActiveModal::ExtractOptions {
                        mode: crate::app::ExtractTargetMode::All,
                    });
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &VerifyArchiveAction, _, cx| {
                this.run_verify_archive(cx);
            }))
            .on_action(cx.listener(|this, _: &CloseModalAction, _, cx| {
                let changed = this.active_modal.take().is_some() || this.project_menu_open;
                this.project_menu_open = false;
                if changed {
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &SelectPrevPhoto, _, cx| {
                this.step_selected_photo(-1, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectNextPhoto, _, cx| {
                this.step_selected_photo(1, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleThemeAction, _, cx| {
                this.toggle_theme(cx);
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
                this.handle_dropped_paths(paths.paths().to_vec(), cx);
            }))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.canvas)
            .text_color(p.text)
            .text_size(px(12.5))
            // 1. Unified IntelliJ IDEA Window Header / Main Toolbar
            .child(self.render_titlebar(&p, window, cx))
            // 2. Main Middle Area: Left Stripe + Floating Islands + Right Stripe
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_row()
                    .px(px(2.0))
                    .py(px(2.0))
                    .child(self.render_left_stripe(&p, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .px(px(2.0))
                            .child(h_group),
                    )
                    .child(self.render_right_stripe(&p, cx)),
            )
            // 3. Borderless IntelliJ Islands Status Bar
            .child(self.render_statusbar(&p, cx))
            // 4. Floating Project Switcher Dropdown Menu (IDEA Project Widget)
            .when(self.project_menu_open, |el| {
                el.child(self.render_project_dropdown(&p, cx))
            })
            // 5. Optional Modal Dialog Overlay (Extract Options / Verify Report)
            .when_some(self.active_modal.clone(), |el, modal| {
                el.child(self.render_modal(&modal, &p, cx))
            })
    }
}
