//! JSON config persistence for the GPUI desktop app.
//!
//! The Tauri app stored browser-local settings in `localStorage`; the GPUI port
//! stores equivalent app-level settings in a single JSON file inside the
//! platform config directory (`$XDG_CONFIG_HOME/saber-ide/config.json` on Linux).

use crate::opencode::OpenCodeConnection;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_RECENT_PROJECTS: usize = 8;
pub const CONFIG_DIR_NAME: &str = "saber-ide";
pub const CONFIG_FILE_NAME: &str = "config.json";

fn default_snap_to_grid() -> bool {
    true
}

fn default_theme() -> String {
    "saber".into()
}

fn default_theme_mode() -> String {
    "dark".into()
}

pub const MIN_FONT_SCALE: f32 = 0.80;
pub const MAX_FONT_SCALE: f32 = 1.50;
pub const FONT_SCALE_STEP: f32 = 0.05;

fn default_font_scale() -> f32 {
    1.0
}

pub fn normalize_font_scale(raw: f32) -> f32 {
    if !raw.is_finite() {
        return default_font_scale();
    }
    let clamped = raw.clamp(MIN_FONT_SCALE, MAX_FONT_SCALE);
    let stepped = (clamped / FONT_SCALE_STEP).round() * FONT_SCALE_STEP;
    ((stepped * 100.0).round() / 100.0).clamp(MIN_FONT_SCALE, MAX_FONT_SCALE)
}

pub const SUPPORTED_THEMES: &[&str] = &[
    "saber",
    "tokyo-night",
    "dracula",
    "nord",
    "catppuccin",
    "gruvbox",
    "one-dark",
    "rose-pine",
    "solarized",
    "github",
];

pub fn normalize_theme_id(raw: &str) -> String {
    let value = raw.trim().to_ascii_lowercase();
    if SUPPORTED_THEMES.contains(&value.as_str()) {
        value
    } else {
        "saber".into()
    }
}

pub fn normalize_theme_mode(raw: &str) -> String {
    if raw.trim().eq_ignore_ascii_case("light") {
        "light".into()
    } else {
        "dark".into()
    }
}

/// Trim a configured font family name. Empty means "use the built-in
/// default" (system UI font for interface text, monospace for code).
pub fn normalize_font_family(raw: &str) -> String {
    raw.trim().to_string()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default)]
    pub recent_projects: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_project: Option<String>,
    #[serde(default)]
    pub edge_style: EdgeStyle,
    #[serde(default = "default_snap_to_grid")]
    pub snap_to_grid: bool,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    /// App-wide text size multiplier (1.0 = 100%), normalized to 5% steps in
    /// [MIN_FONT_SCALE, MAX_FONT_SCALE].
    #[serde(default = "default_font_scale")]
    pub font_scale: f32,
    /// Installed font family used for interface text; empty selects the
    /// platform system UI font.
    #[serde(default)]
    pub ui_font: String,
    /// Installed font family used for code/editor text; empty selects monospace.
    #[serde(default)]
    pub code_font: String,
    #[serde(default)]
    pub keybindings: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opencode: Option<OpenCodeConnection>,
    #[serde(default)]
    pub abstract_regenerate_dont_ask: bool,
    #[serde(default)]
    pub language_switch_dont_ask: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            recent_projects: Vec::new(),
            last_project: None,
            edge_style: EdgeStyle::default(),
            snap_to_grid: true,
            theme: default_theme(),
            theme_mode: default_theme_mode(),
            font_scale: default_font_scale(),
            ui_font: String::new(),
            code_font: String::new(),
            keybindings: BTreeMap::new(),
            opencode: None,
            abstract_regenerate_dont_ask: false,
            language_switch_dont_ask: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeStyle {
    #[default]
    Straight,
    Curved,
    Orthogonal,
}

impl EdgeStyle {
    pub fn label(self) -> &'static str {
        match self {
            EdgeStyle::Straight => "Straight",
            EdgeStyle::Curved => "Curved",
            EdgeStyle::Orthogonal => "Orthogonal",
        }
    }

    pub fn next(self) -> Self {
        match self {
            EdgeStyle::Straight => EdgeStyle::Curved,
            EdgeStyle::Curved => EdgeStyle::Orthogonal,
            EdgeStyle::Orthogonal => EdgeStyle::Straight,
        }
    }
}

impl AppConfig {
    pub fn normalize(&mut self) {
        self.recent_projects = normalize_recent_projects(&self.recent_projects);
        self.theme = normalize_theme_id(&self.theme);
        self.theme_mode = normalize_theme_mode(&self.theme_mode);
        self.font_scale = normalize_font_scale(self.font_scale);
        self.ui_font = normalize_font_family(&self.ui_font);
        self.code_font = normalize_font_family(&self.code_font);
        if let Some(connection) = self.opencode.as_mut() {
            normalize_opencode_connection(connection);
        }
    }

    /// Effective OpenCode connection settings, with the same defaults as the
    /// Tauri settings view: executable `opencode`, blank server URL/password.
    pub fn opencode_connection(&self) -> OpenCodeConnection {
        let mut connection = self.opencode.clone().unwrap_or_default();
        normalize_opencode_connection(&mut connection);
        connection
    }

    pub fn set_opencode_connection(&mut self, executable: &str, server_url: &str, password: &str) {
        let mut connection = OpenCodeConnection {
            executable: Some(executable.to_string()),
            server_url: Some(server_url.to_string()),
            password: Some(password.to_string()),
        };
        normalize_opencode_connection(&mut connection);
        self.opencode = Some(connection);
    }

    pub fn clear_opencode_connection(&mut self) {
        self.opencode = None;
    }

    pub fn add_recent_project(&mut self, root: &str) {
        let trimmed = root.trim();
        if trimmed.is_empty() {
            self.recent_projects = normalize_recent_projects(&self.recent_projects);
            return;
        }
        let mut next = vec![trimmed.to_string()];
        next.extend(self.recent_projects.iter().cloned());
        self.recent_projects = normalize_recent_projects(&next);
        self.last_project = Some(trimmed.to_string());
    }

    pub fn normalize_recent(&mut self) {
        self.recent_projects = normalize_recent_projects(&self.recent_projects);
    }

    pub fn clear_recent_projects(&mut self) {
        self.recent_projects.clear();
        self.last_project = None;
    }
}

pub fn normalize_opencode_connection(connection: &mut OpenCodeConnection) {
    let executable = connection
        .executable
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    connection.executable = Some(if executable.is_empty() {
        "opencode".into()
    } else {
        executable
    });
    let server_url = connection
        .server_url
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    connection.server_url = Some(server_url);
    let password = connection.password.as_deref().unwrap_or("").to_string();
    connection.password = Some(password);
}

pub fn normalize_recent_projects(input: &[String]) -> Vec<String> {
    let mut projects = Vec::new();
    for item in input {
        let root = item.trim();
        if root.is_empty() || projects.iter().any(|existing| existing == root) {
            continue;
        }
        projects.push(root.to_string());
        if projects.len() >= MAX_RECENT_PROJECTS {
            break;
        }
    }
    projects
}

/// Resolve the config file path. `SABER_IDE_CONFIG_DIR` overrides the platform
/// config directory, which keeps tests and portable runs isolated.
pub fn config_path() -> Result<PathBuf, String> {
    if let Ok(configured) = env::var("SABER_IDE_CONFIG_DIR") {
        let trimmed = configured.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed).join(CONFIG_FILE_NAME));
        }
    }
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
        let trimmed = xdg.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed)
                .join(CONFIG_DIR_NAME)
                .join(CONFIG_FILE_NAME));
        }
    }
    if let Ok(home) = env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed)
                .join(".config")
                .join(CONFIG_DIR_NAME)
                .join(CONFIG_FILE_NAME));
        }
    }
    Err("cannot resolve config directory (set XDG_CONFIG_HOME or HOME)".to_string())
}

/// Load config from the default location. Missing or malformed files fall back
/// to defaults so a corrupt config never blocks launching the app.
pub fn load_config() -> AppConfig {
    match config_path() {
        Ok(path) => load_config_from(&path),
        Err(_) => {
            let mut config = AppConfig::default();
            config.normalize();
            config
        }
    }
}

pub fn load_config_from(path: &Path) -> AppConfig {
    let mut config = fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<AppConfig>(&text).ok())
        .unwrap_or_default();
    config.normalize();
    config
}

pub fn save_config(config: &AppConfig) -> Result<(), String> {
    let path = config_path()?;
    save_config_to(&path, config)
}

pub fn save_config_to(path: &Path, config: &AppConfig) -> Result<(), String> {
    let mut normalized = config.clone();
    normalized.normalize();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "cannot create config directory {}: {error}",
                parent.display()
            )
        })?;
    }
    let text = serde_json::to_string_pretty(&normalized)
        .map_err(|error| format!("cannot serialize config: {error}"))?;
    fs::write(path, format!("{text}\n"))
        .map_err(|error| format!("cannot write config {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_projects_are_deduplicated_trimmed_and_capped() {
        let mut config = AppConfig::default();
        for index in 0..12 {
            config.add_recent_project(&format!("  /projects/p{index}  "));
        }
        config.add_recent_project("/projects/p11");
        assert_eq!(config.recent_projects.len(), MAX_RECENT_PROJECTS);
        assert_eq!(config.recent_projects[0], "/projects/p11");
        assert_eq!(config.last_project.as_deref(), Some("/projects/p11"));
        let unique: std::collections::HashSet<&String> = config.recent_projects.iter().collect();
        assert_eq!(unique.len(), config.recent_projects.len());
        assert!(
            config
                .recent_projects
                .iter()
                .all(|root| root.trim() == root)
        );
    }

    #[test]
    fn config_roundtrips_json_and_recovers_from_malformed_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("config.json");
        let mut config = AppConfig::default();
        config.add_recent_project("/tmp/demo");
        config.edge_style = EdgeStyle::Orthogonal;
        config.snap_to_grid = false;
        config.keybindings.insert("newGraph".into(), "g".into());
        save_config_to(&path, &config).unwrap();

        let loaded = load_config_from(&path);
        assert_eq!(loaded.recent_projects, vec!["/tmp/demo"]);
        assert_eq!(loaded.last_project.as_deref(), Some("/tmp/demo"));
        assert_eq!(loaded.edge_style, EdgeStyle::Orthogonal);
        assert!(!loaded.snap_to_grid);
        assert_eq!(loaded.theme, "saber");
        assert_eq!(loaded.theme_mode, "dark");
        assert_eq!(
            loaded.keybindings.get("newGraph").map(String::as_str),
            Some("g")
        );

        fs::write(&path, "{ not json").unwrap();
        let fallback = load_config_from(&path);
        assert_eq!(fallback, {
            let mut default = AppConfig::default();
            default.normalize();
            default
        });
        assert_eq!(load_config_from(&dir.path().join("missing.json")), fallback);
    }

    #[test]
    fn serialized_field_names_are_camel_case() {
        let mut config = AppConfig::default();
        config.add_recent_project("/tmp/demo");
        let json = serde_json::to_value(&config).unwrap();
        assert!(json.get("recentProjects").is_some());
        assert!(json.get("lastProject").is_some());
        assert_eq!(json["edgeStyle"], "straight");
        assert_eq!(json["snapToGrid"], true);
        assert_eq!(json["theme"], "saber");
        assert_eq!(json["themeMode"], "dark");
        assert_eq!(json["fontScale"], 1.0);
        assert_eq!(json["uiFont"], "");
        assert_eq!(json["codeFont"], "");
        assert_eq!(EdgeStyle::Straight.next(), EdgeStyle::Curved);
        assert_eq!(EdgeStyle::Curved.next(), EdgeStyle::Orthogonal);
        assert_eq!(EdgeStyle::Orthogonal.next(), EdgeStyle::Straight);
    }
    #[test]
    fn font_families_are_trimmed_and_roundtrip_as_camel_case() {
        let mut config = AppConfig {
            ui_font: "  Inter  ".into(),
            code_font: " JetBrains Mono ".into(),
            ..Default::default()
        };
        config.normalize();
        assert_eq!(config.ui_font, "Inter");
        assert_eq!(config.code_font, "JetBrains Mono");

        let json = serde_json::to_value(&config).unwrap();
        assert_eq!(json["uiFont"], "Inter");
        assert_eq!(json["codeFont"], "JetBrains Mono");

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        save_config_to(&path, &config).unwrap();
        let loaded = load_config_from(&path);
        assert_eq!(loaded.ui_font, "Inter");
        assert_eq!(loaded.code_font, "JetBrains Mono");
    }

    #[test]
    fn font_scale_normalizes_clamps_steps_and_roundtrips() {
        assert_eq!(normalize_font_scale(f32::NAN), 1.0);
        assert_eq!(normalize_font_scale(f32::INFINITY), 1.0);
        assert_eq!(normalize_font_scale(0.0), MIN_FONT_SCALE);
        assert_eq!(normalize_font_scale(9.0), MAX_FONT_SCALE);
        assert!((normalize_font_scale(1.23) - 1.25).abs() < 1e-6);
        assert!((normalize_font_scale(0.82) - 0.80).abs() < 1e-6);
        assert!((normalize_font_scale(1.28) - 1.30).abs() < 1e-6);

        let mut config = AppConfig {
            font_scale: 1.999,
            ..Default::default()
        };
        config.normalize();
        assert_eq!(config.font_scale, MAX_FONT_SCALE);

        let json = serde_json::to_value(&config).unwrap();
        assert_eq!(json["fontScale"], MAX_FONT_SCALE);
        let parsed: AppConfig = serde_json::from_value(json).unwrap();
        assert_eq!(parsed.font_scale, MAX_FONT_SCALE);
    }

    #[test]
    fn normalizes_legacy_theme_values_and_modes() {
        let mut config = AppConfig {
            theme: "dark".into(),
            theme_mode: "LIGHT".into(),
            ..Default::default()
        };
        config.normalize();
        assert_eq!(config.theme, "saber");
        assert_eq!(config.theme_mode, "light");
        config.theme = "tokyo-night".into();
        config.theme_mode = "sepia".into();
        config.normalize();
        assert_eq!(config.theme, "tokyo-night");
        assert_eq!(config.theme_mode, "dark");
    }

    #[test]
    fn opencode_connection_defaults_normalizes_and_roundtrips() {
        let mut config = AppConfig::default();
        config.normalize();
        let defaults = config.opencode_connection();
        assert_eq!(defaults.executable.as_deref(), Some("opencode"));
        assert_eq!(defaults.server_url.as_deref(), Some(""));
        assert_eq!(defaults.password.as_deref(), Some(""));

        config.set_opencode_connection(
            "  /usr/bin/opencode  ",
            " http://localhost:4096 ",
            " secret ",
        );
        let connection = config.opencode_connection();
        assert_eq!(connection.executable.as_deref(), Some("/usr/bin/opencode"));
        assert_eq!(
            connection.server_url.as_deref(),
            Some("http://localhost:4096")
        );
        assert_eq!(connection.password.as_deref(), Some(" secret "));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        save_config_to(&path, &config).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("\"opencode\""));
        assert!(raw.contains("\"serverUrl\""));
        let loaded = load_config_from(&path);
        assert_eq!(loaded.opencode_connection(), connection);

        let mut blank = AppConfig::default();
        blank.set_opencode_connection("   ", "", "");
        let normalized = blank.opencode_connection();
        assert_eq!(normalized.executable.as_deref(), Some("opencode"));
        assert_eq!(normalized.server_url.as_deref(), Some(""));
        assert_eq!(normalized.password.as_deref(), Some(""));

        blank.clear_opencode_connection();
        assert!(blank.opencode.is_none());
    }
}
