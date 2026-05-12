use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarborArtifact {
  pub repository: String,
  pub tag: String,
  pub size_bytes: u64,
  pub pushed_ago_secs: i64,
  pub pushed_at: String,
  pub scan_status: String,
  pub cve_count: u32,
}

async fn read_harbor_credentials() -> Result<(String, String), String> {
  let username_output = Command::new("security")
    .args([
      "find-generic-password",
      "-s",
      "opsmon",
      "-a",
      "opsmon.harbor_username",
      "-w",
    ])
    .output()
    .await
    .map_err(|e| format!("Failed to access keychain: {e}"))?;
  if !username_output.status.success() {
    return Err("Failed to read Harbor username from keychain".to_string());
  }
  let password_output = Command::new("security")
    .args([
      "find-generic-password",
      "-s",
      "opsmon",
      "-a",
      "opsmon.harbor_password",
      "-w",
    ])
    .output()
    .await
    .map_err(|e| format!("Failed to access keychain: {e}"))?;
  if !password_output.status.success() {
    return Err("Failed to read Harbor password from keychain".to_string());
  }
  let username = String::from_utf8(username_output.stdout).map_err(|e| e.to_string())?;
  let password = String::from_utf8(password_output.stdout).map_err(|e| e.to_string())?;
  Ok((username, password))
}

#[tauri::command]
pub async fn list_repositories(harbor_url: String) -> Result<Vec<HarborArtifact>, String> {
  let (username, password) = read_harbor_credentials().await?;
  let username = username.trim().to_string();
  let password = password.trim().to_string();
  let client = reqwest::Client::new();
  let projects_url = format!("{}/api/v2.0/projects", harbor_url.trim_end_matches('/'));
  let projects_res = client
    .get(projects_url)
    .basic_auth(username.clone(), Some(password.clone()))
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if !projects_res.status().is_success() {
    return Err(format!("Harbor projects request failed with status {}", projects_res.status()));
  }
  let projects: Vec<Value> = projects_res.json().await.map_err(|e| e.to_string())?;
  let mut artifacts_out = Vec::new();
  let mut repos_seen = 0usize;
  let mut artifacts_seen = 0usize;
  for project in projects {
    let project_name = project.get("name").and_then(|v| v.as_str()).unwrap_or("");
    if project_name.is_empty() {
      continue;
    }
    let repos_url = format!(
      "{}/api/v2.0/projects/{}/repositories",
      harbor_url.trim_end_matches('/'),
      project_name
    );
    let repos_res = client
      .get(repos_url)
      .basic_auth(username.clone(), Some(password.clone()))
      .send()
      .await
      .map_err(|e| e.to_string())?;
    if !repos_res.status().is_success() {
      continue;
    }
    let repos: Vec<Value> = repos_res.json().await.map_err(|e| e.to_string())?;
    for repo in repos {
      let repo_name = repo.get("name").and_then(|v| v.as_str()).unwrap_or("");
      if repo_name.is_empty() {
        continue;
      }
      repos_seen += 1;
      let repo_leaf = repo_name
        .strip_prefix(&format!("{project_name}/"))
        .unwrap_or(repo_name);
      let encoded_repo = repo_leaf.replace('/', "%2F");
      let artifacts_url = format!(
        "{}/api/v2.0/projects/{}/repositories/{}/artifacts?with_scan_overview=true&with_tag=true&page_size=20",
        harbor_url.trim_end_matches('/'),
        project_name,
        encoded_repo
      );
      let artifacts_res = client
        .get(artifacts_url)
        .basic_auth(username.clone(), Some(password.clone()))
        .send()
        .await
        .map_err(|e| e.to_string())?;
      if !artifacts_res.status().is_success() {
        continue;
      }
      let artifacts: Vec<Value> = artifacts_res.json().await.map_err(|e| e.to_string())?;
      artifacts_seen += artifacts.len();
      for artifact in artifacts {
        let size_bytes = artifact.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let tags = artifact
          .get("tags")
          .and_then(|v| v.as_array())
          .cloned()
          .unwrap_or_default();
        let tag = artifact
          .get("tags")
          .and_then(|v| v.as_array())
          .and_then(|arr| {
            arr
              .iter()
              .find(|entry| entry.get("name").and_then(|v| v.as_str()) == Some("latest"))
              .or_else(|| arr.first())
          })
          .and_then(|tag| tag.get("name"))
          .and_then(|v| v.as_str())
          .unwrap_or("untagged")
          .to_string();
        let pushed_at = tags
          .iter()
          .filter_map(|entry| entry.get("push_time").and_then(|v| v.as_str()))
          .max()
          .map(|v| v.to_string())
          .or_else(|| {
            artifact
              .get("push_time")
              .and_then(|v| v.as_str())
              .map(|v| v.to_string())
          })
          .unwrap_or_else(|| "-".to_string());
        let report = artifact
          .get("scan_overview")
          .and_then(|v| v.get("application/vnd.security.vulnerability.report"))
          .and_then(|v| v.get("summary"));
        let cve_count = report
          .and_then(|s| s.get("total_count"))
          .and_then(|v| v.as_u64())
          .unwrap_or(0) as u32;
        let high = report
          .and_then(|s| s.get("summary"))
          .and_then(|s| s.get("High"))
          .and_then(|v| v.as_u64())
          .unwrap_or(0);
        let critical = report
          .and_then(|s| s.get("summary"))
          .and_then(|s| s.get("Critical"))
          .and_then(|v| v.as_u64())
          .unwrap_or(0);
        let scan_status = if cve_count == 0 {
          "clean".to_string()
        } else if critical > 0 {
          "critical".to_string()
        } else if high > 0 {
          "high".to_string()
        } else {
          "medium".to_string()
        };
        artifacts_out.push(HarborArtifact {
          repository: repo_name.to_string(),
          tag,
          size_bytes,
          pushed_ago_secs: 0,
          pushed_at,
          scan_status,
          cve_count,
        });
      }
    }
  }
  if artifacts_out.is_empty() {
    return Err(
      format!(
        "No Harbor artifacts found (repos discovered: {repos_seen}, artifact rows: {artifacts_seen}). Verify robot account project permissions and artifact read access."
      ),
    );
  }
  Ok(artifacts_out)
}

#[tauri::command]
pub async fn list_tags(repository: String) -> Result<Vec<String>, String> {
  Ok(vec![format!("{repository}:latest")])
}
