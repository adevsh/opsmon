use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::fs;
use tokio::process::Command;

use super::github::{
  close_pr, create_branch, fetch_pr_status, find_open_pr_by_branch_prefix, get_branch_head_sha,
  get_repo_file, get_yaml_tag, github_client, open_pr, put_file_on_branch, read_bootstrap_repo,
  read_github_pat, set_yaml_tag, CreatedPr, OpenPr, PrStatus,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterConfig {
  pub name: Option<String>,
  pub argocd_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvConfig {
  pub name: String,
  pub argocd_app: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourcesPath {
  pub path: String,
  pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizationConfig {
  pub observation_days: Option<u32>,
  pub cpu_request_percentile: Option<u32>,
  pub cpu_limit_percentile: Option<u32>,
  pub mem_request_percentile: Option<u32>,
  pub mem_limit_headroom_pct: Option<u32>,
  pub resources_path: Option<String>,
  pub resources_paths: Option<Vec<ResourcesPath>>,
  pub values_file: Option<String>,
  pub tier: String,
  pub note: Option<String>,
  pub namespace: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
  pub name: String,
  pub display: String,
  pub repo: String,
  pub values_file: Option<String>,
  pub image_tag_path: Option<String>,
  pub harbor_repository: Option<String>,
  pub environments: Option<Vec<EnvConfig>>,
  pub optimization: Option<OptimizationConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpsmonConfig {
  pub version: u32,
  pub cluster: ClusterConfig,
  pub apps: Vec<AppConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurrentTag {
  pub tag: String,
  pub file_sha: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageTag {
  pub tag: String,
  pub pushed_at: String,
}

#[tauri::command]
pub async fn validate_github_pat() -> Result<bool, String> {
  let pat = read_github_pat().await?;
  let response = github_client(&pat)?
    .get("https://api.github.com/user")
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if response.status() == reqwest::StatusCode::UNAUTHORIZED {
    return Ok(false);
  }
  Ok(response.status().is_success())
}

#[tauri::command]
pub async fn fetch_opsmon_config() -> Result<OpsmonConfig, String> {
  let repo = read_bootstrap_repo().await?;
  let pat = read_github_pat().await?;
  let client = github_client(&pat)?;
  let (content, _) = get_repo_file(&client, &repo, ".opsmon.yaml").await?;
  serde_yaml::from_str::<OpsmonConfig>(&content)
    .map_err(|e| format!("Failed to parse .opsmon.yaml: {e}"))
}

#[tauri::command]
pub async fn get_current_tag(
  repo: String,
  values_file: String,
  tag_path: String,
) -> Result<CurrentTag, String> {
  let pat = read_github_pat().await?;
  let client = github_client(&pat)?;
  let (content, sha) = get_repo_file(&client, &repo, &values_file).await?;
  let tag = get_yaml_tag(&content, &tag_path)?;
  Ok(CurrentTag { tag, file_sha: sha })
}

#[tauri::command]
pub async fn list_harbor_tags(repository: String) -> Result<Vec<ImageTag>, String> {
  let output_user = Command::new("security")
    .args(["find-generic-password", "-s", "opsmon", "-a", "opsmon.harbor_username", "-w"])
    .output()
    .await
    .map_err(|e| format!("Failed to access keychain: {e}"))?;
  if !output_user.status.success() {
    return Err("Failed to read Harbor username from keychain".to_string());
  }
  let output_pass = Command::new("security")
    .args(["find-generic-password", "-s", "opsmon", "-a", "opsmon.harbor_password", "-w"])
    .output()
    .await
    .map_err(|e| format!("Failed to access keychain: {e}"))?;
  if !output_pass.status.success() {
    return Err("Failed to read Harbor password from keychain".to_string());
  }
  let username = String::from_utf8(output_user.stdout).map_err(|e| e.to_string())?;
  let password = String::from_utf8(output_pass.stdout).map_err(|e| e.to_string())?;
  let home = std::env::var("HOME").map_err(|e| e.to_string())?;
  let cfg_raw = fs::read_to_string(format!("{home}/.config/opsmon/config.toml"))
    .await
    .map_err(|e| e.to_string())?;
  let cfg: toml::Value = toml::from_str(&cfg_raw).map_err(|e| e.to_string())?;
  let harbor_url = cfg
    .get("harbor_url")
    .and_then(|v| v.as_str())
    .ok_or_else(|| "Missing harbor_url in config.toml".to_string())?;
  let mut split = repository.splitn(2, '/');
  let project = split.next().unwrap_or("");
  let repo_leaf = split.next().unwrap_or(project);
  let url = format!(
    "{}/api/v2.0/projects/{}/repositories/{}/artifacts?with_tag=true&page_size=20",
    harbor_url.trim_end_matches('/'),
    project,
    repo_leaf
  );
  let response = reqwest::Client::new()
    .get(url)
    .basic_auth(username.trim(), Some(password.trim()))
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if !response.status().is_success() {
    return Err(format!(
      "Harbor tags request failed with status {}",
      response.status()
    ));
  }
  let payload: Value = response.json().await.map_err(|e| e.to_string())?;
  let mut out: Vec<ImageTag> = payload
    .as_array()
    .cloned()
    .unwrap_or_default()
    .into_iter()
    .flat_map(|artifact| {
      artifact
        .get("tags")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|tag| {
          Some(ImageTag {
            tag: tag.get("name")?.as_str()?.to_string(),
            pushed_at: tag
              .get("push_time")
              .and_then(|v| v.as_str())
              .unwrap_or("")
              .to_string(),
          })
        })
        .collect::<Vec<ImageTag>>()
    })
    .collect();
  out.sort_by(|a, b| b.pushed_at.cmp(&a.pushed_at));
  Ok(out)
}

#[tauri::command]
pub async fn get_open_deploy_pr(
  repo: String,
  app: String,
  env: String,
) -> Result<Option<OpenPr>, String> {
  let pat = read_github_pat().await?;
  let client = github_client(&pat)?;
  let prefix = format!("deploy/{app}-{env}");
  find_open_pr_by_branch_prefix(&client, &repo, &prefix).await
}

#[tauri::command]
pub async fn create_deploy_pr(
  repo: String,
  app: String,
  env: String,
  values_file: String,
  tag_path: String,
  new_tag: String,
  current_tag: String,
  file_sha: String,
) -> Result<CreatedPr, String> {
  let existing = get_open_deploy_pr(repo.clone(), app.clone(), env.clone()).await?;
  if existing.is_some() {
    return Err("Deploy pending review — open PR already exists".to_string());
  }
  let pat = read_github_pat().await?;
  let client = github_client(&pat)?;
  let (latest_content, latest_sha) = get_repo_file(&client, &repo, &values_file).await?;
  let latest_tag = get_yaml_tag(&latest_content, &tag_path)?;
  if latest_tag != current_tag || latest_sha != file_sha {
    return Err("Values file changed externally — preview refreshed".to_string());
  }
  let branch =
    format!("deploy/{app}-{env}-{}", new_tag.chars().take(7).collect::<String>());
  let title = format!(
    "chore(deploy): promote {} to {} [{}]",
    app,
    new_tag.chars().take(11).collect::<String>(),
    env
  );
  let main_sha = get_branch_head_sha(&client, &repo, "main").await?;
  create_branch(&client, &repo, &branch, &main_sha).await?;
  let updated_yaml = set_yaml_tag(&latest_content, &tag_path, &new_tag)?;
  put_file_on_branch(
    &client,
    &repo,
    &values_file,
    &branch,
    &updated_yaml,
    &format!("chore(deploy): {} {} -> {}", app, current_tag, new_tag),
    &latest_sha,
  )
  .await?;
  open_pr(
    &client,
    &repo,
    &branch,
    "main",
    &title,
    &format!("Promote {app} in {env}: {current_tag} -> {new_tag}"),
  )
  .await
}

#[tauri::command]
pub async fn get_pr_status(repo: String, pr_number: u64) -> Result<PrStatus, String> {
  let pat = read_github_pat().await?;
  let client = github_client(&pat)?;
  fetch_pr_status(&client, &repo, pr_number).await
}

#[tauri::command]
pub async fn cancel_deploy_pr(repo: String, pr_number: u64) -> Result<(), String> {
  let pat = read_github_pat().await?;
  let client = github_client(&pat)?;
  close_pr(&client, &repo, pr_number).await
}
