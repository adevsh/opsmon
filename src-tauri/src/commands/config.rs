use serde::{Deserialize, Serialize};
use tokio::fs;
use tokio::process::Command;

#[derive(Debug, Clone, Deserialize)]
struct ConfigToml {
  kubeconfig_path: Option<String>,
  argocd_url: Option<String>,
  woodpecker_url: Option<String>,
  harbor_url: Option<String>,
  traefik_api_url: Option<String>,
  prometheus_url: Option<String>,
  loki_url: Option<String>,
  preferences: Option<PreferencesToml>,
}

#[derive(Debug, Clone, Deserialize)]
struct PreferencesToml {
  refresh_interval_secs: Option<u32>,
  default_namespace: Option<String>,
  log_tail_lines: Option<u32>,
  optimization_tier_c_unlocked: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConnectionConfig {
  pub kubeconfig_path: String,
  pub argocd_url: String,
  pub woodpecker_url: String,
  pub harbor_url: String,
  pub traefik_api_url: String,
  pub prometheus_url: String,
  pub loki_url: String,
  pub preferences: Preferences,
}

#[derive(Debug, Clone, Serialize)]
pub struct Preferences {
  pub refresh_interval_secs: u32,
  pub default_namespace: String,
  pub log_tail_lines: u32,
  pub optimization_tier_c_unlocked: bool,
}

#[tauri::command]
pub async fn get_connection_config() -> Result<ConnectionConfig, String> {
  let home = std::env::var("HOME").map_err(|e| format!("Failed to resolve HOME: {e}"))?;
  let path = format!("{home}/.config/opsmon/config.toml");
  let raw = fs::read_to_string(&path)
    .await
    .map_err(|e| format!("Failed to read config.toml at {path}: {e}"))?;
  let parsed: ConfigToml =
    toml::from_str(&raw).map_err(|e| format!("Failed to parse config.toml: {e}"))?;
  let prefs = parsed.preferences.unwrap_or(PreferencesToml {
    refresh_interval_secs: Some(30),
    default_namespace: Some("all".to_string()),
    log_tail_lines: Some(200),
    optimization_tier_c_unlocked: Some(false),
  });
  Ok(ConnectionConfig {
    kubeconfig_path: parsed
      .kubeconfig_path
      .unwrap_or_else(|| "~/.kube/config".to_string()),
    argocd_url: parsed.argocd_url.unwrap_or_default(),
    woodpecker_url: parsed.woodpecker_url.unwrap_or_default(),
    harbor_url: parsed.harbor_url.unwrap_or_default(),
    traefik_api_url: parsed.traefik_api_url.unwrap_or_default(),
    prometheus_url: parsed.prometheus_url.unwrap_or_default(),
    loki_url: parsed.loki_url.unwrap_or_default(),
    preferences: Preferences {
      refresh_interval_secs: prefs.refresh_interval_secs.unwrap_or(30),
      default_namespace: prefs.default_namespace.unwrap_or_else(|| "all".to_string()),
      log_tail_lines: prefs.log_tail_lines.unwrap_or(200),
      optimization_tier_c_unlocked: prefs.optimization_tier_c_unlocked.unwrap_or(false),
    },
  })
}

#[tauri::command]
pub async fn update_github_pat(new_pat: String) -> Result<(), String> {
  let output = Command::new("security")
    .args([
      "add-generic-password",
      "-U",
      "-s", "opsmon",
      "-a", "opsmon.github_pat",
      "-w", new_pat.trim(),
    ])
    .output()
    .await
    .map_err(|e| format!("Failed to access keychain: {e}"))?;
  if !output.status.success() {
    return Err("Failed to update GitHub PAT in keychain".to_string());
  }
  Ok(())
}

#[tauri::command]
pub async fn update_preferences(
  refresh_interval_secs: u32,
  log_tail_lines: u32,
  optimization_tier_c_unlocked: bool,
) -> Result<(), String> {
  let home = std::env::var("HOME").map_err(|e| format!("Failed to resolve HOME: {e}"))?;
  let path = format!("{home}/.config/opsmon/config.toml");
  let raw = fs::read_to_string(&path)
    .await
    .map_err(|e| format!("Failed to read config.toml at {path}: {e}"))?;
  let mut doc: toml::Value =
    toml::from_str(&raw).map_err(|e| format!("Failed to parse config.toml: {e}"))?;
  if let Some(toml::Value::Table(table)) = doc.get_mut("preferences") {
    table.insert("refresh_interval_secs".to_string(), toml::Value::Integer(refresh_interval_secs as i64));
    table.insert("log_tail_lines".to_string(), toml::Value::Integer(log_tail_lines as i64));
    table.insert("optimization_tier_c_unlocked".to_string(), toml::Value::Boolean(optimization_tier_c_unlocked));
  }
  let serialized = toml::to_string_pretty(&doc)
    .map_err(|e| format!("Failed to serialize config.toml: {e}"))?;
  fs::write(&path, serialized)
    .await
    .map_err(|e| format!("Failed to write config.toml: {e}"))?;
  Ok(())
}
