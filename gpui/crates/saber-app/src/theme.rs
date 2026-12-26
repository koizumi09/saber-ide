//! Theme palettes and color remapping for the GPUI port.
//!
//! Base colors mirror `src/themes.css`; all GPUI interface colors are routed
//! through `rgb`/`rgba` below so switching palette works without touching every
//! widget.

use gpui::{Rgba, rgb as raw_gpui_rgb};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

impl ThemeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Dark => "Dark",
            ThemeMode::Light => "Light",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ThemePreview {
    pub background: u32,
    pub surface: u32,
    pub accent: u32,
    pub text: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct ThemeOption {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub dark: ThemePreview,
    pub light: ThemePreview,
}

impl ThemeOption {
    pub fn preview(&self, mode: ThemeMode) -> ThemePreview {
        match mode {
            ThemeMode::Dark => self.dark,
            ThemeMode::Light => self.light,
        }
    }
}

pub const THEME_OPTIONS: &[ThemeOption] = &[
    ThemeOption {
        id: "saber",
        label: "Saber",
        description: "The original Saber Foundry look: cool graphite and sky blue.",
        dark: ThemePreview {
            background: 0x111315,
            surface: 0x1d2227,
            accent: 0x4dabf7,
            text: 0xe7ecef,
        },
        light: ThemePreview {
            background: 0xf4f6f9,
            surface: 0xffffff,
            accent: 0x1971c2,
            text: 0x1f2933,
        },
    },
    ThemeOption {
        id: "tokyo-night",
        label: "Tokyo Night",
        description: "Deep indigo nights with neon blue, cyan, and violet highlights.",
        dark: ThemePreview {
            background: 0x1a1b26,
            surface: 0x24283b,
            accent: 0x7aa2f7,
            text: 0xc0caf5,
        },
        light: ThemePreview {
            background: 0xe1e2e7,
            surface: 0xf6f7fb,
            accent: 0x34548a,
            text: 0x343b58,
        },
    },
    ThemeOption {
        id: "dracula",
        label: "Dracula",
        description: "Classic gothic purple with vivid pink, cyan, and green accents.",
        dark: ThemePreview {
            background: 0x282a36,
            surface: 0x343746,
            accent: 0xbd93f9,
            text: 0xf8f8f2,
        },
        light: ThemePreview {
            background: 0xf5f5f7,
            surface: 0xffffff,
            accent: 0x644ac9,
            text: 0x2b2b3b,
        },
    },
    ThemeOption {
        id: "nord",
        label: "Nord",
        description: "Arctic blues and muted frost tones, calm and low contrast.",
        dark: ThemePreview {
            background: 0x2e3440,
            surface: 0x3b4252,
            accent: 0x88c0d0,
            text: 0xeceff4,
        },
        light: ThemePreview {
            background: 0xeceff4,
            surface: 0xffffff,
            accent: 0x5e81ac,
            text: 0x2e3440,
        },
    },
    ThemeOption {
        id: "catppuccin",
        label: "Catppuccin",
        description: "Soft pastel Mocha for dark mode and Latte for light mode.",
        dark: ThemePreview {
            background: 0x1e1e2e,
            surface: 0x313244,
            accent: 0x89b4fa,
            text: 0xcdd6f4,
        },
        light: ThemePreview {
            background: 0xeff1f5,
            surface: 0xffffff,
            accent: 0x1e66f5,
            text: 0x4c4f69,
        },
    },
    ThemeOption {
        id: "gruvbox",
        label: "Gruvbox",
        description: "Warm retro earth tones with orange and yellow highlights.",
        dark: ThemePreview {
            background: 0x282828,
            surface: 0x3c3836,
            accent: 0x83a598,
            text: 0xebdbb2,
        },
        light: ThemePreview {
            background: 0xfbf1c7,
            surface: 0xfffdf3,
            accent: 0x076678,
            text: 0x3c3836,
        },
    },
    ThemeOption {
        id: "one-dark",
        label: "One Dark",
        description: "Atom's balanced slate palette with cool blue and violet accents.",
        dark: ThemePreview {
            background: 0x282c34,
            surface: 0x333842,
            accent: 0x61afef,
            text: 0xabb2bf,
        },
        light: ThemePreview {
            background: 0xfafafa,
            surface: 0xffffff,
            accent: 0x4078f2,
            text: 0x383a42,
        },
    },
    ThemeOption {
        id: "rose-pine",
        label: "Rosé Pine",
        description: "Muted rose, gold, and iris tones inspired by pine forests at dusk.",
        dark: ThemePreview {
            background: 0x191724,
            surface: 0x26233a,
            accent: 0xc4a7e7,
            text: 0xe0def4,
        },
        light: ThemePreview {
            background: 0xfaf4ed,
            surface: 0xfffaf3,
            accent: 0x907aa9,
            text: 0x575279,
        },
    },
    ThemeOption {
        id: "solarized",
        label: "Solarized",
        description: "Precision-tuned teal and ochre with balanced contrast.",
        dark: ThemePreview {
            background: 0x002b36,
            surface: 0x073642,
            accent: 0x268bd2,
            text: 0x93a1a1,
        },
        light: ThemePreview {
            background: 0xfdf6e3,
            surface: 0xfffbf0,
            accent: 0x268bd2,
            text: 0x586e75,
        },
    },
    ThemeOption {
        id: "github",
        label: "GitHub",
        description: "Familiar Primer palette from GitHub's dark and light interfaces.",
        dark: ThemePreview {
            background: 0x0d1117,
            surface: 0x21262d,
            accent: 0x58a6ff,
            text: 0xc9d1d9,
        },
        light: ThemePreview {
            background: 0xffffff,
            surface: 0xf6f8fa,
            accent: 0x0969da,
            text: 0x24292f,
        },
    },
];

pub fn normalize_theme_id(raw: &str) -> &'static str {
    let value = raw.trim().to_ascii_lowercase();
    THEME_OPTIONS
        .iter()
        .find(|option| option.id == value)
        .map(|option| option.id)
        .unwrap_or("saber")
}

pub fn normalize_theme_mode(raw: &str) -> ThemeMode {
    if raw.trim().eq_ignore_ascii_case("light") {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    }
}

fn theme_index(theme_id: &str) -> usize {
    let normalized = normalize_theme_id(theme_id);
    THEME_OPTIONS
        .iter()
        .position(|option| option.id == normalized)
        .unwrap_or(0)
}

#[derive(Clone, Copy)]
struct ThemeBase {
    light: bool,
    bg_app: u32,
    bg_canvas: u32,
    bg_surface: u32,
    bg_elevated: u32,
    bg_elevated_2: u32,
    bg_hover: u32,
    border: u32,
    border_strong: u32,
    text: u32,
    text_strong: u32,
    text_muted: u32,
    accent: u32,
    accent_text: u32,
    danger: u32,
    warning: u32,
    success: u32,
    pin_connected: u32,
    pin_disconnected: u32,
}

const PALETTES: [ThemeBase; 20] = [
    ThemeBase {
        light: false,
        bg_app: 0x111315,
        bg_canvas: 0x0f1215,
        bg_surface: 0x171b1f,
        bg_elevated: 0x1d2227,
        bg_elevated_2: 0x1b2026,
        bg_hover: 0x283039,
        border: 0x2b3036,
        border_strong: 0x3a434d,
        text: 0xe7ecef,
        text_strong: 0xffffff,
        text_muted: 0x9aa7b4,
        accent: 0x4dabf7,
        accent_text: 0x9ad7ff,
        danger: 0xff5c5c,
        warning: 0xffc95c,
        success: 0x8ee6a8,
        pin_connected: 0x63e6be,
        pin_disconnected: 0x6b7a90,
    },
    ThemeBase {
        light: true,
        bg_app: 0xf4f6f9,
        bg_canvas: 0xeaeef3,
        bg_surface: 0xffffff,
        bg_elevated: 0xffffff,
        bg_elevated_2: 0xf3f5f8,
        bg_hover: 0xe7ecf2,
        border: 0xd5dce4,
        border_strong: 0xb7c2ce,
        text: 0x1f2933,
        text_strong: 0x0b1117,
        text_muted: 0x5b6b7c,
        accent: 0x1971c2,
        accent_text: 0x1864ab,
        danger: 0xd63939,
        warning: 0xb7791f,
        success: 0x2b8a3e,
        pin_connected: 0x0ca678,
        pin_disconnected: 0x7c8a9e,
    },
    ThemeBase {
        light: false,
        bg_app: 0x1a1b26,
        bg_canvas: 0x16161e,
        bg_surface: 0x1f2335,
        bg_elevated: 0x292e42,
        bg_elevated_2: 0x24283b,
        bg_hover: 0x2e3550,
        border: 0x2f3549,
        border_strong: 0x414868,
        text: 0xc0caf5,
        text_strong: 0xffffff,
        text_muted: 0x9aa5ce,
        accent: 0x7aa2f7,
        accent_text: 0x7dcfff,
        danger: 0xf7768e,
        warning: 0xe0af68,
        success: 0x9ece6a,
        pin_connected: 0x73daca,
        pin_disconnected: 0x565f89,
    },
    ThemeBase {
        light: true,
        bg_app: 0xe1e2e7,
        bg_canvas: 0xd7d9e3,
        bg_surface: 0xf6f7fb,
        bg_elevated: 0xffffff,
        bg_elevated_2: 0xeef0f7,
        bg_hover: 0xd9ddeb,
        border: 0xc4c8da,
        border_strong: 0xa8aec9,
        text: 0x343b58,
        text_strong: 0x1a1b26,
        text_muted: 0x6172b0,
        accent: 0x34548a,
        accent_text: 0x166775,
        danger: 0x8c4351,
        warning: 0x8f5e15,
        success: 0x485e30,
        pin_connected: 0x0f8a7e,
        pin_disconnected: 0x8992b3,
    },
    ThemeBase {
        light: false,
        bg_app: 0x282a36,
        bg_canvas: 0x21222c,
        bg_surface: 0x343746,
        bg_elevated: 0x44475a,
        bg_elevated_2: 0x2f313e,
        bg_hover: 0x4a4d62,
        border: 0x44475a,
        border_strong: 0x6272a4,
        text: 0xf8f8f2,
        text_strong: 0xffffff,
        text_muted: 0xb8b9c8,
        accent: 0xbd93f9,
        accent_text: 0x8be9fd,
        danger: 0xff5555,
        warning: 0xf1fa8c,
        success: 0x50fa7b,
        pin_connected: 0x50fa7b,
        pin_disconnected: 0x6272a4,
    },
    ThemeBase {
        light: true,
        bg_app: 0xf5f5f7,
        bg_canvas: 0xececf1,
        bg_surface: 0xffffff,
        bg_elevated: 0xffffff,
        bg_elevated_2: 0xf0f0f5,
        bg_hover: 0xe7e7f0,
        border: 0xd0d0dc,
        border_strong: 0xb0b0c8,
        text: 0x2b2b3b,
        text_strong: 0x14141f,
        text_muted: 0x62627a,
        accent: 0x644ac9,
        accent_text: 0x036a96,
        danger: 0xcb3a56,
        warning: 0x9a6b14,
        success: 0x14710a,
        pin_connected: 0x1a8a5a,
        pin_disconnected: 0x9a97b8,
    },
    ThemeBase {
        light: false,
        bg_app: 0x2e3440,
        bg_canvas: 0x272b35,
        bg_surface: 0x343b49,
        bg_elevated: 0x3b4252,
        bg_elevated_2: 0x333a47,
        bg_hover: 0x434c5e,
        border: 0x3f4758,
        border_strong: 0x4c566a,
        text: 0xeceff4,
        text_strong: 0xffffff,
        text_muted: 0xaeb8c8,
        accent: 0x88c0d0,
        accent_text: 0x88c0d0,
        danger: 0xbf616a,
        warning: 0xebcb8b,
        success: 0xa3be8c,
        pin_connected: 0x8fbcbb,
        pin_disconnected: 0x5e6b80,
    },
    ThemeBase {
        light: true,
        bg_app: 0xeceff4,
        bg_canvas: 0xe5e9f0,
        bg_surface: 0xf8fafc,
        bg_elevated: 0xffffff,
        bg_elevated_2: 0xeef1f6,
        bg_hover: 0xdfe4ee,
        border: 0xd0d7e3,
        border_strong: 0xb2bdce,
        text: 0x2e3440,
        text_strong: 0x1b2029,
        text_muted: 0x5c6a80,
        accent: 0x5e81ac,
        accent_text: 0x3b6c8a,
        danger: 0xa64d57,
        warning: 0x8f7120,
        success: 0x5f7d4a,
        pin_connected: 0x2f7d6e,
        pin_disconnected: 0x7d8a9e,
    },
    ThemeBase {
        light: false,
        bg_app: 0x1e1e2e,
        bg_canvas: 0x181825,
        bg_surface: 0x24273a,
        bg_elevated: 0x313244,
        bg_elevated_2: 0x292c3c,
        bg_hover: 0x3a3d55,
        border: 0x313244,
        border_strong: 0x45475a,
        text: 0xcdd6f4,
        text_strong: 0xffffff,
        text_muted: 0xa6adc8,
        accent: 0x89b4fa,
        accent_text: 0x74c7ec,
        danger: 0xf38ba8,
        warning: 0xf9e2af,
        success: 0xa6e3a1,
        pin_connected: 0x94e2d5,
        pin_disconnected: 0x6c7086,
    },
    ThemeBase {
        light: true,
        bg_app: 0xeff1f5,
        bg_canvas: 0xe6e9ef,
        bg_surface: 0xf8f9fc,
        bg_elevated: 0xffffff,
        bg_elevated_2: 0xe9ecf3,
        bg_hover: 0xdce0ea,
        border: 0xccd0da,
        border_strong: 0xb0b6c4,
        text: 0x4c4f69,
        text_strong: 0x292c3c,
        text_muted: 0x6c6f85,
        accent: 0x1e66f5,
        accent_text: 0x179299,
        danger: 0xd20f39,
        warning: 0xb06a00,
        success: 0x40a02b,
        pin_connected: 0x179299,
        pin_disconnected: 0x8c8fa1,
    },
    ThemeBase {
        light: false,
        bg_app: 0x282828,
        bg_canvas: 0x1d2021,
        bg_surface: 0x32302f,
        bg_elevated: 0x3c3836,
        bg_elevated_2: 0x2f2e2c,
        bg_hover: 0x45403d,
        border: 0x3c3836,
        border_strong: 0x504945,
        text: 0xebdbb2,
        text_strong: 0xfbf1c7,
        text_muted: 0xbdae93,
        accent: 0x83a598,
        accent_text: 0x8ec07c,
        danger: 0xfb4934,
        warning: 0xfabd2f,
        success: 0xb8bb26,
        pin_connected: 0x8ec07c,
        pin_disconnected: 0x928374,
    },
    ThemeBase {
        light: true,
        bg_app: 0xfbf1c7,
        bg_canvas: 0xf2e5bc,
        bg_surface: 0xfef9e7,
        bg_elevated: 0xfffdf3,
        bg_elevated_2: 0xf4e8c4,
        bg_hover: 0xebe0b7,
        border: 0xd5c4a1,
        border_strong: 0xbdae93,
        text: 0x3c3836,
        text_strong: 0x282828,
        text_muted: 0x665c54,
        accent: 0x076678,
        accent_text: 0x076678,
        danger: 0xcc241d,
        warning: 0xa56b10,
        success: 0x79740e,
        pin_connected: 0x427b58,
        pin_disconnected: 0x928374,
    },
    ThemeBase {
        light: false,
        bg_app: 0x282c34,
        bg_canvas: 0x21252b,
        bg_surface: 0x2c313a,
        bg_elevated: 0x333842,
        bg_elevated_2: 0x2b3038,
        bg_hover: 0x3e4451,
        border: 0x3a3f4b,
        border_strong: 0x4b5263,
        text: 0xabb2bf,
        text_strong: 0xffffff,
        text_muted: 0x8f98a8,
        accent: 0x61afef,
        accent_text: 0x56b6c2,
        danger: 0xe06c75,
        warning: 0xe5c07b,
        success: 0x98c379,
        pin_connected: 0x56b6c2,
        pin_disconnected: 0x5c6370,
    },
    ThemeBase {
        light: true,
        bg_app: 0xfafafa,
        bg_canvas: 0xf0f0f1,
        bg_surface: 0xffffff,
        bg_elevated: 0xffffff,
        bg_elevated_2: 0xf3f3f4,
        bg_hover: 0xe8e8ea,
        border: 0xdcdce0,
        border_strong: 0xc0c0c8,
        text: 0x383a42,
        text_strong: 0x202227,
        text_muted: 0x696c77,
        accent: 0x4078f2,
        accent_text: 0x0184bc,
        danger: 0xca1243,
        warning: 0x8a5a00,
        success: 0x3f8f3e,
        pin_connected: 0x0184bc,
        pin_disconnected: 0x8a8f98,
    },
    ThemeBase {
        light: false,
        bg_app: 0x191724,
        bg_canvas: 0x14131f,
        bg_surface: 0x1f1d2e,
        bg_elevated: 0x26233a,
        bg_elevated_2: 0x211f30,
        bg_hover: 0x302d47,
        border: 0x2a273f,
        border_strong: 0x403d52,
        text: 0xe0def4,
        text_strong: 0xffffff,
        text_muted: 0x908caa,
        accent: 0xc4a7e7,
        accent_text: 0x9ccfd8,
        danger: 0xeb6f92,
        warning: 0xf6c177,
        success: 0xa9d4a0,
        pin_connected: 0x9ccfd8,
        pin_disconnected: 0x6e6a86,
    },
    ThemeBase {
        light: true,
        bg_app: 0xfaf4ed,
        bg_canvas: 0xf2e9e1,
        bg_surface: 0xfffaf3,
        bg_elevated: 0xffffff,
        bg_elevated_2: 0xf6ede4,
        bg_hover: 0xf0e4d8,
        border: 0xdfd3c8,
        border_strong: 0xc9b8a8,
        text: 0x575279,
        text_strong: 0x3a3555,
        text_muted: 0x797593,
        accent: 0x907aa9,
        accent_text: 0x286983,
        danger: 0xb4637a,
        warning: 0xb5761e,
        success: 0x4f8a6b,
        pin_connected: 0x286983,
        pin_disconnected: 0x9893a5,
    },
    ThemeBase {
        light: false,
        bg_app: 0x002b36,
        bg_canvas: 0x001f27,
        bg_surface: 0x073642,
        bg_elevated: 0x0b4250,
        bg_elevated_2: 0x06323d,
        bg_hover: 0x0e4d5c,
        border: 0x0d4855,
        border_strong: 0x586e75,
        text: 0x93a1a1,
        text_strong: 0xfdf6e3,
        text_muted: 0x7c8f91,
        accent: 0x268bd2,
        accent_text: 0x2aa198,
        danger: 0xdc322f,
        warning: 0xb58900,
        success: 0x859900,
        pin_connected: 0x2aa198,
        pin_disconnected: 0x586e75,
    },
    ThemeBase {
        light: true,
        bg_app: 0xfdf6e3,
        bg_canvas: 0xf5efdc,
        bg_surface: 0xfffbf0,
        bg_elevated: 0xffffff,
        bg_elevated_2: 0xf7f0dd,
        bg_hover: 0xeee7d3,
        border: 0xd8cfb8,
        border_strong: 0xb8ad93,
        text: 0x586e75,
        text_strong: 0x073642,
        text_muted: 0x657b83,
        accent: 0x268bd2,
        accent_text: 0x2aa198,
        danger: 0xdc322f,
        warning: 0x9c7600,
        success: 0x727a00,
        pin_connected: 0x2aa198,
        pin_disconnected: 0x839496,
    },
    ThemeBase {
        light: false,
        bg_app: 0x0d1117,
        bg_canvas: 0x010409,
        bg_surface: 0x161b22,
        bg_elevated: 0x21262d,
        bg_elevated_2: 0x1b212a,
        bg_hover: 0x30363d,
        border: 0x30363d,
        border_strong: 0x484f58,
        text: 0xc9d1d9,
        text_strong: 0xf0f6fc,
        text_muted: 0x8b949e,
        accent: 0x58a6ff,
        accent_text: 0x79c0ff,
        danger: 0xf85149,
        warning: 0xd29922,
        success: 0x3fb950,
        pin_connected: 0x39c5cf,
        pin_disconnected: 0x6e7681,
    },
    ThemeBase {
        light: true,
        bg_app: 0xffffff,
        bg_canvas: 0xf6f8fa,
        bg_surface: 0xffffff,
        bg_elevated: 0xf6f8fa,
        bg_elevated_2: 0xf6f8fa,
        bg_hover: 0xeaeef2,
        border: 0xd0d7de,
        border_strong: 0xafb8c1,
        text: 0x24292f,
        text_strong: 0x0d1117,
        text_muted: 0x57606a,
        accent: 0x0969da,
        accent_text: 0x0969da,
        danger: 0xcf222e,
        warning: 0x8a5d00,
        success: 0x1a7f37,
        pin_connected: 0x1b7c83,
        pin_disconnected: 0x8c959f,
    },
];

thread_local! {
    static ACTIVE_THEME: Cell<usize> = const { Cell::new(0) };
}

pub fn set_active(theme_id: &str, mode: ThemeMode) {
    let mode_index = match mode {
        ThemeMode::Dark => 0,
        ThemeMode::Light => 1,
    };
    ACTIVE_THEME.with(|cell| cell.set(theme_index(theme_id) * 2 + mode_index));
}

pub fn active_is_light() -> bool {
    ACTIVE_THEME.with(|cell| PALETTES[cell.get().min(PALETTES.len() - 1)].light)
}

fn active_base() -> ThemeBase {
    ACTIVE_THEME.with(|cell| PALETTES[cell.get().min(PALETTES.len() - 1)])
}

fn mix(a: u32, b: u32, amount: f32) -> u32 {
    let amount = amount.clamp(0.0, 1.0);
    let mix_channel = |shift: u32| -> u32 {
        let av = ((a >> shift) & 0xff) as f32;
        let bv = ((b >> shift) & 0xff) as f32;
        ((av + (bv - av) * amount).round().clamp(0.0, 255.0)) as u32
    };
    (mix_channel(16) << 16) | (mix_channel(8) << 8) | mix_channel(0)
}

fn mapped_rgb(rgb: u32, base: ThemeBase) -> u32 {
    match rgb {
        0x0f1115 => base.bg_app,
        0x0c0f15 => base.bg_canvas,
        0x151821 => mix(base.bg_app, base.bg_surface, 0.72),
        0x1a1f2b => base.bg_elevated_2,
        0x1d2331 => mix(base.bg_app, base.bg_hover, 0.55),
        0x263046 => base.bg_hover,
        0x263452 => mix(base.bg_app, base.accent, 0.24),
        0x2c3445 => mix(base.bg_hover, base.border_strong, 0.2),
        0x161c28 => mix(base.bg_app, base.border, 0.35),
        0x1a202c => mix(base.bg_surface, base.bg_elevated, 0.45),
        0x24304a => mix(base.bg_elevated_2, base.accent, 0.18),
        0x3a4d78 => mix(base.bg_elevated, base.accent, 0.35),
        0x262c3a => base.border,
        0x0f1219 => mix(base.bg_app, base.bg_canvas, 0.5),
        0x5c6678 => mix(base.bg_app, base.text_muted, 0.55),
        0x8892a6 => base.text_muted,
        0x9fb8ff => base.accent,
        0xaeb8cb => mix(base.text_muted, base.text, 0.35),
        0xb9c1d0 => mix(base.text_muted, base.text, 0.65),
        0xc4ccda => mix(base.text_muted, base.text, 0.55),
        0xc4d4ff => mix(base.accent, base.text_strong, 0.45),
        0xc9d2e3 => base.text,
        0xd8deea => base.text,
        0xe06c75 => base.danger,
        0xf2c14e => base.warning,
        0x7ec699 => base.success,
        0x7c9cff => base.accent,
        0x6ea8fe => base.accent_text,
        0x05070a => {
            if base.light {
                0x0f172a
            } else {
                0x05070a
            }
        }
        other => other,
    }
}

fn rgba_from_hex(rgb: u32, alpha: f32) -> Rgba {
    let [_, r, g, b] = rgb.to_be_bytes().map(|channel| channel as f32 / 255.0);
    Rgba { r, g, b, a: alpha }
}

/// Theme-aware RGB helper used throughout the GPUI interface.
pub fn rgb(hex: u32) -> Rgba {
    let rgb_part = if hex > 0x00ff_ffff { hex >> 8 } else { hex };
    rgba_from_hex(mapped_rgb(rgb_part, active_base()), 1.0)
}

/// Theme-aware RGBA helper. The input is packed `0xRRGGBBAA`.
pub fn rgba(hex: u32) -> Rgba {
    let rgb_part = hex >> 8;
    let mut alpha = (hex & 0xff) as f32 / 255.0;
    if rgb_part == 0x05070a && active_is_light() {
        alpha = 0.32;
    }
    rgba_from_hex(mapped_rgb(rgb_part, active_base()), alpha)
}

pub fn raw_rgb(hex: u32) -> Rgba {
    raw_gpui_rgb(hex)
}

/// Theme-aware color for connected pins.
pub fn pin_connected_color() -> Rgba {
    rgba_from_hex(active_base().pin_connected, 1.0)
}

/// Theme-aware color for disconnected pins.
pub fn pin_disconnected_color() -> Rgba {
    rgba_from_hex(active_base().pin_disconnected, 1.0)
}

pub fn syntax_keyword_color() -> Rgba {
    rgba_from_hex(active_base().accent_text, 1.0)
}

pub fn syntax_string_color() -> Rgba {
    rgba_from_hex(active_base().success, 1.0)
}

pub fn syntax_number_color() -> Rgba {
    rgba_from_hex(active_base().warning, 1.0)
}

pub fn syntax_comment_color() -> Rgba {
    rgba_from_hex(active_base().text_muted, 0.9)
}

pub fn syntax_type_color() -> Rgba {
    rgba_from_hex(active_base().pin_connected, 1.0)
}

pub fn syntax_property_color() -> Rgba {
    rgba_from_hex(active_base().accent, 1.0)
}

pub fn syntax_operator_color() -> Rgba {
    rgba_from_hex(active_base().text_muted, 0.9)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_state_colors_follow_active_theme() {
        set_active("saber", ThemeMode::Dark);
        let connected = pin_connected_color();
        let disconnected = pin_disconnected_color();
        assert_ne!(
            (connected.r, connected.g, connected.b),
            (disconnected.r, disconnected.g, disconnected.b)
        );
        set_active("dracula", ThemeMode::Dark);
        let dracula_connected = pin_connected_color();
        let dracula_disconnected = pin_disconnected_color();
        assert_ne!(
            (connected.r, connected.g, connected.b),
            (
                dracula_connected.r,
                dracula_connected.g,
                dracula_connected.b
            )
        );
        assert_ne!(
            (disconnected.r, disconnected.g, disconnected.b),
            (
                dracula_disconnected.r,
                dracula_disconnected.g,
                dracula_disconnected.b
            )
        );
    }

    #[test]
    fn syntax_colors_follow_active_theme() {
        set_active("saber", ThemeMode::Dark);
        let dark_keyword = syntax_keyword_color();
        let dark_string = syntax_string_color();
        assert_ne!(
            (dark_keyword.r, dark_keyword.g, dark_keyword.b),
            (dark_string.r, dark_string.g, dark_string.b)
        );
        set_active("solarized", ThemeMode::Light);
        let light_keyword = syntax_keyword_color();
        assert_ne!(
            (dark_keyword.r, dark_keyword.g, dark_keyword.b),
            (light_keyword.r, light_keyword.g, light_keyword.b)
        );
        set_active("saber", ThemeMode::Dark);
    }

    #[test]
    fn normalizes_theme_ids_and_modes() {
        assert_eq!(normalize_theme_id("Tokyo-Night"), "tokyo-night");
        assert_eq!(normalize_theme_id("dark"), "saber");
        assert_eq!(normalize_theme_mode("LIGHT"), ThemeMode::Light);
        assert_eq!(normalize_theme_mode("sepia"), ThemeMode::Dark);
        assert_eq!(THEME_OPTIONS.len(), 10);
    }

    #[test]
    fn recolors_palette_for_selected_theme() {
        set_active("saber", ThemeMode::Dark);
        assert_eq!(mapped_rgb(0x0f1115, active_base()), 0x111315);
        set_active("solarized", ThemeMode::Light);
        let app = rgb(0x0f1115);
        let raw = raw_rgb(0x0f1115);
        assert_ne!((app.r, app.g, app.b), (raw.r, raw.g, raw.b));
        assert!(active_is_light());
        set_active("saber", ThemeMode::Dark);
    }
}
