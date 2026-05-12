use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineStep {
  pub id: u64,
  pub name: String,
  pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pipeline {
  pub id: u64,
  pub repo_id: u64,
  pub number: u64,
  pub repo: String,
  pub branch: String,
  pub commit_message: String,
  pub status: String,
  pub steps: Vec<PipelineStep>,
  pub duration_secs: i64,
  pub created_ago_secs: i64,
}

async fn read_woodpecker_token() -> Result<String, String> {
  let output = Command::new("security")
    .args([
      "find-generic-password",
      "-s",
      "opsmon",
      "-a",
      "opsmon.woodpecker_token",
      "-w",
    ])
    .output()
    .await
    .map_err(|e| format!("Failed to access keychain: {e}"))?;
  if !output.status.success() {
    return Err("Failed to read Woodpecker token from keychain".to_string());
  }
  let token = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
  Ok(token.trim().to_string())
}

fn parse_json_list(body: &str) -> Result<Vec<Value>, String> {
  let value: Value = serde_json::from_str(body)
    .map_err(|e| format!("Woodpecker response is not valid JSON: {e}"))?;
  if let Some(items) = value.as_array() {
    return Ok(items.to_vec());
  }
  for key in ["repos", "items", "data"] {
    if let Some(items) = value.get(key).and_then(|v| v.as_array()) {
      return Ok(items.to_vec());
    }
  }
  Err("Woodpecker response JSON does not contain a list".to_string())
}

#[tauri::command]
pub async fn list_pipelines(
  base_url: String,
  limit: u64,
) -> Result<Vec<Pipeline>, String> {
  let token = read_woodpecker_token().await?;
  let client = reqwest::Client::new();
  let repos_url = format!("{}/api/repos", base_url.trim_end_matches('/'));
  let repos_res = client
    .get(repos_url)
    .bearer_auth(token.clone())
    .header("Accept", "application/json")
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if repos_res.status() == StatusCode::UNAUTHORIZED {
    return Err("Authentication failed — check API token in keychain".to_string());
  }
  if !repos_res.status().is_success() {
    return Err(format!("Woodpecker request failed with status {}", repos_res.status()));
  }
  let repos_body = repos_res.text().await.map_err(|e| e.to_string())?;
  let repos = parse_json_list(&repos_body).map_err(|e| {
    let snippet: String = repos_body.chars().take(220).collect();
    format!("{e}. Response preview: {snippet}")
  })?;
  let first = repos.first().ok_or_else(|| "No repositories found".to_string())?;
  let repo_id = first.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
  let owner = first.get("owner").and_then(|v| v.as_str()).unwrap_or("");
  let name = first.get("name").and_then(|v| v.as_str()).unwrap_or("");
  let full_name = first
    .get("full_name")
    .and_then(|v| v.as_str())
    .unwrap_or("");
  if repo_id == 0 || owner.is_empty() || name.is_empty() {
    return Err("Failed to parse Woodpecker repository info".to_string());
  }
  let pipelines_url = format!(
    "{}/api/repos/{}/pipelines?limit={}&page=1",
    base_url.trim_end_matches('/'),
    repo_id,
    limit
  );
  let pipelines_res = client
    .get(pipelines_url)
    .bearer_auth(token)
    .header("Accept", "application/json")
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if !pipelines_res.status().is_success() {
    return Err(format!(
      "Woodpecker pipelines request failed with status {}",
      pipelines_res.status()
    ));
  }
  let pipelines_body = pipelines_res.text().await.map_err(|e| e.to_string())?;
  let list = parse_json_list(&pipelines_body).map_err(|e| {
    let snippet: String = pipelines_body.chars().take(220).collect();
    format!("{e}. Response preview: {snippet}")
  })?;
  let mut out = Vec::new();
  for item in list {
    let steps = item
      .get("workflows")
      .and_then(|v| v.as_array())
      .and_then(|arr| arr.first())
      .and_then(|wf| wf.get("children"))
      .and_then(|v| v.as_array())
      .cloned()
      .unwrap_or_default()
      .into_iter()
      .map(|s| PipelineStep {
        id: s.get("pid").and_then(|v| v.as_u64()).unwrap_or(0),
        name: s
          .get("name")
          .and_then(|v| v.as_str())
          .unwrap_or("-")
          .to_string(),
        status: s
          .get("state")
          .and_then(|v| v.as_str())
          .unwrap_or("unknown")
          .to_string(),
      })
      .collect();
    out.push(Pipeline {
      id: item.get("id").and_then(|v| v.as_u64()).unwrap_or(0),
      repo_id,
      number: item.get("number").and_then(|v| v.as_u64()).unwrap_or(0),
      repo: if full_name.is_empty() {
        format!("{owner}/{name}")
      } else {
        full_name.to_string()
      },
      branch: item
        .get("branch")
        .and_then(|v| v.as_str())
        .unwrap_or("-")
        .to_string(),
      commit_message: item
        .get("message")
        .and_then(|v| v.as_str())
        .unwrap_or("-")
        .to_string(),
      status: item
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string(),
      steps,
      duration_secs: 0,
      created_ago_secs: 0,
    });
  }
  Ok(out)
}

#[tauri::command]
pub async fn get_pipeline_logs(
  base_url: String,
  owner: String,
  repo: String,
  number: u64,
  step_id: u64,
) -> Result<String, String> {
  let token = read_woodpecker_token().await?;
  let url = format!(
    "{}/api/repos/{}/{}/pipelines/{}/logs/{}",
    base_url.trim_end_matches('/'),
    owner,
    repo,
    number,
    step_id
  );
  let response = reqwest::Client::new()
    .get(url)
    .bearer_auth(token)
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if response.status() == StatusCode::UNAUTHORIZED {
    return Err("Authentication failed — check API token in keychain".to_string());
  }
  if !response.status().is_success() {
    return Err(format!("Woodpecker logs request failed with status {}", response.status()));
  }
  response.text().await.map_err(|e| e.to_string())
}
