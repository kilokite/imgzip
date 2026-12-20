use crate::app::{ActiveModal, ExtractTargetMode, ImgZipApp};
use crate::assets::icons;
use crate::model::output_format_label;
use crate::theme::IdeaPalette;
use crate::ui::{badge_pill, icon_svg};
use gpui_kit::*;
use imgzip_core::OutputImageFormat;

impl ImgZipApp {
    pub fn render_modal(
        &self,
        modal: &ActiveModal,
        p: &IdeaPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let dialog_body: AnyElement = match modal {
            ActiveModal::ExtractOptions { mode } => {
                self.render_extract_modal(*mode, p, cx).into_any_element()
            }
            ActiveModal::VerifyResult { report, elapsed_ms } => self
                .render_verify_modal(report, *elapsed_ms, p, cx)
                .into_any_element(),
        };

        div()
            .id("modal-backdrop")
            .absolute()
            .inset_0()
            .bg(p.scrim)
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _, _, cx| {
                this.active_modal = None;
                cx.notify();
            }))
            .child(
                div()
                    .id("modal-card-stop")
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(dialog_body),
            )
    }

    fn render_extract_modal(
        &self,
        mode: ExtractTargetMode,
        p: &IdeaPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let cfg = &self.extract_config;
        let title = match mode {
            ExtractTargetMode::All => "全部解压归档 (Unpack All)",
            ExtractTargetMode::Selected => "提取选中照片 (Extract Selected)",
        };
        let count_hint = match mode {
            ExtractTargetMode::All => self
                .archive
                .as_ref()
                .map(|a| format!("共 {} 张照片", a.stats.photo_count))
                .unwrap_or_default(),
            ExtractTargetMode::Selected => {
                let n = if !self.checked_entries.is_empty() {
                    self.checked_entries.len()
                } else {
                    usize::from(self.selected_entry.is_some())
                };
                format!("已选 {n} 张照片")
            }
        };

        let formats = [
            OutputImageFormat::Original,
            OutputImageFormat::Jpeg,
            OutputImageFormat::Png,
            OutputImageFormat::Webp,
            OutputImageFormat::Bmp,
            OutputImageFormat::Tiff,
        ];

        let toggle_row = |id: &'static str, label: &'static str, active: bool| {
            div()
                .id(id)
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(if active { p.accent } else { p.island_border })
                .bg(if active { p.selection_soft } else { p.surface })
                .cursor_pointer()
                .text_size(px(11.5))
                .text_color(if active { p.text_bright } else { p.text_muted })
                .child(format!("{} {}", if active { "✓" } else { "○" }, label))
        };

        div()
            .w(px(460.0))
            .rounded(px(12.0))
            .bg(p.island_bg)
            .border_1()
            .border_color(p.control_border)
            .shadow_lg()
            .overflow_hidden()
            .flex()
            .flex_col()
            // Header
            .child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .border_b_1()
                    .border_color(p.divider)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon_svg(icons::EXTRACT, px(16.0), p.accent))
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_bright)
                                    .child(title),
                            )
                            .child(badge_pill(count_hint, p.info, p.info_bg)),
                    )
                    .child(
                        div()
                            .id("extract-modal-close")
                            .size(px(24.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.surface_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_modal = None;
                                cx.notify();
                            }))
                            .child(icon_svg(icons::CLOSE, px(13.0), p.text_muted)),
                    ),
            )
            // Body
            .child(
                div()
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    // Output Format Selector
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_bright)
                                    .child("输出图像格式"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(6.0))
                                    .children(formats.into_iter().enumerate().map(|(i, fmt)| {
                                        let active = cfg.format == fmt;
                                        div()
                                            .id(("ext-fmt", i))
                                            .px(px(10.0))
                                            .py(px(5.0))
                                            .rounded(px(6.0))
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
                                            .text_size(px(11.5))
                                            .text_color(if active {
                                                p.text_bright
                                            } else {
                                                p.text_muted
                                            })
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.extract_config.format = fmt;
                                                cx.notify();
                                            }))
                                            .child(output_format_label(fmt))
                                    })),
                            ),
                    )
                    // JPEG Quality Stepper
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(p.text)
                                    .child("JPEG 输出质量 (1–100)"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .id("ext-jq-dec")
                                            .size(px(24.0))
                                            .rounded(px(5.0))
                                            .bg(p.surface)
                                            .border_1()
                                            .border_color(p.control_border)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.extract_config.jpeg_quality = this
                                                    .extract_config
                                                    .jpeg_quality
                                                    .saturating_sub(4)
                                                    .max(50);
                                                cx.notify();
                                            }))
                                            .child(icon_svg(icons::MINUS, px(12.0), p.text)),
                                    )
                                    .child(
                                        div()
                                            .w(px(44.0))
                                            .text_center()
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_bright)
                                            .child(format!("{}", cfg.jpeg_quality)),
                                    )
                                    .child(
                                        div()
                                            .id("ext-jq-inc")
                                            .size(px(24.0))
                                            .rounded(px(5.0))
                                            .bg(p.surface)
                                            .border_1()
                                            .border_color(p.control_border)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.extract_config.jpeg_quality =
                                                    (this.extract_config.jpeg_quality + 4).min(100);
                                                cx.notify();
                                            }))
                                            .child(icon_svg(icons::PLUS, px(12.0), p.text)),
                                    ),
                            ),
                    )
                    // Metadata / Mtime / Overwrite Switches
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                toggle_row(
                                    "ext-meta-toggle",
                                    "回写保存的 EXIF 与 ICC 色彩配置",
                                    cfg.preserve_metadata,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.extract_config.preserve_metadata =
                                        !this.extract_config.preserve_metadata;
                                    cx.notify();
                                })),
                            )
                            .child(
                                toggle_row(
                                    "ext-mtime-toggle",
                                    "还原原始文件修改时间 (mtime)",
                                    cfg.preserve_mtime,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.extract_config.preserve_mtime =
                                        !this.extract_config.preserve_mtime;
                                    cx.notify();
                                })),
                            )
                            .child(
                                toggle_row(
                                    "ext-overwrite-toggle",
                                    "允许覆盖目标目录中的同名文件",
                                    cfg.overwrite,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.extract_config.overwrite = !this.extract_config.overwrite;
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            // Footer Actions
            .child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .border_t_1()
                    .border_color(p.divider)
                    .bg(p.tool_island_bg)
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("ext-cancel-btn")
                            .h(px(30.0))
                            .px(px(14.0))
                            .rounded(px(6.0))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.control_border)
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .text_color(p.text)
                            .hover(|s| s.bg(p.surface_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_modal = None;
                                cx.notify();
                            }))
                            .child("取消"),
                    )
                    .child(
                        div()
                            .id("ext-confirm-btn")
                            .h(px(30.0))
                            .px(px(16.0))
                            .rounded(px(6.0))
                            .bg(p.accent)
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(0xFFFFFF))
                            .hover(|s| s.bg(p.accent_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.execute_extract_modal(mode, cx);
                            }))
                            .child(icon_svg(icons::EXTRACT, px(13.0), rgb(0xFFFFFF).into()))
                            .child("选择输出文件夹并解压"),
                    ),
            )
    }

    fn render_verify_modal(
        &self,
        report: &imgzip_core::VerifyReport,
        elapsed_ms: u64,
        p: &IdeaPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let stat_row = |label: &'static str, value: String| {
            div()
                .py(px(5.0))
                .border_b_1()
                .border_color(p.divider)
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_size(px(12.0)).text_color(p.text_muted).child(label))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_bright)
                        .child(value),
                )
        };

        div()
            .w(px(400.0))
            .rounded(px(12.0))
            .bg(p.island_bg)
            .border_1()
            .border_color(p.control_border)
            .shadow_lg()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .p(px(18.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .size(px(46.0))
                            .rounded(px(12.0))
                            .bg(p.run_green_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon_svg(icons::SHIELD_CHECK, px(24.0), p.run_green)),
                    )
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_bright)
                            .child("CRC32 完整性校验通过"),
                    )
                    .child(
                        div()
                            .w_full()
                            .p(px(10.0))
                            .rounded(px(8.0))
                            .bg(p.surface)
                            .flex()
                            .flex_col()
                            .child(stat_row("校验照片总数", format!("{} 张", report.photo_count)))
                            .child(stat_row(
                                "已校验视频 / 差分块",
                                format!("{} / {}", report.verified_chunks, report.chunk_count),
                            ))
                            .child(stat_row(
                                "已校验 Alpha 通道块",
                                format!("{} 块", report.verified_alpha_chunks),
                            ))
                            .child(stat_row(
                                "EXIF / ICC 元数据块",
                                if report.verified_metadata_blob {
                                    "CRC32 校验通过".to_string()
                                } else {
                                    "无元数据块".to_string()
                                },
                            ))
                            .child(stat_row("校验耗时", format!("{elapsed_ms} ms"))),
                    ),
            )
            .child(
                div()
                    .px(px(16.0))
                    .py(px(10.0))
                    .border_t_1()
                    .border_color(p.divider)
                    .bg(p.tool_island_bg)
                    .flex()
                    .justify_end()
                    .child(
                        div()
                            .id("verify-ok-btn")
                            .h(px(30.0))
                            .px(px(18.0))
                            .rounded(px(6.0))
                            .bg(p.accent)
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(0xFFFFFF))
                            .hover(|s| s.bg(p.accent_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_modal = None;
                                cx.notify();
                            }))
                            .child("完成"),
                    ),
            )
    }
}
