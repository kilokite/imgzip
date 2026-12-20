use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, Hsla, Pixels, px, rgb};

/// Visual mode modeled directly after JetBrains IntelliJ IDEA New UI ("Islands").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandsMode {
    Dark,
    Light,
}

impl IslandsMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Islands Dark",
            Self::Light => "Islands Light",
        }
    }
}

/// Authentic JetBrains IntelliJ IDEA New UI ("Islands") design tokens.
#[derive(Debug, Clone, Copy)]
pub struct IdeaPalette {
    /// Outer application frame & tool window stripe backdrop (`#191A1C` / `#EBECF0`).
    pub canvas: Hsla,
    /// Floating main editor island surface (`#1E1F22` / `#FFFFFF`).
    pub island_bg: Hsla,
    /// Floating secondary tool-window island surface (`#202226` / `#F7F8FA`).
    pub tool_island_bg: Hsla,
    /// Subtle structural border around each rounded island (`#2E3036` / `#D3D5DB`).
    pub island_border: Hsla,
    /// Elevated interactive controls: pills, inputs, Run Widget, modal cards (`#2B2D30` / `#F2F3F6`).
    pub surface: Hsla,
    /// Control hover surface (`#35373C` / `#E5E7EC`).
    pub surface_hover: Hsla,
    /// Control active / pressed surface (`#3E4148` / `#D8DCE4`).
    pub surface_active: Hsla,
    /// Hairline interior divider (`#2F3136` / `#E5E7EB`).
    pub divider: Hsla,
    /// Input / button border (`#43454A` / `#C9CCD6`).
    pub control_border: Hsla,

    /// JetBrains Signature Accent Blue (`#3574F0`).
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_muted: Hsla,
    /// Focused list/tree selection pill (`#2E436E` / `#D4E2FF`).
    pub selection_bg: Hsla,
    /// Unfocused / secondary row highlight.
    pub selection_soft: Hsla,

    /// JetBrains Run Widget Green (`#59A869` / `#369650`).
    pub run_green: Hsla,
    pub run_green_hover: Hsla,
    pub run_green_bg: Hsla,

    /// Semantic feedback & file-type colors.
    pub success: Hsla,
    pub warning: Hsla,
    pub warning_bg: Hsla,
    pub danger: Hsla,
    pub danger_bg: Hsla,
    pub info: Hsla,
    pub info_bg: Hsla,
    pub purple: Hsla,
    pub purple_bg: Hsla,
    pub orange: Hsla,
    pub orange_bg: Hsla,
    pub teal: Hsla,
    pub teal_bg: Hsla,

    /// Typography hierarchy.
    pub text_bright: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    pub text_subtle: Hsla,

    /// Modal backdrop scrim.
    pub scrim: Hsla,
}

impl IdeaPalette {
    pub fn for_mode(mode: IslandsMode) -> Self {
        match mode {
            IslandsMode::Dark => Self::islands_dark(),
            IslandsMode::Light => Self::islands_light(),
        }
    }

    pub fn islands_dark() -> Self {
        Self {
            canvas: rgb(0x141517).into(),
            island_bg: rgb(0x1E1F22).into(),
            tool_island_bg: rgb(0x1B1C20).into(),
            island_border: rgb(0x2F3238).into(),
            surface: rgb(0x27292E).into(),
            surface_hover: rgb(0x32353C).into(),
            surface_active: rgb(0x3D414A).into(),
            divider: rgb(0x2B2E34).into(),
            control_border: rgb(0x43464E).into(),

            accent: rgb(0x3574F0).into(),
            accent_hover: rgb(0x4682FA).into(),
            accent_muted: Hsla::from(rgb(0x3574F0)).opacity(0.18),
            selection_bg: rgb(0x2E436E).into(),
            selection_soft: rgb(0x293242).into(),

            run_green: rgb(0x59A869).into(),
            run_green_hover: rgb(0x65B876).into(),
            run_green_bg: rgb(0x25382A).into(),

            success: rgb(0x57965C).into(),
            warning: rgb(0xE0A84B).into(),
            warning_bg: rgb(0x39301F).into(),
            danger: rgb(0xE05555).into(),
            danger_bg: rgb(0x3D2325).into(),
            info: rgb(0x56A8F5).into(),
            info_bg: rgb(0x1E2F45).into(),
            purple: rgb(0xA571E6).into(),
            purple_bg: rgb(0x2F253E).into(),
            orange: rgb(0xE08855).into(),
            orange_bg: rgb(0x3A2A20).into(),
            teal: rgb(0x2AACB8).into(),
            teal_bg: rgb(0x1E3336).into(),

            text_bright: rgb(0xDFE1E5).into(),
            text: rgb(0xBCBEC4).into(),
            text_muted: rgb(0x868A91).into(),
            text_subtle: rgb(0x6F737A).into(),

            scrim: Hsla::from(rgb(0x0B0C0E)).opacity(0.62),
        }
    }

    pub fn islands_light() -> Self {
        Self {
            canvas: rgb(0xEBECF0).into(),
            island_bg: rgb(0xFFFFFF).into(),
            tool_island_bg: rgb(0xF7F8FA).into(),
            island_border: rgb(0xD3D5DB).into(),
            surface: rgb(0xF2F3F6).into(),
            surface_hover: rgb(0xE5E7EC).into(),
            surface_active: rgb(0xD8DCE4).into(),
            divider: rgb(0xE5E7EB).into(),
            control_border: rgb(0xC9CCD6).into(),

            accent: rgb(0x3574F0).into(),
            accent_hover: rgb(0x2B65DC).into(),
            accent_muted: Hsla::from(rgb(0x3574F0)).opacity(0.12),
            selection_bg: rgb(0xD4E2FF).into(),
            selection_soft: rgb(0xE8EFFD).into(),

            run_green: rgb(0x369650).into(),
            run_green_hover: rgb(0x2E8545).into(),
            run_green_bg: rgb(0xE5F4E9).into(),

            success: rgb(0x2E8545).into(),
            warning: rgb(0xC27D1A).into(),
            warning_bg: rgb(0xFDF3E2).into(),
            danger: rgb(0xD63E3E).into(),
            danger_bg: rgb(0xFCE8E8).into(),
            info: rgb(0x246FD8).into(),
            info_bg: rgb(0xE8F1FD).into(),
            purple: rgb(0x7D4BC4).into(),
            purple_bg: rgb(0xF2EBFC).into(),
            orange: rgb(0xC76428).into(),
            orange_bg: rgb(0xFDEEE4).into(),
            teal: rgb(0x168A96).into(),
            teal_bg: rgb(0xE4F5F7).into(),

            text_bright: rgb(0x080808).into(),
            text: rgb(0x27282E).into(),
            text_muted: rgb(0x5A5D6B).into(),
            text_subtle: rgb(0x818594).into(),

            scrim: Hsla::from(rgb(0x191A1C)).opacity(0.35),
        }
    }

    pub fn island_radius(&self) -> Pixels {
        px(10.0)
    }

    pub fn island_gap(&self, compact: bool) -> Pixels {
        if compact { px(4.0) } else { px(6.0) }
    }

    pub fn row_height(&self, compact: bool) -> Pixels {
        if compact { px(25.0) } else { px(31.0) }
    }
}

/// Synchronize `gpui-component`'s global `Theme` with our IntelliJ Islands palette so that
/// native components (`TitleBar`, `Input`, `Scrollbar`, `Switch`, `Progress`, `ResizeHandle`)
/// match the exact Islands Dark / Islands Light aesthetic.
pub fn apply_islands_theme(mode: IslandsMode, cx: &mut App) {
    let target_mode = match mode {
        IslandsMode::Dark => ThemeMode::Dark,
        IslandsMode::Light => ThemeMode::Light,
    };
    Theme::change(target_mode, None, cx);

    let p = IdeaPalette::for_mode(mode);
    Theme::update(cx, |theme| {
        theme.radius = px(6.0);
        theme.radius_lg = px(10.0);

        // Windows CJK + crisp UI font stack
        #[cfg(target_os = "windows")]
        {
            theme.font_family = "Microsoft YaHei UI".into();
            theme.mono_font_family = "Consolas".into();
        }

        let c = &mut theme.colors;
        c.background = p.canvas;
        c.foreground = p.text;
        c.border = p.island_border;
        c.input = p.control_border;
        c.ring = p.accent;
        c.caret = p.accent;
        c.selection = p.selection_bg;

        c.title_bar = p.canvas;
        c.title_bar_border = p.canvas;
        c.status_bar = p.canvas;
        c.status_bar_border = p.canvas;

        c.sidebar = p.tool_island_bg;
        c.sidebar_foreground = p.text;
        c.sidebar_border = p.island_border;
        c.sidebar_accent = p.surface_hover;
        c.sidebar_accent_foreground = p.text_bright;
        c.sidebar_primary = p.accent;
        c.sidebar_primary_foreground = rgb(0xFFFFFF).into();

        c.primary = p.accent;
        c.primary_hover = p.accent_hover;
        c.primary_active = p.accent;
        c.primary_foreground = rgb(0xFFFFFF).into();

        c.secondary = p.surface;
        c.secondary_hover = p.surface_hover;
        c.secondary_active = p.surface_active;
        c.secondary_foreground = p.text;

        c.muted = p.surface;
        c.muted_foreground = p.text_muted;
        c.accent = p.surface_hover;
        c.accent_foreground = p.text_bright;

        c.popover = p.surface;
        c.popover_foreground = p.text;
        c.progress_bar = p.accent;
        c.switch = p.control_border;
        c.switch_thumb = rgb(0xFFFFFF).into();
        c.slider_bar = p.accent;
        c.slider_thumb = rgb(0xFFFFFF).into();

        c.list = p.island_bg;
        c.list_even = p.island_bg;
        c.list_head = p.island_bg;
        c.list_hover = p.surface;
        c.list_active = p.selection_bg;
        c.list_active_border = p.accent;

        c.tab_bar = p.island_bg;
        c.tab = p.island_bg;
        c.tab_foreground = p.text_muted;
        c.tab_active = p.surface;
        c.tab_active_foreground = p.text_bright;

        c.scrollbar = p.island_bg.opacity(0.0);
        c.scrollbar_thumb = p.text_subtle.opacity(0.35);
        c.scrollbar_thumb_hover = p.text_subtle.opacity(0.65);

        c.success = p.success;
        c.warning = p.warning;
        c.danger = p.danger;
        c.info = p.info;
    });
}
