#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod app;
mod assets;
mod model;
mod theme;
mod ui;

use app::{
    CloseModalAction, ImgZipApp, NewPackAction, OpenArchiveAction, SelectNextPhoto,
    SelectPrevPhoto, ToggleThemeAction, UnpackAllAction, VerifyArchiveAction,
};
use assets::ImgzipAssets;
use gpui_kit::component::TitleBar;
use gpui_kit::*;
use theme::{IslandsMode, apply_islands_theme};

fn main() {
    gpui_kit::application()
        .with_assets(ImgzipAssets)
        .run(|cx: &mut App| {
            gpui_kit::init(cx);
            apply_islands_theme(IslandsMode::Dark, cx);

            cx.bind_keys([
                KeyBinding::new("ctrl-o", OpenArchiveAction, Some("ImgZipApp")),
                KeyBinding::new("ctrl-n", NewPackAction, Some("ImgZipApp")),
                KeyBinding::new("ctrl-e", UnpackAllAction, Some("ImgZipApp")),
                KeyBinding::new("ctrl-shift-v", VerifyArchiveAction, Some("ImgZipApp")),
                KeyBinding::new("ctrl-shift-t", ToggleThemeAction, Some("ImgZipApp")),
                KeyBinding::new("escape", CloseModalAction, Some("ImgZipApp")),
                KeyBinding::new("up", SelectPrevPhoto, Some("ImgZipApp")),
                KeyBinding::new("down", SelectNextPhoto, Some("ImgZipApp")),
            ]);

            let bounds = Bounds::centered(None, size(px(1380.0), px(860.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(960.0), px(620.0))),
                ..TitleBar::window_options()
            };

            gpui_kit::open_window(options, cx, |window, cx| {
                window.set_window_title("imgzip Studio — 照片序列高压缩比归档管理器");
                cx.new(|cx| ImgZipApp::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}
