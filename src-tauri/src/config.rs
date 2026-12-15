use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::OnceLock,
    time::{SystemTime, UNIX_EPOCH},
};

static APP_CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn init_config_dir(dir: PathBuf) {
    let _ = APP_CONFIG_DIR.set(dir);
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WindowConfig {
    #[serde(default)]
    pub open_on_second_desktop: bool,
    #[serde(default)]
    pub compact_mode: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertsConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub sound: bool,
    #[serde(default = "default_cooldown")]
    pub cooldown_minutes: u64,
    #[serde(default)]
    pub discord_webhook_url: String,
    #[serde(default)]
    pub telegram_bot_token: String,
    #[serde(default)]
    pub telegram_chat_id: String,
}

impl Default for AlertsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            sound: true,
            cooldown_minutes: 5,
            discord_webhook_url: String::new(),
            telegram_bot_token: String::new(),
            telegram_chat_id: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabMonitorConfig {
    #[serde(default = "default_interval")]
    pub check_interval_ms: u64,
    #[serde(default = "default_freeze")]
    pub freeze_minutes: u64,
    #[serde(default)]
    pub numeric_selector: String,
    #[serde(default = "default_threshold")]
    pub numeric_threshold: i64,
    #[serde(default = "default_numeric_label")]
    pub numeric_label: String,
    #[serde(default)]
    pub alert_keywords: Vec<String>,
    #[serde(default = "default_disconnect_keywords")]
    pub disconnect_keywords: Vec<String>,
    #[serde(default)]
    pub auto_reload_on_disconnect: bool,
    #[serde(default)]
    pub auto_reload_on_freeze: bool,
    #[serde(default)]
    pub scheduled_reload_hours: u64,
}

impl Default for TabMonitorConfig {
    fn default() -> Self {
        Self {
            check_interval_ms: 5000,
            freeze_minutes: 10,
            numeric_selector: String::new(),
            numeric_threshold: 50,
            numeric_label: "Recurso acabando".to_string(),
            alert_keywords: Vec::new(),
            disconnect_keywords: default_disconnect_keywords(),
            auto_reload_on_disconnect: false,
            auto_reload_on_freeze: false,
            scheduled_reload_hours: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabPreset {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitialTabConfig {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub url: String,
    #[serde(default = "default_zoom")]
    pub zoom: f64,
    #[serde(default)]
    pub monitor: TabMonitorConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppConfig {
    #[serde(default)]
    pub window: WindowConfig,
    #[serde(default)]
    pub alerts: AlertsConfig,
    #[serde(default)]
    pub presets: Vec<TabPreset>,
    #[serde(default)]
    pub tabs: Vec<InitialTabConfig>,
}

fn default_true() -> bool {
    true
}
fn default_cooldown() -> u64 {
    5
}
fn default_interval() -> u64 {
    5000
}
fn default_freeze() -> u64 {
    10
}
fn default_threshold() -> i64 {
    50
}
fn default_zoom() -> f64 {
    1.0
}
fn default_numeric_label() -> String {
    "Recurso acabando".to_string()
}
fn default_disconnect_keywords() -> Vec<String> {
    vec![
        "Desconectado".to_string(),
        "Reconectar".to_string(),
        "Sessão expirada".to_string(),
        "Conexão perdida".to_string(),
        "Disconnected".to_string(),
    ]
}

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn resolve_config_path() -> PathBuf {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("config.json"));
        }
    }
    candidates.push(PathBuf::from("config.json"));
    candidates.push(PathBuf::from("../config.json"));

    for path in candidates {
        if path.exists() {
            return path;
        }
    }

    if PathBuf::from("../src-tauri").exists() {
        return PathBuf::from("../config.json");
    }

    if let Some(app_dir) = APP_CONFIG_DIR.get() {
        return app_dir.join("config.json");
    }

    PathBuf::from("config.json")
}

pub fn load_config() -> AppConfig {
    let path = resolve_config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(parsed) = serde_json::from_str::<AppConfig>(&raw) {
            return parsed;
        }
    }
    AppConfig::default()
}

pub fn save_config(config: &AppConfig) {
    let path = resolve_config_path();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    match serde_json::to_string_pretty(config) {
        Ok(pretty) => {
            if let Err(err) = fs::write(&path, pretty) {
                eprintln!("Erro ao salvar config em {:?}: {}", path, err);
            }
        }
        Err(err) => {
            eprintln!("Erro ao serializar config: {}", err);
        }
    }
}

pub fn resolve_dump_path() -> PathBuf {
    if PathBuf::from("../config.json").exists() || PathBuf::from("../src-tauri").exists() {
        return PathBuf::from("../leitura_tela.txt");
    }
    if PathBuf::from("config.json").exists() {
        return PathBuf::from("leitura_tela.txt");
    }
    if let Some(app_dir) = APP_CONFIG_DIR.get() {
        let _ = fs::create_dir_all(app_dir);
        return app_dir.join("leitura_tela.txt");
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join("leitura_tela.txt");
        }
    }
    PathBuf::from("leitura_tela.txt")
}

pub fn sanitize_id(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if clean.starts_with("tab-") {
        clean
    } else {
        format!("tab-{}", clean)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_id_normalizes_and_prefixes() {
        assert_eq!(sanitize_id("conta 1!"), "tab-conta-1-");
        assert_eq!(sanitize_id("tab-main_2"), "tab-main_2");
    }

    #[test]
    fn app_config_deserializes_with_defaults() {
        let json = r#"{ "tabs": [{ "name": "Jogo", "url": "https://example.com" }] }"#;
        let cfg: AppConfig = serde_json::from_str(json).expect("valid config json");
        assert_eq!(cfg.tabs.len(), 1);
        assert_eq!(cfg.tabs[0].zoom, 1.0);
        assert_eq!(cfg.tabs[0].monitor.check_interval_ms, 5000);
        assert_eq!(cfg.alerts.cooldown_minutes, 5);
        assert!(cfg.alerts.enabled);
        assert!(!cfg.window.compact_mode);
    }
}
