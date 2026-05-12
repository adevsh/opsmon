use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArgoCDApp {
  pub name: String,
  pub repo: String,
  pub sync_status: String,
  pub health_status: String,
  pub environment: String,
  pub last_sync_ago_secs: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffLine {
  pub field: String,
  pub old_value: String,
  pub new_value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArgoCDDiff {
  pub app_name: String,
  pub diffs: Vec<DiffLine>,
}

async fn read_argocd_token() -> Result<String, String> {
  let output = Command::new("security")
    .args(["find-generic-password", "-s", "opsmon", "-a", "opsmon.argocd_token", "-w"])
    .output()
    .await
    .map_err(|e| format!("Failed to access keychain: {e}"))?;
  if !output.status.success() {
    return Err("Failed to read ArgoCD token from keychain".to_string());
  }
  let token = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
  Ok(token.trim().to_string())
}

#[tauri::command]
pub async fn list_apps(base_url: String) -> Result<Vec<ArgoCDApp>, String> {
  let token = read_argocd_token().await?;
  let url = format!("{}/api/v1/applications", base_url.trim_end_matches('/'));
  let client = reqwest::Client::new();
  let response = client
    .get(url)
    .bearer_auth(token)
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if response.status() == StatusCode::UNAUTHORIZED {
    return Err("Authentication failed — check API token in keychain".to_string());
  }
  if !response.status().is_success() {
    return Err(format!("ArgoCD request failed with status {}", response.status()));
  }
  let payload: Value = response.json().await.map_err(|e| e.to_string())?;
  let mut apps = Vec::new();
  for item in payload
    .get("items")
    .and_then(|v| v.as_array())
    .cloned()
    .unwrap_or_default()
  {
    let name = item
      .get("metadata")
      .and_then(|m| m.get("name"))
      .and_then(|v| v.as_str())
      .unwrap_or("unknown")
      .to_string();
    let repo = item
      .get("spec")
      .and_then(|s| s.get("source"))
      .and_then(|s| s.get("repoURL"))
      .and_then(|v| v.as_str())
      .unwrap_or("-")
      .to_string();
    let sync_status = item
      .get("status")
      .and_then(|s| s.get("sync"))
      .and_then(|s| s.get("status"))
      .and_then(|v| v.as_str())
      .unwrap_or("Unknown")
      .to_string();
    let health_status = item
      .get("status")
      .and_then(|s| s.get("health"))
      .and_then(|s| s.get("status"))
      .and_then(|v| v.as_str())
      .unwrap_or("Unknown")
      .to_string();
    apps.push(ArgoCDApp {
      name,
      repo,
      sync_status,
      health_status,
      environment: "default".to_string(),
      last_sync_ago_secs: 0,
    });
  }
  Ok(apps)
}

#[tauri::command]
pub async fn get_app_diff(
  base_url: String,
  app_name: String,
) -> Result<ArgoCDDiff, String> {
  let token = read_argocd_token().await?;
  let url = format!(
    "{}/api/v1/applications/{}/manifests",
    base_url.trim_end_matches('/'),
    app_name
  );
  let client = reqwest::Client::new();
  let response = client
    .get(url)
    .bearer_auth(token)
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if response.status() == StatusCode::UNAUTHORIZED {
    return Err("Authentication failed — check API token in keychain".to_string());
  }
  if !response.status().is_success() {
    return Err(format!("ArgoCD request failed with status {}", response.status()));
  }
  let payload: Value = response.json().await.map_err(|e| e.to_string())?;
  let manifests_len = payload
    .get("manifests")
    .and_then(|v| v.as_array())
    .map(|arr| arr.len())
    .unwrap_or(0);
  Ok(ArgoCDDiff {
    app_name,
    diffs: vec![DiffLine {
      field: "manifests".to_string(),
      old_value: "-".to_string(),
      new_value: format!("{manifests_len} entries"),
    }],
  })
}

#[tauri::command]
pub async fn sync_app(base_url: String, app_name: String) -> Result<(), String> {
  let token = read_argocd_token().await?;
  let url = format!(
    "{}/api/v1/applications/{}/sync",
    base_url.trim_end_matches('/'),
    app_name
  );
  let client = reqwest::Client::new();
  let response = client
    .post(url)
    .bearer_auth(token)
    .json(&serde_json::json!({}))
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if response.status() == StatusCode::UNAUTHORIZED {
    return Err("Authentication failed — check API token in keychain".to_string());
  }
  if !response.status().is_success() {
    return Err(format!("ArgoCD sync failed with status {}", response.status()));
  }
  Ok(())
}
