use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

use super::github::{
  create_branch, find_open_pr_by_branch_prefix, get_branch_head_sha, get_repo_file,
  get_yaml_value, github_client, open_pr, put_file_on_branch, read_github_pat, set_yaml_value,
  CreatedPr, OpenPr,
};
use super::metrics::prom_instant_query;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppOptimizeInput {
  pub name: String,
  pub namespace: String,
  pub tier: String,
  pub note: Option<String>,
  pub observation_days: u32,
  pub cpu_request_percentile: u32,
  pub cpu_limit_percentile: u32,
  pub mem_request_percentile: u32,
  pub mem_limit_headroom_pct: u32,
  pub values_file: String,
  pub resources_path: String,
  pub component_label: Option<String>,
  pub repo: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomResourceValues {
  pub cpu_request: String,
  pub cpu_limit: String,
  pub mem_request: String,
  pub mem_limit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceRecommendation {
  pub app_name: String,
  pub component_label: Option<String>,
  pub pod_pattern: String,
  pub namespace: String,
  pub tier: String,
  pub confidence: String,
  pub data_points: u64,
  pub observation_days: u32,
  pub note: Option<String>,
  pub current_cpu_request: String,
  pub current_cpu_limit: String,
  pub current_mem_request: String,
  pub current_mem_limit: String,
  pub rec_cpu_request: String,
  pub rec_cpu_limit: String,
  pub rec_mem_request: String,
  pub rec_mem_limit: String,
  pub cpu_request_delta_pct: f64,
  pub cpu_limit_delta_pct: f64,
  pub mem_request_delta_pct: f64,
  pub mem_limit_delta_pct: f64,
  pub resources_path: String,
  pub values_file: String,
  pub yaml_block_before: String,
}

fn parse_cpu_millicores(s: &str) -> f64 {
  let s = s.trim();
  if let Some(m) = s.strip_suffix('m') {
    m.parse::<f64>().unwrap_or(0.0)
  } else {
    s.parse::<f64>().unwrap_or(0.0) * 1000.0
  }
}

fn parse_mem_bytes(s: &str) -> f64 {
  let s = s.trim();
  if let Some(v) = s.strip_suffix("Gi") {
    v.parse::<f64>().unwrap_or(0.0) * 1024.0 * 1024.0 * 1024.0
  } else if let Some(v) = s.strip_suffix("Mi") {
    v.parse::<f64>().unwrap_or(0.0) * 1024.0 * 1024.0
  } else if let Some(v) = s.strip_suffix("Ki") {
    v.parse::<f64>().unwrap_or(0.0) * 1024.0
  } else if let Some(v) = s.strip_suffix('G') {
    v.parse::<f64>().unwrap_or(0.0) * 1_000_000_000.0
  } else if let Some(v) = s.strip_suffix('M') {
    v.parse::<f64>().unwrap_or(0.0) * 1_000_000.0
  } else if let Some(v) = s.strip_suffix('k') {
    v.parse::<f64>().unwrap_or(0.0) * 1_000.0
  } else {
    s.parse::<f64>().unwrap_or(0.0)
  }
}

fn ceil_to_multiple(val: f64, multiple: u64) -> u64 {
  let m = multiple as f64;
  ((val / m).ceil() as u64) * multiple
}

fn delta_pct(current: f64, recommended: f64) -> f64 {
  if current == 0.0 {
    return 0.0;
  }
  (recommended - current) / current * 100.0
}

fn extract_max_value(result: &serde_json::Value) -> (f64, u64) {
  let rows = result.as_array().cloned().unwrap_or_default();
  let count = rows.len() as u64;
  let max_val = rows
    .iter()
    .filter_map(|row| {
      row
        .get("value")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.get(1))
        .and_then(|v| v.as_str())
        .and_then(|v| v.parse::<f64>().ok())
    })
    .fold(f64::NEG_INFINITY, f64::max);
  let max_val = if max_val.is_infinite() || max_val.is_nan() {
    0.0
  } else {
    max_val
  };
  (max_val, count)
}

fn compute_confidence(data_points: u64, variance_ratio: f64) -> String {
  if variance_ratio > 3.0 {
    return "REVIEW".to_string();
  }
  if data_points > 2016 {
    "HIGH".to_string()
  } else if data_points > 1008 {
    "MEDIUM".to_string()
  } else {
    "LOW".to_string()
  }
}

fn format_yaml_block_before(
  cpu_request: &str,
  cpu_limit: &str,
  mem_request: &str,
  mem_limit: &str,
) -> String {
  format!(
    "requests:\n  cpu: {cpu_request}\n  memory: {mem_request}\nlimits:\n  cpu: {cpu_limit}\n  memory: {mem_limit}"
  )
}

fn get_str_from_yaml(value: &serde_yaml::Value, path: &str) -> String {
  let mut cur = value;
  for part in path.split('.') {
    match cur.get(part) {
      Some(next) => cur = next,
      None => return "0".to_string(),
    }
  }
  match cur {
    serde_yaml::Value::String(s) => s.clone(),
    serde_yaml::Value::Number(n) => n.to_string(),
    _ => "0".to_string(),
  }
}

async fn process_app(
  prom_url: String,
  app: AppOptimizeInput,
  client: reqwest::Client,
) -> Result<ResourceRecommendation, String> {
  // Read current values file from GitHub
  let (content, _sha) = get_repo_file(&client, &app.repo, &app.values_file).await?;

  let (current_cpu_request, current_cpu_limit, current_mem_request, current_mem_limit) =
    match get_yaml_value(&content, &app.resources_path) {
      Ok(resources) => (
        get_str_from_yaml(&resources, "requests.cpu"),
        get_str_from_yaml(&resources, "limits.cpu"),
        get_str_from_yaml(&resources, "requests.memory"),
        get_str_from_yaml(&resources, "limits.memory"),
      ),
      Err(_) => {
        return Ok(ResourceRecommendation {
          app_name: app.name.clone(),
          component_label: app.component_label.clone(),
          pod_pattern: app.namespace.clone(),
          namespace: app.namespace.clone(),
          tier: app.tier.clone(),
          confidence: "LOW".to_string(),
          data_points: 0,
          observation_days: app.observation_days,
          note: Some(format!(
            "resources_path '{}' not found in values file — check .opsmon.yaml",
            app.resources_path
          )),
          current_cpu_request: "—".to_string(),
          current_cpu_limit: "—".to_string(),
          current_mem_request: "—".to_string(),
          current_mem_limit: "—".to_string(),
          rec_cpu_request: "—".to_string(),
          rec_cpu_limit: "—".to_string(),
          rec_mem_request: "—".to_string(),
          rec_mem_limit: "—".to_string(),
          cpu_request_delta_pct: 0.0,
          cpu_limit_delta_pct: 0.0,
          mem_request_delta_pct: 0.0,
          mem_limit_delta_pct: 0.0,
          resources_path: app.resources_path.clone(),
          values_file: app.values_file.clone(),
          yaml_block_before: String::new(),
        });
      }
    };

  let ns = &app.namespace;
  let days = app.observation_days;
  let req_pct = app.cpu_request_percentile as f64 / 100.0;
  let lim_pct = app.cpu_limit_percentile as f64 / 100.0;
  let mem_req_pct = app.mem_request_percentile as f64 / 100.0;

  let cpu_req_query = format!(
    "quantile_over_time({req_pct}, \
     sum by (namespace, pod, container) (\
     rate(container_cpu_usage_seconds_total\
     {{namespace=\"{ns}\",container!=\"\"}}[5m]))[{days}d:5m]) * 1000"
  );
  let cpu_lim_query = format!(
    "quantile_over_time({lim_pct}, \
     sum by (namespace, pod, container) (\
     rate(container_cpu_usage_seconds_total\
     {{namespace=\"{ns}\",container!=\"\"}}[5m]))[{days}d:5m]) * 1000"
  );
  let mem_req_query = format!(
    "quantile_over_time({mem_req_pct}, \
     sum by (namespace, pod, container) (\
     container_memory_working_set_bytes\
     {{namespace=\"{ns}\",container!=\"\"}})[{days}d:5m])"
  );
  let mem_max_query = format!(
    "max_over_time(\
     sum by (namespace, pod, container) (\
     container_memory_working_set_bytes\
     {{namespace=\"{ns}\",container!=\"\"}})[{days}d:5m])"
  );

  let (cpu_req_res, cpu_lim_res, mem_req_res, mem_max_res) = tokio::join!(
    prom_instant_query(&prom_url, &cpu_req_query),
    prom_instant_query(&prom_url, &cpu_lim_query),
    prom_instant_query(&prom_url, &mem_req_query),
    prom_instant_query(&prom_url, &mem_max_query),
  );

  let cpu_req_result = cpu_req_res?;
  let cpu_lim_result = cpu_lim_res?;
  let mem_req_result = mem_req_res?;
  let mem_max_result = mem_max_res?;

  let (cpu_p50_max, data_count) = extract_max_value(&cpu_req_result);
  let (cpu_p99_max, _) = extract_max_value(&cpu_lim_result);
  let (mem_p95_max, _) = extract_max_value(&mem_req_result);
  let (mem_max_max, _) = extract_max_value(&mem_max_result);

  // data_points is theoretical based on window; 0 if Prometheus returned no data
  let data_points = if data_count == 0 {
    0
  } else {
    app.observation_days as u64 * 288
  };

  let variance_ratio = if cpu_p50_max > 0.0 {
    cpu_p99_max / cpu_p50_max
  } else {
    0.0
  };

  let headroom = app.mem_limit_headroom_pct as f64 / 100.0;
  let rec_cpu_req_m = ceil_to_multiple(cpu_p50_max.max(0.0), 5).max(5);
  let rec_cpu_lim_m = ceil_to_multiple(cpu_p99_max.max(0.0), 5).max(5);
  let rec_mem_req_mib = ceil_to_multiple(mem_p95_max.max(0.0) / (1024.0 * 1024.0), 4).max(4);
  let rec_mem_lim_mib =
    ceil_to_multiple(mem_max_max.max(0.0) / (1024.0 * 1024.0) * (1.0 + headroom), 4).max(4);

  let cur_cpu_req_m = parse_cpu_millicores(&current_cpu_request);
  let cur_cpu_lim_m = parse_cpu_millicores(&current_cpu_limit);
  let cur_mem_req_b = parse_mem_bytes(&current_mem_request);
  let cur_mem_lim_b = parse_mem_bytes(&current_mem_limit);

  let confidence = compute_confidence(data_points, variance_ratio);

  let yaml_block_before = format_yaml_block_before(
    &current_cpu_request,
    &current_cpu_limit,
    &current_mem_request,
    &current_mem_limit,
  );

  Ok(ResourceRecommendation {
    app_name: app.name.clone(),
    component_label: app.component_label.clone(),
    pod_pattern: app.namespace.clone(),
    namespace: app.namespace.clone(),
    tier: app.tier.clone(),
    confidence,
    data_points,
    observation_days: app.observation_days,
    note: app.note.clone(),
    current_cpu_request: current_cpu_request.clone(),
    current_cpu_limit: current_cpu_limit.clone(),
    current_mem_request: current_mem_request.clone(),
    current_mem_limit: current_mem_limit.clone(),
    rec_cpu_request: format!("{rec_cpu_req_m}m"),
    rec_cpu_limit: format!("{rec_cpu_lim_m}m"),
    rec_mem_request: format!("{rec_mem_req_mib}Mi"),
    rec_mem_limit: format!("{rec_mem_lim_mib}Mi"),
    cpu_request_delta_pct: delta_pct(cur_cpu_req_m, rec_cpu_req_m as f64),
    cpu_limit_delta_pct: delta_pct(cur_cpu_lim_m, rec_cpu_lim_m as f64),
    mem_request_delta_pct: delta_pct(cur_mem_req_b, (rec_mem_req_mib as f64) * 1024.0 * 1024.0),
    mem_limit_delta_pct: delta_pct(cur_mem_lim_b, (rec_mem_lim_mib as f64) * 1024.0 * 1024.0),
    resources_path: app.resources_path.clone(),
    values_file: app.values_file.clone(),
    yaml_block_before,
  })
}

#[tauri::command]
pub async fn get_resource_recommendations(
  prometheus_url: String,
  apps: Vec<AppOptimizeInput>,
) -> Result<Vec<ResourceRecommendation>, String> {
  if prometheus_url.trim().is_empty() {
    return Err("Monitoring stack not configured yet".to_string());
  }
  let pat = read_github_pat().await?;
  let client = github_client(&pat)?;

  let handles: Vec<tokio::task::JoinHandle<Result<ResourceRecommendation, String>>> = apps
    .into_iter()
    .map(|app| {
      let purl = prometheus_url.clone();
      let c = client.clone();
      tokio::spawn(async move { process_app(purl, app, c).await })
    })
    .collect();

  let mut recs = Vec::with_capacity(handles.len());
  let mut errors = Vec::new();
  for handle in handles {
    match handle.await {
      Ok(Ok(rec)) => recs.push(rec),
      Ok(Err(e)) => errors.push(e),
      Err(e) => errors.push(format!("Task error: {e}")),
    }
  }
  // Return partial results if any succeeded; surface errors only if all failed
  if recs.is_empty() && !errors.is_empty() {
    return Err(errors.join("; "));
  }
  Ok(recs)
}

#[tauri::command]
pub async fn get_open_optimization_pr(
  repo: String,
  app: String,
  component: Option<String>,
) -> Result<Option<OpenPr>, String> {
  let pat = read_github_pat().await?;
  let client = github_client(&pat)?;
  let prefix = match &component {
    Some(c) => format!("optimize/{app}-{c}-resources"),
    None => format!("optimize/{app}-resources"),
  };
  find_open_pr_by_branch_prefix(&client, &repo, &prefix).await
}

#[tauri::command]
pub async fn create_optimization_pr(
  repo: String,
  app_name: String,
  component_label: Option<String>,
  values_file: String,
  resources_path: String,
  recommendation: ResourceRecommendation,
  custom_values: Option<CustomResourceValues>,
) -> Result<CreatedPr, String> {
  // Guard: no concurrent open PR for same app+component
  let existing =
    get_open_optimization_pr(repo.clone(), app_name.clone(), component_label.clone()).await?;
  if existing.is_some() {
    return Err("Optimization PR pending review — open PR already exists".to_string());
  }

  let pat = read_github_pat().await?;
  let client = github_client(&pat)?;

  // Re-fetch values file for freshness check (EC-D6 analog)
  let (latest_content, latest_sha) = get_repo_file(&client, &repo, &values_file).await?;
  let current_block = match get_yaml_value(&latest_content, &resources_path) {
    Ok(resources) => {
      let cur_cpu_req = get_str_from_yaml(&resources, "requests.cpu");
      let cur_cpu_lim = get_str_from_yaml(&resources, "limits.cpu");
      let cur_mem_req = get_str_from_yaml(&resources, "requests.memory");
      let cur_mem_lim = get_str_from_yaml(&resources, "limits.memory");
      format_yaml_block_before(&cur_cpu_req, &cur_cpu_lim, &cur_mem_req, &cur_mem_lim)
    }
    Err(_) => {
      return Err(format!(
        "resources_path '{resources_path}' not found in values file — check .opsmon.yaml"
      ));
    }
  };
  if current_block != recommendation.yaml_block_before {
    return Err("Values file changed externally — preview refreshed".to_string());
  }

  // Choose final values: custom if provided, else recommended
  let (new_cpu_req, new_cpu_lim, new_mem_req, new_mem_lim) = match &custom_values {
    Some(cv) => (
      cv.cpu_request.clone(),
      cv.cpu_limit.clone(),
      cv.mem_request.clone(),
      cv.mem_limit.clone(),
    ),
    None => (
      recommendation.rec_cpu_request.clone(),
      recommendation.rec_cpu_limit.clone(),
      recommendation.rec_mem_request.clone(),
      recommendation.rec_mem_limit.clone(),
    ),
  };

  // Compute actual deltas for PR body (may differ from recommendation if custom values)
  let actual_cpu_req_delta =
    delta_pct(parse_cpu_millicores(&recommendation.current_cpu_request), parse_cpu_millicores(&new_cpu_req));
  let actual_cpu_lim_delta =
    delta_pct(parse_cpu_millicores(&recommendation.current_cpu_limit), parse_cpu_millicores(&new_cpu_lim));
  let actual_mem_req_delta =
    delta_pct(parse_mem_bytes(&recommendation.current_mem_request), parse_mem_bytes(&new_mem_req));
  let actual_mem_lim_delta =
    delta_pct(parse_mem_bytes(&recommendation.current_mem_limit), parse_mem_bytes(&new_mem_lim));

  // Build new resources YAML value from a formatted string (preserves readable YAML)
  let resources_yaml = format!(
    "requests:\n  cpu: {new_cpu_req}\n  memory: {new_mem_req}\nlimits:\n  cpu: {new_cpu_lim}\n  memory: {new_mem_lim}"
  );
  let new_resources: serde_yaml::Value = serde_yaml::from_str(&resources_yaml)
    .map_err(|e| format!("Failed to build resources yaml: {e}"))?;
  let updated_content = set_yaml_value(&latest_content, &resources_path, new_resources)?;

  // Build branch name
  let ts = SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map_err(|e| e.to_string())?
    .as_secs();
  let component_slug = component_label.as_deref().unwrap_or("");
  let branch = if component_slug.is_empty() {
    format!("optimize/{app_name}-resources-{ts}")
  } else {
    format!("optimize/{app_name}-{component_slug}-resources-{ts}")
  };

  let component_display = component_label
    .as_deref()
    .map(|c| format!(" ({c})"))
    .unwrap_or_default();

  let title = format!(
    "chore(optimize): right-size {app_name}{component_display} resources (CPU {}% / Mem {}%)",
    actual_cpu_lim_delta as i64,
    actual_mem_lim_delta as i64,
  );

  let review_suffix = if recommendation.confidence == "REVIEW" {
    "\n\n> ⚠ High variance workload — verify against actual peak usage before merging."
  } else {
    ""
  };

  let body = format!(
    "## Optimization recommendation\n\n\
     **App:** {app_name}{component_display}  \n\
     **Namespace:** {ns}  \n\
     **Observation window:** {days} days · {pts} data points  \n\
     **Confidence:** {confidence}{review_suffix}\n\n\
     | Field      | Before                         | After                          | Δ           |\n\
     |------------|--------------------------------|--------------------------------|-------------|\n\
     | CPU req    | {cur_cpu_req:<30} | {new_cpu_req:<30} | {d_cr:>+.0}%   |\n\
     | CPU limit  | {cur_cpu_lim:<30} | {new_cpu_lim:<30} | {d_cl:>+.0}%   |\n\
     | Mem req    | {cur_mem_req:<30} | {new_mem_req:<30} | {d_mr:>+.0}%   |\n\
     | Mem limit  | {cur_mem_lim:<30} | {new_mem_lim:<30} | {d_ml:>+.0}%   |\n\n\
     _Generated by opsmon._",
    app_name = app_name,
    component_display = component_display,
    ns = recommendation.namespace,
    days = recommendation.observation_days,
    pts = recommendation.data_points,
    confidence = recommendation.confidence,
    review_suffix = review_suffix,
    cur_cpu_req = recommendation.current_cpu_request,
    new_cpu_req = new_cpu_req,
    d_cr = actual_cpu_req_delta,
    cur_cpu_lim = recommendation.current_cpu_limit,
    new_cpu_lim = new_cpu_lim,
    d_cl = actual_cpu_lim_delta,
    cur_mem_req = recommendation.current_mem_request,
    new_mem_req = new_mem_req,
    d_mr = actual_mem_req_delta,
    cur_mem_lim = recommendation.current_mem_limit,
    new_mem_lim = new_mem_lim,
    d_ml = actual_mem_lim_delta,
  );

  let main_sha = get_branch_head_sha(&client, &repo, "main").await?;
  create_branch(&client, &repo, &branch, &main_sha).await?;
  put_file_on_branch(
    &client,
    &repo,
    &values_file,
    &branch,
    &updated_content,
    &format!("chore(optimize): right-size {app_name}{component_display} resources"),
    &latest_sha,
  )
  .await?;
  open_pr(&client, &repo, &branch, "main", &title, &body).await
}
