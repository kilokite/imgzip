use gpui_kit::{AssetSource, SharedString};
use std::borrow::Cow;

const LOGO_ICON_SVG: &[u8] = include_bytes!("../../../assets/logo-icon.svg");

// Handcrafted JetBrains New UI (ExpUI) style 16x16 monochrome stroke icons (stroke-width 1.45, round caps/joins).
const ICON_ARCHIVE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><rect x="2" y="2.5" width="12" height="11" rx="2" stroke="currentColor" stroke-width="1.4"/><path d="M2 6H14" stroke="currentColor" stroke-width="1.4"/><path d="M8 6V13.5" stroke="currentColor" stroke-width="1.3" stroke-dasharray="1.6 1.6"/><rect x="6.5" y="8.2" width="3" height="2.4" rx="0.7" fill="currentColor"/></svg>"#;
const ICON_FOLDER: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M2 4.2C2 3.54 2.54 3 3.2 3H6.1L7.5 4.5H12.8C13.46 4.5 14 5.04 14 5.7V11.8C14 12.46 13.46 13 12.8 13H3.2C2.54 13 2 12.46 2 11.8V4.2Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/></svg>"#;
const ICON_FOLDER_OPEN: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M2 4.2C2 3.54 2.54 3 3.2 3H6L7.4 4.5H12.4C13.06 4.5 13.6 5.04 13.6 5.7V6.8H3.8L2.2 12.2C2.07 12 2 11.75 2 11.5V4.2Z" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/><path d="M2.3 12.4L3.9 6.8H14.1L12.6 12.1C12.46 12.62 11.98 13 11.44 13H3.1C2.58 13 2.18 12.78 2.3 12.4Z" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/></svg>"#;
const ICON_IMAGE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><rect x="2" y="2.5" width="12" height="11" rx="2" stroke="currentColor" stroke-width="1.4"/><circle cx="5.8" cy="6" r="1.15" fill="currentColor"/><path d="M2.5 11.4L6 8.1L8.5 10.4L10.7 8.4L13.5 11.2" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const ICON_LAYERS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M8 2.2L13.8 5.2L8 8.2L2.2 5.2L8 2.2Z" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/><path d="M2.5 8.1L8 11L13.5 8.1" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/><path d="M2.5 10.9L8 13.8L13.5 10.9" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const ICON_PACKAGE_PLUS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M8 2L13.5 5V11L8 14L2.5 11V5L8 2Z" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/><path d="M8 5.6V10.4M5.6 8H10.4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>"#;
const ICON_EXTRACT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M8 2.2V10.2M8 2.2L5 5.2M8 2.2L11 5.2" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round"/><path d="M2.5 9.8V12C2.5 12.83 3.17 13.5 4 13.5H12C12.83 13.5 13.5 12.83 13.5 12V9.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>"#;
const ICON_SHIELD_CHECK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M8 1.9L13.2 4.1V7.9C13.2 11.1 10.9 13.2 8 14.2C5.1 13.2 2.8 11.1 2.8 7.9V4.1L8 1.9Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/><path d="M5.6 8.1L7.3 9.8L10.6 6.3" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const ICON_PLAY: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M4.2 2.9L12.8 8L4.2 13.1V2.9Z" fill="currentColor" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/></svg>"#;
const ICON_TERMINAL: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><rect x="2" y="2.8" width="12" height="10.4" rx="2" stroke="currentColor" stroke-width="1.4"/><path d="M4.8 6.4L7.1 8.2L4.8 10" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><path d="M8.4 10H11.4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>"#;
const ICON_EYE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M1.8 8C3.2 5.1 5.4 3.8 8 3.8C10.6 3.8 12.8 5.1 14.2 8C12.8 10.9 10.6 12.2 8 12.2C5.4 12.2 3.2 10.9 1.8 8Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/><circle cx="8" cy="8" r="2.1" stroke="currentColor" stroke-width="1.4"/></svg>"#;
const ICON_CHART: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><rect x="2.2" y="8.5" width="2.6" height="5" rx="0.8" stroke="currentColor" stroke-width="1.35"/><rect x="6.7" y="5.5" width="2.6" height="8" rx="0.8" stroke="currentColor" stroke-width="1.35"/><rect x="11.2" y="2.5" width="2.6" height="11" rx="0.8" stroke="currentColor" stroke-width="1.35"/></svg>"#;
const ICON_SEARCH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><circle cx="7.2" cy="7.2" r="4.5" stroke="currentColor" stroke-width="1.4"/><path d="M10.7 10.7L13.8 13.8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"#;
const ICON_SUN: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><circle cx="8" cy="8" r="3" stroke="currentColor" stroke-width="1.4"/><path d="M8 1.8V3.2M8 12.8V14.2M1.8 8H3.2M12.8 8H14.2M3.6 3.6L4.6 4.6M11.4 11.4L12.4 12.4M12.4 3.6L11.4 4.6M4.6 11.4L3.6 12.4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>"#;
const ICON_MOON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M12.8 10.2A5.2 5.2 0 0 1 5.8 3.2A5.6 5.6 0 1 0 12.8 10.2Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/></svg>"#;
const ICON_LIST: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M5.5 4H13.5M5.5 8H13.5M5.5 12H13.5" stroke="currentColor" stroke-width="1.45" stroke-linecap="round"/><circle cx="2.8" cy="4" r="0.9" fill="currentColor"/><circle cx="2.8" cy="8" r="0.9" fill="currentColor"/><circle cx="2.8" cy="12" r="0.9" fill="currentColor"/></svg>"#;
const ICON_GRID: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><rect x="2.2" y="2.2" width="4.8" height="4.8" rx="1.2" stroke="currentColor" stroke-width="1.4"/><rect x="9" y="2.2" width="4.8" height="4.8" rx="1.2" stroke="currentColor" stroke-width="1.4"/><rect x="2.2" y="9" width="4.8" height="4.8" rx="1.2" stroke="currentColor" stroke-width="1.4"/><rect x="9" y="9" width="4.8" height="4.8" rx="1.2" stroke="currentColor" stroke-width="1.4"/></svg>"#;
const ICON_CHEVRON_RIGHT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M6 3.5L10.5 8L6 12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const ICON_CHEVRON_DOWN: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M3.5 6L8 10.5L12.5 6" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const ICON_CHEVRON_LEFT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M10 3.5L5.5 8L10 12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const ICON_ARROW_UP: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M8 13V3.2M8 3.2L4.2 7M8 3.2L11.8 7" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const ICON_SPARKLES: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M8 1.8L9.5 6.5L14.2 8L9.5 9.5L8 14.2L6.5 9.5L1.8 8L6.5 6.5L8 1.8Z" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/></svg>"#;
const ICON_CHECK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M3 8.4L6.4 11.8L13.2 4.6" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const ICON_CLOSE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M4 4L12 12M12 4L4 12" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"#;
const ICON_TRASH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M2.8 4.4H13.2M6 4.4V3C6 2.5 6.4 2.2 6.9 2.2H9.1C9.6 2.2 10 2.5 10 3V4.4M4.3 4.4L4.9 12.6C4.95 13.1 5.38 13.5 5.9 13.5H10.1C10.62 13.5 11.05 13.1 11.1 12.6L11.7 4.4" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const ICON_SLIDERS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M2.5 4.2H13.5M2.5 8H13.5M2.5 11.8H13.5" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"/><circle cx="5.5" cy="4.2" r="1.5" fill="currentColor"/><circle cx="10.5" cy="8" r="1.5" fill="currentColor"/><circle cx="6.8" cy="11.8" r="1.5" fill="currentColor"/></svg>"#;
const ICON_COMPACT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M2.5 3.5H13.5M2.5 6.5H13.5M2.5 9.5H13.5M2.5 12.5H13.5" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"/></svg>"#;
const ICON_PLUS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M8 3V13M3 8H13" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"#;
const ICON_MINUS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M3.2 8H12.8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"#;
const ICON_ZOOM_IN: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><circle cx="7.2" cy="7.2" r="4.5" stroke="currentColor" stroke-width="1.4"/><path d="M7.2 5.2V9.2M5.2 7.2H9.2M10.7 10.7L13.8 13.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>"#;
const ICON_ZOOM_OUT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><circle cx="7.2" cy="7.2" r="4.5" stroke="currentColor" stroke-width="1.4"/><path d="M5.2 7.2H9.2M10.7 10.7L13.8 13.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>"#;
const ICON_INFO: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><circle cx="8" cy="8" r="5.6" stroke="currentColor" stroke-width="1.4"/><path d="M8 7.2V11" stroke="currentColor" stroke-width="1.45" stroke-linecap="round"/><circle cx="8" cy="5.1" r="0.85" fill="currentColor"/></svg>"#;
const ICON_ALERT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M8 2.4L13.9 12.8H2.1L8 2.4Z" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/><path d="M8 6.4V9.4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/><circle cx="8" cy="11.2" r="0.8" fill="currentColor"/></svg>"#;

/// Custom icon paths served by [`ImgzipAssets`].
pub mod icons {
    pub const LOGO: &str = "imgzip/logo-icon.svg";
    pub const ARCHIVE: &str = "imgzip/archive.svg";
    pub const FOLDER: &str = "imgzip/folder.svg";
    pub const FOLDER_OPEN: &str = "imgzip/folder-open.svg";
    pub const IMAGE: &str = "imgzip/image.svg";
    pub const LAYERS: &str = "imgzip/layers.svg";
    pub const PACKAGE_PLUS: &str = "imgzip/package-plus.svg";
    pub const EXTRACT: &str = "imgzip/extract.svg";
    pub const SHIELD_CHECK: &str = "imgzip/shield-check.svg";
    pub const PLAY: &str = "imgzip/play.svg";
    pub const TERMINAL: &str = "imgzip/terminal.svg";
    pub const EYE: &str = "imgzip/eye.svg";
    pub const CHART: &str = "imgzip/chart.svg";
    pub const SEARCH: &str = "imgzip/search.svg";
    pub const SUN: &str = "imgzip/sun.svg";
    pub const MOON: &str = "imgzip/moon.svg";
    pub const LIST: &str = "imgzip/list.svg";
    pub const GRID: &str = "imgzip/grid.svg";
    pub const CHEVRON_RIGHT: &str = "imgzip/chevron-right.svg";
    pub const CHEVRON_DOWN: &str = "imgzip/chevron-down.svg";
    pub const CHEVRON_LEFT: &str = "imgzip/chevron-left.svg";
    pub const ARROW_UP: &str = "imgzip/arrow-up.svg";
    pub const SPARKLES: &str = "imgzip/sparkles.svg";
    pub const CHECK: &str = "imgzip/check.svg";
    pub const CLOSE: &str = "imgzip/close.svg";
    pub const TRASH: &str = "imgzip/trash.svg";
    pub const SLIDERS: &str = "imgzip/sliders.svg";
    pub const COMPACT: &str = "imgzip/compact.svg";
    pub const PLUS: &str = "imgzip/plus.svg";
    pub const MINUS: &str = "imgzip/minus.svg";
    pub const ZOOM_IN: &str = "imgzip/zoom-in.svg";
    pub const ZOOM_OUT: &str = "imgzip/zoom-out.svg";
    pub const INFO: &str = "imgzip/info.svg";
    pub const ALERT: &str = "imgzip/alert.svg";
}

/// Combined asset source serving both custom JetBrains-style `imgzip/*` SVGs and
/// `gpui-kit`'s bundled component icons (for TitleBar, Input, Scrollbar, etc.).
pub struct ImgzipAssets;

impl AssetSource for ImgzipAssets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        let custom: Option<&'static [u8]> = match path {
            icons::LOGO => Some(LOGO_ICON_SVG),
            icons::ARCHIVE => Some(ICON_ARCHIVE),
            icons::FOLDER => Some(ICON_FOLDER),
            icons::FOLDER_OPEN => Some(ICON_FOLDER_OPEN),
            icons::IMAGE => Some(ICON_IMAGE),
            icons::LAYERS => Some(ICON_LAYERS),
            icons::PACKAGE_PLUS => Some(ICON_PACKAGE_PLUS),
            icons::EXTRACT => Some(ICON_EXTRACT),
            icons::SHIELD_CHECK => Some(ICON_SHIELD_CHECK),
            icons::PLAY => Some(ICON_PLAY),
            icons::TERMINAL => Some(ICON_TERMINAL),
            icons::EYE => Some(ICON_EYE),
            icons::CHART => Some(ICON_CHART),
            icons::SEARCH => Some(ICON_SEARCH),
            icons::SUN => Some(ICON_SUN),
            icons::MOON => Some(ICON_MOON),
            icons::LIST => Some(ICON_LIST),
            icons::GRID => Some(ICON_GRID),
            icons::CHEVRON_RIGHT => Some(ICON_CHEVRON_RIGHT),
            icons::CHEVRON_DOWN => Some(ICON_CHEVRON_DOWN),
            icons::CHEVRON_LEFT => Some(ICON_CHEVRON_LEFT),
            icons::ARROW_UP => Some(ICON_ARROW_UP),
            icons::SPARKLES => Some(ICON_SPARKLES),
            icons::CHECK => Some(ICON_CHECK),
            icons::CLOSE => Some(ICON_CLOSE),
            icons::TRASH => Some(ICON_TRASH),
            icons::SLIDERS => Some(ICON_SLIDERS),
            icons::COMPACT => Some(ICON_COMPACT),
            icons::PLUS => Some(ICON_PLUS),
            icons::MINUS => Some(ICON_MINUS),
            icons::ZOOM_IN => Some(ICON_ZOOM_IN),
            icons::ZOOM_OUT => Some(ICON_ZOOM_OUT),
            icons::INFO => Some(ICON_INFO),
            icons::ALERT => Some(ICON_ALERT),
            _ => None,
        };

        if let Some(bytes) = custom {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}
