//! JSON config persistence for the GPUI desktop app.
//!
//! The Tauri app stored browser-local settings in `localStorage`; the GPUI port
//! stores equivalent app-level settings in a single JSON file inside the
//! platform config directory (`$XDG_CONFIG_HOME/saber-ide/config.json` on Linux).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_RECENT_PROJECTS: usize = 8;
pub const CONFIG_DIR_NAME: &str = "saber-ide";
pub const CONFIG_FILE_NAME: &str = "config.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default)]
    pub recent_projects: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_project: Option<String>,
    #[serde(default)]
    pub edge_style: EdgeStyle,
    #[serde(default)]
    pub theme: String,
    #[serde(default)]
    pub keybindings: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeStyle {
    #[default]
    Curved,
    Orthogonal,
}

impl AppConfig {
    pub fn normalize(&mut self) {
        self.recent_projects = normalize_recent_projects(&self.recent_projects);
        if self.theme.trim().is_empty() {
            self.theme = "dark".into();
        }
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
        config.keybindings.insert("newGraph".into(), "g".into());
        save_config_to(&path, &config).unwrap();

        let loaded = load_config_from(&path);
        assert_eq!(loaded.recent_projects, vec!["/tmp/demo"]);
        assert_eq!(loaded.last_project.as_deref(), Some("/tmp/demo"));
        assert_eq!(loaded.edge_style, EdgeStyle::Orthogonal);
        assert_eq!(loaded.theme, "dark");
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
        assert_eq!(json["edgeStyle"], "curved");
    }
}
