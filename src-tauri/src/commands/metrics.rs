use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrometheusResult {
  pub pod: String,
  pub value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LokiLogLine {
  pub timestamp: String,
  pub source: String,
  pub message: String,
  pub level: String,
}

pub(crate) async fn prom_instant_query(
  base_url: &str,
  query: &str,
) -> Result<serde_json::Value, String> {
  let url = format!("{}/api/v1/query", base_url.trim_end_matches('/'));
  let client = reqwest::Client::builder()
    .timeout(Duration::from_secs(30))
    .build()
    .map_err(|e| e.to_string())?;
  let response = client
    .get(&url)
    .query(&[("query", query)])
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if !response.status().is_success() {
    return Err(format!("Prometheus request failed with status {}", response.status()));
  }
  let payload: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
  Ok(
    payload
      .get("data")
      .and_then(|v| v.get("result"))
      .cloned()
      .unwrap_or(serde_json::Value::Array(vec![])),
  )
}

#[tauri::command]
pub async fn query_prometheus(
  prometheus_url: String,
  query: String,
) -> Result<Vec<PrometheusResult>, String> {
  if prometheus_url.trim().is_empty() {
    return Err("Monitoring stack not configured yet".to_string());
  }
  let result = prom_instant_query(&prometheus_url, &query).await?;
  let mut out = Vec::new();
  for row in result.as_array().cloned().unwrap_or_default() {
    let pod = row
      .get("metric")
      .and_then(|m| m.get("pod"))
      .and_then(|v| v.as_str())
      .unwrap_or("unknown")
      .to_string();
    let value = row
      .get("value")
      .and_then(|v| v.as_array())
      .and_then(|arr| arr.get(1))
      .and_then(|v| v.as_str())
      .and_then(|v| v.parse::<f64>().ok())
      .unwrap_or(0.0);
    out.push(PrometheusResult { pod, value });
  }
  Ok(out)
}

#[tauri::command]
pub async fn query_loki(
  loki_url: String,
  query: String,
  limit: u32,
) -> Result<Vec<LokiLogLine>, String> {
  if loki_url.trim().is_empty() {
    return Err("Loki URL is not configured".to_string());
  }
  let url = format!("{}/loki/api/v1/query_range", loki_url.trim_end_matches('/'));
  let now_ns = SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map_err(|e| e.to_string())?
    .as_nanos()
    .to_string();
  let response = reqwest::Client::new()
    .get(url)
    .query(&[
      ("query", query.as_str()),
      ("limit", &limit.to_string()),
      ("direction", "backward"),
      ("end", now_ns.as_str()),
    ])
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if !response.status().is_success() {
    return Err(format!("Loki request failed with status {}", response.status()));
  }
  let payload: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
  let mut out = Vec::new();
  for stream in payload
    .get("data")
    .and_then(|v| v.get("result"))
    .and_then(|v| v.as_array())
    .cloned()
    .unwrap_or_default()
  {
    let source = stream
      .get("stream")
      .and_then(|v| v.get("pod"))
      .and_then(|v| v.as_str())
      .unwrap_or("unknown")
      .to_string();
    for pair in stream
      .get("values")
      .and_then(|v| v.as_array())
      .cloned()
      .unwrap_or_default()
    {
      let timestamp = pair.get(0).and_then(|v| v.as_str()).unwrap_or("").to_string();
      let message = pair.get(1).and_then(|v| v.as_str()).unwrap_or("").to_string();
      let level = if message.contains("ERROR") || message.contains("error") {
        "error"
      } else if message.contains("WARN") || message.contains("warn") {
        "warn"
      } else if message.contains("success") || message.contains("SUCCESS") {
        "success"
      } else {
        "info"
      };
      out.push(LokiLogLine {
        timestamp,
        source: source.clone(),
        message,
        level: level.to_string(),
      });
    }
  }
  Ok(out)
}
