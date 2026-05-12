use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::fs;
use tokio::process::Command;

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct BootstrapConfig {
  pub(crate) github_repo: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenPr {
  pub number: u64,
  pub title: String,
  pub html_url: String,
  pub head_ref: String,
  pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreatedPr {
  pub number: u64,
  pub title: String,
  pub html_url: String,
  pub created_at: String,
  pub branch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrStatus {
  pub state: String,
  pub merged: bool,
  pub mergeable_state: String,
  pub merged_at: Option<String>,
}

pub(crate) fn parse_repo(repo: &str) -> Result<(String, String), String> {
  let parts: Vec<&str> = repo.split('/').collect();
  if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() {
    return Err(format!("Invalid repo format: {repo}. Expected owner/repo"));
  }
  Ok((parts[0].to_string(), parts[1].to_string()))
}

pub(crate) async fn read_bootstrap_repo() -> Result<String, String> {
  let home = std::env::var("HOME").map_err(|e| format!("Failed to resolve HOME: {e}"))?;
  let path = format!("{home}/.config/opsmon/bootstrap.toml");
  let raw = fs::read_to_string(&path)
    .await
    .map_err(|e| format!("Failed to read bootstrap.toml at {path}: {e}"))?;
  let parsed: BootstrapConfig =
    toml::from_str(&raw).map_err(|e| format!("Failed to parse bootstrap.toml: {e}"))?;
  Ok(parsed.github_repo)
}

pub(crate) async fn read_github_pat() -> Result<String, String> {
  let output = Command::new("security")
    .args(["find-generic-password", "-s", "opsmon", "-a", "opsmon.github_pat", "-w"])
    .output()
    .await
    .map_err(|e| format!("Failed to access keychain: {e}"))?;
  if !output.status.success() {
    return Err("Failed to read GitHub PAT from keychain".to_string());
  }
  let pat = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
  Ok(pat.trim().to_string())
}

pub(crate) fn github_client(pat: &str) -> Result<reqwest::Client, String> {
  reqwest::Client::builder()
    .user_agent("opsmon/0.1")
    .default_headers({
      let mut headers = reqwest::header::HeaderMap::new();
      headers.insert(
        reqwest::header::ACCEPT,
        reqwest::header::HeaderValue::from_static("application/vnd.github+json"),
      );
      headers.insert(
        reqwest::header::AUTHORIZATION,
        reqwest::header::HeaderValue::from_str(&format!("Bearer {pat}"))
          .map_err(|e| e.to_string())?,
      );
      headers
    })
    .build()
    .map_err(|e| e.to_string())
}

pub(crate) async fn get_repo_file(
  client: &reqwest::Client,
  repo: &str,
  path: &str,
) -> Result<(String, String), String> {
  let (owner, name) = parse_repo(repo)?;
  let url = format!("https://api.github.com/repos/{owner}/{name}/contents/{path}");
  let response = client.get(url).send().await.map_err(|e| e.to_string())?;
  if response.status() == reqwest::StatusCode::UNAUTHORIZED {
    return Err("Authentication failed — check API token in keychain".to_string());
  }
  if !response.status().is_success() {
    return Err(format!(
      "GitHub contents request failed for {path} with status {}",
      response.status()
    ));
  }
  let payload: Value = response.json().await.map_err(|e| e.to_string())?;
  let content_b64 = payload
    .get("content")
    .and_then(|v| v.as_str())
    .ok_or_else(|| "Missing GitHub file content".to_string())?
    .replace('\n', "");
  let sha = payload
    .get("sha")
    .and_then(|v| v.as_str())
    .ok_or_else(|| "Missing GitHub file sha".to_string())?
    .to_string();
  let decoded = base64::engine::general_purpose::STANDARD
    .decode(content_b64)
    .map_err(|e| format!("Failed to decode base64 content: {e}"))?;
  let content = String::from_utf8(decoded).map_err(|e| e.to_string())?;
  Ok((content, sha))
}

pub(crate) fn get_yaml_tag(content: &str, path: &str) -> Result<String, String> {
  let value: serde_yaml::Value =
    serde_yaml::from_str(content).map_err(|e| format!("Failed to parse values yaml: {e}"))?;
  let mut current = &value;
  for part in path.split('.') {
    current = current
      .get(part)
      .ok_or_else(|| format!("Path not found in values yaml: {path}"))?;
  }
  current
    .as_str()
    .map(|v| v.to_string())
    .ok_or_else(|| format!("Tag path is not a string: {path}"))
}

pub(crate) fn set_yaml_tag(content: &str, path: &str, new_tag: &str) -> Result<String, String> {
  let mut value: serde_yaml::Value =
    serde_yaml::from_str(content).map_err(|e| format!("Failed to parse values yaml: {e}"))?;
  let parts: Vec<&str> = path.split('.').collect();
  let mut current = &mut value;
  for part in parts.iter().take(parts.len().saturating_sub(1)) {
    current = current
      .get_mut(*part)
      .ok_or_else(|| format!("Path not found in values yaml: {path}"))?;
  }
  let last = parts.last().ok_or_else(|| "Empty tag path".to_string())?;
  let leaf = current
    .get_mut(*last)
    .ok_or_else(|| format!("Path not found in values yaml: {path}"))?;
  *leaf = serde_yaml::Value::String(new_tag.to_string());
  serde_yaml::to_string(&value).map_err(|e| e.to_string())
}

pub(crate) fn get_yaml_value(content: &str, path: &str) -> Result<serde_yaml::Value, String> {
  let value: serde_yaml::Value =
    serde_yaml::from_str(content).map_err(|e| format!("Failed to parse values yaml: {e}"))?;
  let mut current = &value;
  for part in path.split('.') {
    current = current
      .get(part)
      .ok_or_else(|| format!("Path '{path}' not found in values yaml"))?;
  }
  Ok(current.clone())
}

pub(crate) fn set_yaml_value(
  content: &str,
  path: &str,
  new_value: serde_yaml::Value,
) -> Result<String, String> {
  let mut doc: serde_yaml::Value =
    serde_yaml::from_str(content).map_err(|e| format!("Failed to parse values yaml: {e}"))?;
  let parts: Vec<&str> = path.split('.').collect();
  let mut current = &mut doc;
  for part in parts.iter().take(parts.len().saturating_sub(1)) {
    current = current
      .get_mut(*part)
      .ok_or_else(|| format!("Path '{path}' not found in values yaml"))?;
  }
  let last = parts.last().ok_or_else(|| "Empty path".to_string())?;
  if current.get(*last).is_none() {
    return Err(format!(
      "Path '{path}' not found in values yaml — never inserts new keys"
    ));
  }
  if let Some(leaf) = current.get_mut(*last) {
    *leaf = new_value;
  }
  serde_yaml::to_string(&doc).map_err(|e| e.to_string())
}

pub(crate) async fn get_branch_head_sha(
  client: &reqwest::Client,
  repo: &str,
  branch: &str,
) -> Result<String, String> {
  let (owner, name) = parse_repo(repo)?;
  let url = format!("https://api.github.com/repos/{owner}/{name}/git/refs/heads/{branch}");
  let response = client.get(url).send().await.map_err(|e| e.to_string())?;
  if !response.status().is_success() {
    return Err(format!(
      "GitHub ref request for {branch} failed with status {}",
      response.status()
    ));
  }
  let payload: Value = response.json().await.map_err(|e| e.to_string())?;
  payload
    .get("object")
    .and_then(|v| v.get("sha"))
    .and_then(|v| v.as_str())
    .map(|v| v.to_string())
    .ok_or_else(|| format!("Missing sha in ref response for {branch}"))
}

pub(crate) async fn create_branch(
  client: &reqwest::Client,
  repo: &str,
  branch: &str,
  from_sha: &str,
) -> Result<(), String> {
  let (owner, name) = parse_repo(repo)?;
  let url = format!("https://api.github.com/repos/{owner}/{name}/git/refs");
  let response = client
    .post(url)
    .json(&serde_json::json!({ "ref": format!("refs/heads/{branch}"), "sha": from_sha }))
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if !response.status().is_success() {
    return Err(format!(
      "GitHub create branch failed with status {}",
      response.status()
    ));
  }
  Ok(())
}

pub(crate) async fn put_file_on_branch(
  client: &reqwest::Client,
  repo: &str,
  file_path: &str,
  branch: &str,
  new_content: &str,
  commit_message: &str,
  prev_sha: &str,
) -> Result<(), String> {
  let (owner, name) = parse_repo(repo)?;
  let encoded = base64::engine::general_purpose::STANDARD.encode(new_content.as_bytes());
  let url = format!("https://api.github.com/repos/{owner}/{name}/contents/{file_path}");
  let response = client
    .put(url)
    .json(&serde_json::json!({
      "message": commit_message,
      "content": encoded,
      "sha": prev_sha,
      "branch": branch
    }))
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if !response.status().is_success() {
    return Err(format!(
      "GitHub update file failed with status {}",
      response.status()
    ));
  }
  Ok(())
}

pub(crate) async fn open_pr(
  client: &reqwest::Client,
  repo: &str,
  head: &str,
  base: &str,
  title: &str,
  body: &str,
) -> Result<CreatedPr, String> {
  let (owner, name) = parse_repo(repo)?;
  let url = format!("https://api.github.com/repos/{owner}/{name}/pulls");
  let response = client
    .post(url)
    .json(&serde_json::json!({
      "title": title,
      "body": body,
      "head": head,
      "base": base
    }))
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if !response.status().is_success() {
    return Err(format!(
      "GitHub create PR failed with status {}",
      response.status()
    ));
  }
  let pr: Value = response.json().await.map_err(|e| e.to_string())?;
  Ok(CreatedPr {
    number: pr.get("number").and_then(|v| v.as_u64()).unwrap_or(0),
    title: pr.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
    html_url: pr.get("html_url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
    created_at: pr.get("created_at").and_then(|v| v.as_str()).unwrap_or("").to_string(),
    branch: head.to_string(),
  })
}

pub(crate) async fn find_open_pr_by_branch_prefix(
  client: &reqwest::Client,
  repo: &str,
  prefix: &str,
) -> Result<Option<OpenPr>, String> {
  let (owner, name) = parse_repo(repo)?;
  let url =
    format!("https://api.github.com/repos/{owner}/{name}/pulls?state=open&per_page=100");
  let response = client.get(url).send().await.map_err(|e| e.to_string())?;
  if !response.status().is_success() {
    return Err(format!(
      "GitHub list PRs failed with status {}",
      response.status()
    ));
  }
  let payload: Value = response.json().await.map_err(|e| e.to_string())?;
  let prs = payload.as_array().cloned().unwrap_or_default();
  for pr in prs {
    let head_ref = pr
      .get("head")
      .and_then(|v| v.get("ref"))
      .and_then(|v| v.as_str())
      .unwrap_or("")
      .to_string();
    if !head_ref.starts_with(prefix) {
      continue;
    }
    return Ok(Some(OpenPr {
      number: pr.get("number").and_then(|v| v.as_u64()).unwrap_or(0),
      title: pr.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
      html_url: pr.get("html_url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
      head_ref,
      created_at: pr.get("created_at").and_then(|v| v.as_str()).unwrap_or("").to_string(),
    }));
  }
  Ok(None)
}

pub(crate) async fn fetch_pr_status(
  client: &reqwest::Client,
  repo: &str,
  pr_number: u64,
) -> Result<PrStatus, String> {
  let (owner, name) = parse_repo(repo)?;
  let url = format!("https://api.github.com/repos/{owner}/{name}/pulls/{pr_number}");
  let response = client.get(url).send().await.map_err(|e| e.to_string())?;
  if !response.status().is_success() {
    return Err(format!(
      "GitHub PR status request failed with status {}",
      response.status()
    ));
  }
  let payload: Value = response.json().await.map_err(|e| e.to_string())?;
  Ok(PrStatus {
    state: payload
      .get("state")
      .and_then(|v| v.as_str())
      .unwrap_or("unknown")
      .to_string(),
    merged: payload.get("merged").and_then(|v| v.as_bool()).unwrap_or(false),
    mergeable_state: payload
      .get("mergeable_state")
      .and_then(|v| v.as_str())
      .unwrap_or("unknown")
      .to_string(),
    merged_at: payload
      .get("merged_at")
      .and_then(|v| v.as_str())
      .map(|v| v.to_string()),
  })
}

pub(crate) async fn close_pr(
  client: &reqwest::Client,
  repo: &str,
  pr_number: u64,
) -> Result<(), String> {
  let (owner, name) = parse_repo(repo)?;
  let url = format!("https://api.github.com/repos/{owner}/{name}/pulls/{pr_number}");
  let response = client
    .patch(url)
    .json(&serde_json::json!({ "state": "closed" }))
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if !response.status().is_success() {
    return Err(format!(
      "GitHub close PR failed with status {}",
      response.status()
    ));
  }
  Ok(())
}
