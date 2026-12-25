//! Comment color helpers mirrored from `src/lib/canvas/comments.ts`.

use crate::canvas::CanvasComment;

pub const DEFAULT_COMMENT_STROKE: &str = "#ffe19a";
pub const DEFAULT_AREA_STROKE: &str = "#c99a2e";
pub const DEFAULT_AREA_BACKGROUND: &str = "#fff9db";
pub const STICKY_AREA_GROUP_ID: &str = "saber-area-sticky";

/// Stroke color presets mirrored from `COMMENT_STROKE_COLORS`.
pub const COMMENT_STROKE_COLORS: &[(&str, &str)] = &[
    ("Amber", "#e6b84a"),
    ("Yellow", "#ffe19a"),
    ("Blue", "#74c0fc"),
    ("Green", "#8ce99a"),
    ("Red", "#ff8787"),
    ("Purple", "#b197fc"),
    ("Gray", "#ced4da"),
];

/// Background color presets mirrored from `COMMENT_BACKGROUND_COLORS`.
pub const COMMENT_BACKGROUND_COLORS: &[(&str, &str)] = &[
    ("None", "transparent"),
    ("Yellow", "#fff9db"),
    ("Blue", "#d0ebff"),
    ("Green", "#d3f9d8"),
    ("Red", "#ffe3e3"),
    ("Purple", "#e5dbff"),
    ("Gray", "#e9ecef"),
];

pub fn comment_stroke_color(comment: &CanvasComment) -> String {
    if let Some(value) = comment
        .stroke_color
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return value.to_string();
    }
    if comment.kind == "area" {
        DEFAULT_AREA_STROKE.to_string()
    } else {
        DEFAULT_COMMENT_STROKE.to_string()
    }
}

pub fn comment_background_color(comment: &CanvasComment) -> String {
    if let Some(value) = comment
        .background_color
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return value.to_string();
    }
    if comment.kind == "area" {
        DEFAULT_AREA_BACKGROUND.to_string()
    } else {
        "transparent".to_string()
    }
}

pub fn comment_has_default_stroke(comment: &CanvasComment) -> bool {
    let value = comment_stroke_color(comment).to_ascii_lowercase();
    let fallback = if comment.kind == "area" {
        DEFAULT_AREA_STROKE
    } else {
        DEFAULT_COMMENT_STROKE
    };
    value == fallback
}

pub fn comment_has_default_background(comment: &CanvasComment) -> bool {
    let value = comment_background_color(comment).to_ascii_lowercase();
    let fallback = if comment.kind == "area" {
        DEFAULT_AREA_BACKGROUND
    } else {
        "transparent"
    };
    value == fallback
}
