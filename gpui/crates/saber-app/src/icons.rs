//! Material Symbols Rounded icon SVGs (Apache-2.0, see `assets/icons/LICENSE`).
//!
//! Icons are a small vendored subset of the `material-symbols` set used by the
//! Tauri app. They are embedded in the binary and rendered through GPUI's
//! `svg().data(...)` element, so no runtime asset source or font loading is
//! required. Add an icon by dropping its Material Symbols SVG into
//! `assets/icons/` and adding its name below.

use super::*;

pub(crate) fn material_icon(name: &str, size: f32, color: Rgba) -> AnyElement {
    let bytes =
        icon_svg(name).unwrap_or(include_bytes!("../assets/icons/description.svg").as_slice());
    gpui::svg()
        .data(bytes)
        .size(px(size))
        .flex_none()
        .text_color(color)
        .into_any_element()
}

pub(crate) fn icon_svg(name: &str) -> Option<&'static [u8]> {
    match name {
        "account_tree" => Some(include_bytes!("../assets/icons/account_tree.svg").as_slice()),
        "add" => Some(include_bytes!("../assets/icons/add.svg").as_slice()),
        "add_box" => Some(include_bytes!("../assets/icons/add_box.svg").as_slice()),
        "add_chart" => Some(include_bytes!("../assets/icons/add_chart.svg").as_slice()),
        "article" => Some(include_bytes!("../assets/icons/article.svg").as_slice()),
        "auto_awesome" => Some(include_bytes!("../assets/icons/auto_awesome.svg").as_slice()),
        "bug_report" => Some(include_bytes!("../assets/icons/bug_report.svg").as_slice()),
        "check_circle" => Some(include_bytes!("../assets/icons/check_circle.svg").as_slice()),
        "checklist" => Some(include_bytes!("../assets/icons/checklist.svg").as_slice()),
        "chevron_right" => Some(include_bytes!("../assets/icons/chevron_right.svg").as_slice()),
        "close" => Some(include_bytes!("../assets/icons/close.svg").as_slice()),
        "code" => Some(include_bytes!("../assets/icons/code.svg").as_slice()),
        "content_copy" => Some(include_bytes!("../assets/icons/content_copy.svg").as_slice()),
        "contrast" => Some(include_bytes!("../assets/icons/contrast.svg").as_slice()),
        "create_new_folder" => {
            Some(include_bytes!("../assets/icons/create_new_folder.svg").as_slice())
        }
        "crop_free" => Some(include_bytes!("../assets/icons/crop_free.svg").as_slice()),
        "dark_mode" => Some(include_bytes!("../assets/icons/dark_mode.svg").as_slice()),
        "dashboard_customize" => {
            Some(include_bytes!("../assets/icons/dashboard_customize.svg").as_slice())
        }
        "data_object" => Some(include_bytes!("../assets/icons/data_object.svg").as_slice()),
        "delete" => Some(include_bytes!("../assets/icons/delete.svg").as_slice()),
        "delete_sweep" => Some(include_bytes!("../assets/icons/delete_sweep.svg").as_slice()),
        "description" => Some(include_bytes!("../assets/icons/description.svg").as_slice()),
        "edit" => Some(include_bytes!("../assets/icons/edit.svg").as_slice()),
        "error" => Some(include_bytes!("../assets/icons/error.svg").as_slice()),
        "expand_more" => Some(include_bytes!("../assets/icons/expand_more.svg").as_slice()),
        "extension" => Some(include_bytes!("../assets/icons/extension.svg").as_slice()),
        "fact_check" => Some(include_bytes!("../assets/icons/fact_check.svg").as_slice()),
        "folder" => Some(include_bytes!("../assets/icons/folder.svg").as_slice()),
        "folder_open" => Some(include_bytes!("../assets/icons/folder_open.svg").as_slice()),
        "gesture" => Some(include_bytes!("../assets/icons/gesture.svg").as_slice()),
        "hub" => Some(include_bytes!("../assets/icons/hub.svg").as_slice()),
        "info" => Some(include_bytes!("../assets/icons/info.svg").as_slice()),
        "keyboard" => Some(include_bytes!("../assets/icons/keyboard.svg").as_slice()),
        "light_mode" => Some(include_bytes!("../assets/icons/light_mode.svg").as_slice()),
        "menu_book" => Some(include_bytes!("../assets/icons/menu_book.svg").as_slice()),
        "open_in_full" => Some(include_bytes!("../assets/icons/open_in_full.svg").as_slice()),
        "open_in_new" => Some(include_bytes!("../assets/icons/open_in_new.svg").as_slice()),
        "palette" => Some(include_bytes!("../assets/icons/palette.svg").as_slice()),
        "play_arrow" => Some(include_bytes!("../assets/icons/play_arrow.svg").as_slice()),
        "redo" => Some(include_bytes!("../assets/icons/redo.svg").as_slice()),
        "refresh" => Some(include_bytes!("../assets/icons/refresh.svg").as_slice()),
        "restart_alt" => Some(include_bytes!("../assets/icons/restart_alt.svg").as_slice()),
        "save" => Some(include_bytes!("../assets/icons/save.svg").as_slice()),
        "schema" => Some(include_bytes!("../assets/icons/schema.svg").as_slice()),
        "science" => Some(include_bytes!("../assets/icons/science.svg").as_slice()),
        "search" => Some(include_bytes!("../assets/icons/search.svg").as_slice()),
        "sensors" => Some(include_bytes!("../assets/icons/sensors.svg").as_slice()),
        "settings" => Some(include_bytes!("../assets/icons/settings.svg").as_slice()),
        "sticky_note_2" => Some(include_bytes!("../assets/icons/sticky_note_2.svg").as_slice()),
        "subdirectory_arrow_right" => {
            Some(include_bytes!("../assets/icons/subdirectory_arrow_right.svg").as_slice())
        }
        "terminal" => Some(include_bytes!("../assets/icons/terminal.svg").as_slice()),
        "tune" => Some(include_bytes!("../assets/icons/tune.svg").as_slice()),
        "turn_right" => Some(include_bytes!("../assets/icons/turn_right.svg").as_slice()),
        "undo" => Some(include_bytes!("../assets/icons/undo.svg").as_slice()),
        "visibility" => Some(include_bytes!("../assets/icons/visibility.svg").as_slice()),
        "visibility_off" => Some(include_bytes!("../assets/icons/visibility_off.svg").as_slice()),
        "warning" => Some(include_bytes!("../assets/icons/warning.svg").as_slice()),
        _ => None,
    }
}
