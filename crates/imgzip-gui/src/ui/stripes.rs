use crate::app::ImgZipApp;
use crate::assets::icons;
use crate::model::{LeftPanelMode, RightPanelMode};
use crate::theme::IdeaPalette;
use crate::ui::icon_svg;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

fn stripe_button(
    id: &'static str,
    icon: &'static str,
    active: bool,
    accent: Hsla,
    alert_dot: bool,
    p: &IdeaPalette,
) -> Stateful<Div> {
    let fg = if active { accent } else { p.text_muted };

    div()
        .id(id)
        .relative()
        .size(px(30.0))
        .rounded(px(7.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(if active {
            p.selection_bg
        } else {
            Hsla::transparent_black()
        })
        .hover(|s| {
            s.bg(if active {
                p.selection_bg
            } else {
                p.surface_hover
            })
        })
        .child(icon_svg(icon, px(16.0), fg))
        .when(alert_dot, |el| {
            el.child(
                div()
                    .absolute()
                    .top(px(5.0))
                    .right(px(5.0))
                    .size(px(6.0))
                    .rounded(px(99.0))
                    .bg(p.danger),
            )
        })
}

impl ImgZipApp {
    /// Left 36px IntelliJ IDEA Tool Window Stripe — purely toggles Left & Bottom Tool Islands (no duplicate actions).
    pub fn render_left_stripe(&self, p: &IdeaPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let tree_active = self.show_left_island && self.left_panel_mode == LeftPanelMode::Tree;
        let buckets_active =
            self.show_left_island && self.left_panel_mode == LeftPanelMode::Buckets;

        div()
            .w(px(36.0))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_between()
            .py(px(4.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(5.0))
                    // Toggle Archive Directory Tree Island
                    .child(
                        stripe_button("stripe-tree", icons::FOLDER, tree_active, p.info, false, p)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.show_left_island
                                    && this.left_panel_mode == LeftPanelMode::Tree
                                {
                                    this.show_left_island = false;
                                } else {
                                    this.show_left_island = true;
                                    this.left_panel_mode = LeftPanelMode::Tree;
                                }
                                cx.notify();
                            })),
                    )
                    // Toggle Buckets & GOP Chunks Island
                    .child(
                        stripe_button(
                            "stripe-buckets",
                            icons::LAYERS,
                            buckets_active,
                            p.purple,
                            false,
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.show_left_island
                                && this.left_panel_mode == LeftPanelMode::Buckets
                            {
                                this.show_left_island = false;
                            } else {
                                this.show_left_island = true;
                                this.left_panel_mode = LeftPanelMode::Buckets;
                            }
                            cx.notify();
                        })),
                    ),
            )
            // Bottom of Left Stripe: Toggle Task Console Island
            .child(
                div().flex().flex_col().items_center().child(
                    stripe_button(
                        "stripe-console",
                        icons::TERMINAL,
                        self.show_bottom_island,
                        p.accent,
                        self.unread_console_error,
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_bottom_island = !this.show_bottom_island;
                        if this.show_bottom_island {
                            this.unread_console_error = false;
                        }
                        cx.notify();
                    })),
                ),
            )
    }

    /// Right 36px IntelliJ IDEA Tool Window Stripe — purely toggles Right Inspector Island views.
    pub fn render_right_stripe(&self, p: &IdeaPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let preview_active =
            self.show_right_island && self.right_panel_mode == RightPanelMode::Preview;
        let stats_active = self.show_right_island && self.right_panel_mode == RightPanelMode::Stats;

        div()
            .w(px(36.0))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_between()
            .py(px(4.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(5.0))
                    // Toggle Live Image Preview Island
                    .child(
                        stripe_button(
                            "stripe-preview",
                            icons::EYE,
                            preview_active,
                            p.teal,
                            false,
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.show_right_island
                                && this.right_panel_mode == RightPanelMode::Preview
                            {
                                this.show_right_island = false;
                            } else {
                                this.show_right_island = true;
                                this.right_panel_mode = RightPanelMode::Preview;
                            }
                            cx.notify();
                        })),
                    )
                    // Toggle Archive Analytics & Properties Island
                    .child(
                        stripe_button(
                            "stripe-stats",
                            icons::CHART,
                            stats_active,
                            p.orange,
                            false,
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.show_right_island
                                && this.right_panel_mode == RightPanelMode::Stats
                            {
                                this.show_right_island = false;
                            } else {
                                this.show_right_island = true;
                                this.right_panel_mode = RightPanelMode::Stats;
                            }
                            cx.notify();
                        })),
                    ),
            )
            .child(div())
    }
}
