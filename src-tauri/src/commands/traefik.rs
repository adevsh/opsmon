use k8s_openapi::api::core::v1::Secret;
use k8s_openapi::api::networking::v1::Ingress;
use kube::{Api, Client, ResourceExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};
use x509_parser::pem::parse_x509_pem;
use x509_parser::prelude::parse_x509_certificate;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraefikRouter {
  pub name: String,
  pub rule: String,
  pub service: String,
  pub tls: bool,
  pub cert_expiry_days: Option<i64>,
  pub status: String,
}

fn cert_expiry_days_from_bytes(cert_bytes: &[u8]) -> Option<i64> {
  let not_after_ts = if let Ok((_, pem)) = parse_x509_pem(cert_bytes) {
    let (_, cert) = parse_x509_certificate(&pem.contents).ok()?;
    cert.validity().not_after.timestamp()
  } else {
    let (_, cert) = parse_x509_certificate(cert_bytes).ok()?;
    cert.validity().not_after.timestamp()
  };
  let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
  Some((not_after_ts - now) / 86_400)
}

async fn list_routers_from_k8s() -> Result<Vec<TraefikRouter>, String> {
  let client = Client::try_default().await.map_err(|e| e.to_string())?;
  let ingresses: Api<Ingress> = Api::all(client.clone());
  let secrets: Api<Secret> = Api::all(client);
  let mut secret_expiry_map: HashMap<String, i64> = HashMap::new();
  let secret_list = secrets
    .list(&Default::default())
    .await
    .map_err(|e| format!("Fallback secret list failed: {e}"))?;
  for secret in secret_list.items {
    let namespace = secret.namespace().unwrap_or_else(|| "default".to_string());
    let name = secret.name_any();
    let key = format!("{namespace}/{name}");
    let expiry = secret
      .data
      .as_ref()
      .and_then(|data| data.get("tls.crt"))
      .and_then(|crt| cert_expiry_days_from_bytes(&crt.0));
    if let Some(days) = expiry {
      secret_expiry_map.insert(key, days);
    }
  }
  let list = ingresses
    .list(&Default::default())
    .await
    .map_err(|e| format!("Fallback ingress list failed: {e}"))?;
  let mut out = Vec::new();
  for ingress in list.items {
    let name = ingress.name_any();
    let namespace = ingress.namespace().unwrap_or_else(|| "default".to_string());
    let spec = ingress.spec.unwrap_or_default();
    let tls_entries = spec.tls.unwrap_or_default();
    let has_tls = !tls_entries.is_empty();
    let cert_expiry_days = tls_entries
      .iter()
      .filter_map(|entry| entry.secret_name.as_ref())
      .filter_map(|secret_name| secret_expiry_map.get(&format!("{namespace}/{secret_name}")).copied())
      .min();
    for rule in spec.rules.unwrap_or_default() {
      let host = rule.host.unwrap_or_else(|| "*".to_string());
      let mut services = HashSet::new();
      if let Some(http) = rule.http {
        for path in http.paths {
          if let Some(service) = path.backend.service {
            services.insert(service.name);
          }
        }
      }
      let service = if services.is_empty() {
        "-".to_string()
      } else {
        let mut names = services.into_iter().collect::<Vec<String>>();
        names.sort();
        names.join(", ")
      };
      out.push(TraefikRouter {
        name: name.clone(),
        rule: format!("Host(`{host}`)"),
        service,
        tls: has_tls,
        cert_expiry_days,
        status: "k8s-fallback".to_string(),
      });
    }
  }
  Ok(out)
}

#[tauri::command]
pub async fn list_routers(traefik_api_url: String) -> Result<Vec<TraefikRouter>, String> {
  let url = format!("{}/http/routers", traefik_api_url.trim_end_matches('/'));
  let response = reqwest::Client::new().get(url).send().await;
  let response = match response {
    Ok(v) => v,
    Err(e) => {
      let fallback = list_routers_from_k8s().await?;
      if fallback.is_empty() {
        return Err(format!("Traefik request failed and k8s fallback returned no ingress data: {e}"));
      }
      return Ok(fallback);
    }
  };
  if !response.status().is_success() {
    let fallback = list_routers_from_k8s().await?;
    if fallback.is_empty() {
      return Err(format!(
        "Traefik request failed with status {} and k8s fallback returned no ingress data",
        response.status()
      ));
    }
    return Ok(fallback);
  }
  let body = response.text().await.map_err(|e| e.to_string())?;
  let routers: Vec<Value> = match serde_json::from_str(&body) {
    Ok(v) => v,
    Err(_) => {
      let fallback = list_routers_from_k8s().await?;
      if fallback.is_empty() {
        return Err("Traefik response was not JSON and k8s fallback returned no ingress data".to_string());
      }
      return Ok(fallback);
    }
  };
  let mut out = Vec::new();
  for item in routers {
    let tls = item.get("tls").is_some();
    out.push(TraefikRouter {
      name: item
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("-")
        .to_string(),
      rule: item
        .get("rule")
        .and_then(|v| v.as_str())
        .unwrap_or("-")
        .to_string(),
      service: item
        .get("service")
        .and_then(|v| v.as_str())
        .unwrap_or("-")
        .to_string(),
      tls,
      cert_expiry_days: None,
      status: item
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string(),
    });
  }
  Ok(out)
}
