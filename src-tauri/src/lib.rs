mod commands;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
  tauri::Builder::default()
    .plugin(tauri_plugin_keychain::init())
    .plugin(tauri_plugin_store::Builder::new().build())
    .plugin(tauri_plugin_notification::init())
    .plugin(tauri_plugin_shell::init())
    .invoke_handler(tauri::generate_handler![
      commands::k8s::list_pods,
      commands::k8s::list_nodes,
      commands::k8s::get_pod_logs,
      commands::argocd::list_apps,
      commands::argocd::get_app_diff,
      commands::argocd::sync_app,
      commands::config::get_connection_config,
      commands::config::update_github_pat,
      commands::config::update_preferences,
      commands::woodpecker::list_pipelines,
      commands::woodpecker::get_pipeline_logs,
      commands::harbor::list_repositories,
      commands::harbor::list_tags,
      commands::traefik::list_routers,
      commands::metrics::query_prometheus,
      commands::metrics::query_loki,
      commands::deploy::validate_github_pat,
      commands::deploy::fetch_opsmon_config,
      commands::deploy::get_current_tag,
      commands::deploy::list_harbor_tags,
      commands::deploy::get_open_deploy_pr,
      commands::deploy::create_deploy_pr,
      commands::deploy::get_pr_status,
      commands::deploy::cancel_deploy_pr,
      commands::optimize::get_resource_recommendations,
      commands::optimize::get_open_optimization_pr,
      commands::optimize::create_optimization_pr,
    ])
    .run(tauri::generate_context!())
    .expect("error while running tauri application");
}
