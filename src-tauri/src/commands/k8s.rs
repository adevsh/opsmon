use k8s_openapi::api::core::v1::{Node, Pod};
use kube::api::{ListParams, LogParams};
use kube::{Api, Client, ResourceExt};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PodSummary {
  pub name: String,
  pub namespace: String,
  pub status: String,
  pub restarts: i32,
  pub cpu_request: String,
  pub mem_request: String,
  pub node: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeSummary {
  pub name: String,
  pub role: String,
  pub status: String,
  pub version: String,
  pub cpu_capacity: String,
  pub mem_capacity: String,
  pub os_image: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogLine {
  pub timestamp: String,
  pub pod: String,
  pub namespace: String,
  pub message: String,
  pub level: String,
}

#[tauri::command]
pub async fn list_pods(namespace: Option<String>) -> Result<Vec<PodSummary>, String> {
  let client = Client::try_default().await.map_err(|e| e.to_string())?;
  let pods: Api<Pod> = match namespace {
    Some(ns) if !ns.is_empty() && ns != "all" => Api::namespaced(client, &ns),
    _ => Api::all(client),
  };
  let list = pods.list(&ListParams::default()).await.map_err(|e| e.to_string())?;
  let data = list
    .items
    .into_iter()
    .map(|p| {
      let name = p.name_any();
      let namespace = p.namespace().unwrap_or_else(|| "default".to_string());
      let spec = p.spec.unwrap_or_default();
      let status_obj = p.status.unwrap_or_default();
      let status = status_obj.phase.unwrap_or_else(|| "Unknown".to_string());
      let restarts = status_obj
        .container_statuses
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.restart_count)
        .sum();
      let mut cpu_request = "0".to_string();
      let mut mem_request = "0".to_string();
      for c in spec.containers {
        if let Some(resources) = c.resources {
          if let Some(requests) = resources.requests {
            if let Some(cpu) = requests.get("cpu") {
              cpu_request = cpu.0.clone();
            }
            if let Some(mem) = requests.get("memory") {
              mem_request = mem.0.clone();
            }
          }
        }
      }
      PodSummary {
        name,
        namespace,
        status,
        restarts,
        cpu_request,
        mem_request,
        node: spec.node_name.unwrap_or_else(|| "-".to_string()),
      }
    })
    .collect();
  Ok(data)
}

#[tauri::command]
pub async fn list_nodes() -> Result<Vec<NodeSummary>, String> {
  let client = Client::try_default().await.map_err(|e| e.to_string())?;
  let nodes: Api<Node> = Api::all(client);
  let list = nodes.list(&ListParams::default()).await.map_err(|e| e.to_string())?;
  let data = list
    .items
    .into_iter()
    .map(|n| {
      let name = n.name_any();
      let labels = n.metadata.labels.unwrap_or_default();
      let role = if labels.contains_key("node-role.kubernetes.io/control-plane")
        || labels.contains_key("node-role.kubernetes.io/master")
      {
        "control-plane".to_string()
      } else {
        "worker".to_string()
      };
      let node_status = n.status.unwrap_or_default();
      let status = node_status
        .conditions
        .unwrap_or_default()
        .into_iter()
        .find(|c| c.type_ == "Ready")
        .map(|c| if c.status == "True" { "Ready".to_string() } else { "NotReady".to_string() })
        .unwrap_or_else(|| "Unknown".to_string());
      let capacity = node_status.capacity.unwrap_or_default();
      NodeSummary {
        name,
        role,
        status,
        version: node_status
          .node_info
          .as_ref()
          .map(|i| i.kubelet_version.clone())
          .unwrap_or_else(|| "-".to_string()),
        cpu_capacity: capacity.get("cpu").map(|q| q.0.clone()).unwrap_or_else(|| "-".to_string()),
        mem_capacity: capacity
          .get("memory")
          .map(|q| q.0.clone())
          .unwrap_or_else(|| "-".to_string()),
        os_image: node_status
          .node_info
          .as_ref()
          .map(|i| i.os_image.clone())
          .unwrap_or_else(|| "-".to_string()),
      }
    })
    .collect();
  Ok(data)
}

#[tauri::command]
pub async fn get_pod_logs(
  pod: String,
  namespace: String,
  tail: u32,
  since_secs: Option<u32>,
) -> Result<Vec<LogLine>, String> {
  let client = Client::try_default().await.map_err(|e| e.to_string())?;
  let pods: Api<Pod> = Api::namespaced(client, &namespace);
  let mut params = LogParams {
    tail_lines: Some(tail as i64),
    timestamps: true,
    ..Default::default()
  };
  if let Some(v) = since_secs {
    params.since_seconds = Some(v as i64);
  }
  let raw = pods.logs(&pod, &params).await.map_err(|e| e.to_string())?;
  let lines = raw
    .lines()
    .filter(|line| !line.trim().is_empty())
    .map(|line| {
      let mut parts = line.splitn(2, ' ');
      let first = parts.next().unwrap_or("");
      let (timestamp, message) = if first.contains('T') && (first.ends_with('Z') || first.contains('+')) {
        (first.to_string(), parts.next().unwrap_or("").to_string())
      } else {
        ("".to_string(), line.to_string())
      };
      let level = if line.contains("ERROR") || line.contains("error") {
        "error"
      } else if line.contains("WARN") || line.contains("warn") {
        "warn"
      } else if line.contains("success") || line.contains("SUCCESS") {
        "success"
      } else {
        "info"
      };
      LogLine {
        timestamp,
        pod: pod.clone(),
        namespace: namespace.clone(),
        message,
        level: level.to_string(),
      }
    })
    .collect();
  Ok(lines)
}
