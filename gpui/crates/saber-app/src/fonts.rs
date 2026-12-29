//! Active UI/code font families and font-picker option filtering.
//!
//! The terminal keeps its dedicated fixed-width styling; these families drive
//! interface text and code/editor surfaces.

use gpui::{Pixels, SharedString, px};
use saber_host::config::{normalize_font_family, normalize_font_scale};
use std::cell::{Cell, RefCell};

pub const SYSTEM_UI_FONT: &str = ".SystemUIFont";
pub const DEFAULT_CODE_FONT: &str = "monospace";

thread_local! {
    static ACTIVE_UI_FONT: RefCell<SharedString> = RefCell::new(SharedString::from(SYSTEM_UI_FONT));
    static ACTIVE_CODE_FONT: RefCell<SharedString> = RefCell::new(SharedString::from(DEFAULT_CODE_FONT));
    static ACTIVE_FONT_SCALE: Cell<f32> = const { Cell::new(1.0) };
}

pub fn set_active_font_scale(scale: f32) {
    ACTIVE_FONT_SCALE.with(|active| active.set(normalize_font_scale(scale)));
}

pub fn font_scale() -> f32 {
    ACTIVE_FONT_SCALE.with(|active| active.get())
}

/// Scale a base text size in pixels by the active accessibility font scale.
pub fn font_px(base: f32) -> Pixels {
    px(base * font_scale())
}

/// Scale a base pixel metric (editor cell/line metrics, terminal cells) by
/// the active accessibility font scale.
pub fn font_metric(base: f32) -> f32 {
    base * font_scale()
}

pub fn set_active(ui_font: &str, code_font: &str) {
    let ui = normalize_font_family(ui_font);
    let code = normalize_font_family(code_font);
    let ui = if ui.is_empty() {
        SYSTEM_UI_FONT
    } else {
        ui.as_str()
    };
    let code = if code.is_empty() {
        DEFAULT_CODE_FONT
    } else {
        code.as_str()
    };
    ACTIVE_UI_FONT.with(|active| active.replace(SharedString::from(ui)));
    ACTIVE_CODE_FONT.with(|active| active.replace(SharedString::from(code)));
}

pub fn ui_font_family() -> SharedString {
    ACTIVE_UI_FONT.with(|active| active.borrow().clone())
}

pub fn code_font_family() -> SharedString {
    ACTIVE_CODE_FONT.with(|active| active.borrow().clone())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontTarget {
    Ui,
    Code,
}

impl FontTarget {
    pub fn id(self) -> &'static str {
        match self {
            FontTarget::Ui => "ui",
            FontTarget::Code => "code",
        }
    }

    pub fn default_label(self) -> &'static str {
        match self {
            FontTarget::Ui => "System default",
            FontTarget::Code => "Monospace",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontChoice {
    /// Empty value selects the built-in default for the target.
    pub value: String,
    pub label: String,
    pub installed: bool,
}

/// Build the combobox choices for a font target: the built-in default, every
/// installed family, and the current value if it is no longer installed.
pub fn font_choices(
    families: &[String],
    target: FontTarget,
    current: &str,
    query: &str,
) -> Vec<FontChoice> {
    let current = normalize_font_family(current);
    let mut choices = vec![FontChoice {
        value: String::new(),
        label: target.default_label().to_string(),
        installed: true,
    }];
    let mut seen: Vec<&str> = Vec::with_capacity(families.len());
    for family in families {
        let family = family.trim();
        if family.is_empty() || seen.contains(&family) {
            continue;
        }
        seen.push(family);
        choices.push(FontChoice {
            value: family.to_string(),
            label: family.to_string(),
            installed: true,
        });
    }
    if !current.is_empty() && !seen.contains(&current.as_str()) {
        choices.insert(
            1,
            FontChoice {
                value: current.clone(),
                label: format!("{current} (not installed)"),
                installed: false,
            },
        );
    }
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return choices;
    }
    choices
        .into_iter()
        .filter(|choice| {
            choice.label.to_lowercase().contains(&needle)
                || choice.value.to_lowercase().contains(&needle)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_fonts_default_and_normalize() {
        set_active("  ", "  ");
        assert_eq!(ui_font_family().as_ref(), SYSTEM_UI_FONT);
        assert_eq!(code_font_family().as_ref(), DEFAULT_CODE_FONT);

        set_active("  Inter  ", " JetBrains Mono ");
        assert_eq!(ui_font_family().as_ref(), "Inter");
        assert_eq!(code_font_family().as_ref(), "JetBrains Mono");

        set_active("", "");
        assert_eq!(ui_font_family().as_ref(), SYSTEM_UI_FONT);
        assert_eq!(code_font_family().as_ref(), DEFAULT_CODE_FONT);
    }

    #[test]
    fn active_font_scale_clamps_steps_and_scales_pixels_and_metrics() {
        set_active_font_scale(1.0);
        assert!((font_scale() - 1.0).abs() < 1e-6);
        assert_eq!(font_px(10.0), px(10.0));
        assert!((font_metric(20.0) - 20.0).abs() < 1e-6);

        set_active_font_scale(1.5);
        assert!((font_scale() - 1.5).abs() < 1e-6);
        assert_eq!(font_px(10.0), px(15.0));
        assert!((font_metric(20.0) - 30.0).abs() < 1e-6);

        set_active_font_scale(0.0);
        assert_eq!(font_scale(), 0.8);
        set_active_font_scale(9.0);
        assert_eq!(font_scale(), 1.5);
        set_active_font_scale(1.28);
        assert_eq!(font_scale(), 1.3);
        set_active_font_scale(1.0);
    }

    #[test]
    fn font_choices_include_default_families_missing_current_and_filters() {
        let families = vec![
            "DejaVu Sans".to_string(),
            "Inter".to_string(),
            "JetBrains Mono".to_string(),
            "JetBrains Mono".to_string(),
        ];
        let all = font_choices(&families, FontTarget::Code, "", "");
        assert_eq!(all.len(), 4);
        assert_eq!(all[0].label, "Monospace");
        assert_eq!(all[1].label, "DejaVu Sans");
        assert_eq!(all[3].label, "JetBrains Mono");

        let missing = font_choices(&families, FontTarget::Ui, "Custom Sans", "");
        assert_eq!(missing[0].label, "System default");
        assert_eq!(missing[1].label, "Custom Sans (not installed)");
        assert!(!missing[1].installed);

        let filtered = font_choices(&families, FontTarget::Ui, "Custom Sans", "jet");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].value, "JetBrains Mono");

        let defaults = font_choices(&families, FontTarget::Code, "", "mono");
        assert_eq!(defaults[0].label, "Monospace");
    }
}
