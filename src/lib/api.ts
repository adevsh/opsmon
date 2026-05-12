import { invoke } from "@tauri-apps/api/core";
import type {
  AppOptimizeInput,
  ArgoApp,
  ArgoDiff,
  ConnectionConfig,
  CreatedPr,
  CurrentTag,
  CustomResourceValues,
  HarborArtifact,
  ImageTag,
  LogLine,
  LokiLogLine,
  NodeSummary,
  OpenPr,
  OpsmonConfig,
  Pipeline,
  PodSummary,
  PrStatus,
  PrometheusResult,
  ResourceRecommendation,
  TraefikRouter,
} from "./types";

export const listPods = async (namespace?: string) =>
  invoke<PodSummary[]>("list_pods", { namespace });
export const getConnectionConfig = async () =>
  invoke<ConnectionConfig>("get_connection_config");
export const listNodes = async () => invoke<NodeSummary[]>("list_nodes");
export const listArgoApps = async (baseUrl: string) =>
  invoke<ArgoApp[]>("list_apps", { baseUrl });
export const getArgoDiff = async (baseUrl: string, appName: string) =>
  invoke<ArgoDiff>("get_app_diff", { baseUrl, appName });
export const syncArgoApp = async (baseUrl: string, appName: string) =>
  invoke("sync_app", { baseUrl, appName });
export const getPodLogs = async (
  pod: string,
  namespace: string,
  tail = 200,
  sinceSecs?: number,
) =>
  invoke<LogLine[]>("get_pod_logs", {
    pod,
    namespace,
    tail,
    sinceSecs,
  });
export const listPipelines = async (baseUrl: string, limit = 10) =>
  invoke<Pipeline[]>("list_pipelines", { baseUrl, limit });
export const getPipelineLogs = async (
  baseUrl: string,
  owner: string,
  repo: string,
  number: number,
  stepId: number,
) =>
  invoke<string>("get_pipeline_logs", {
    baseUrl,
    owner,
    repo,
    number,
    stepId,
  });
export const listRouters = async (traefikApiUrl: string) =>
  invoke<TraefikRouter[]>("list_routers", { traefikApiUrl });
export const listHarborRepositories = async (harborUrl: string) =>
  invoke<HarborArtifact[]>("list_repositories", { harborUrl });
export const queryPrometheus = async (prometheusUrl: string, query: string) =>
  invoke<PrometheusResult[]>("query_prometheus", { prometheusUrl, query });
export const queryLoki = async (lokiUrl: string, query: string, limit = 200) =>
  invoke<LokiLogLine[]>("query_loki", { lokiUrl, query, limit });

// Deploy tab
export const validateGithubPat = async () =>
  invoke<boolean>("validate_github_pat");
export const fetchOpsmonConfig = async () =>
  invoke<OpsmonConfig>("fetch_opsmon_config");
export const getCurrentTag = async (
  repo: string,
  valuesFile: string,
  tagPath: string,
) => invoke<CurrentTag>("get_current_tag", { repo, valuesFile, tagPath });
export const listHarborTags = async (repository: string) =>
  invoke<ImageTag[]>("list_harbor_tags", { repository });
export const getOpenDeployPr = async (
  repo: string,
  app: string,
  env: string,
) => invoke<OpenPr | null>("get_open_deploy_pr", { repo, app, env });
export const createDeployPr = async (
  repo: string,
  app: string,
  env: string,
  valuesFile: string,
  tagPath: string,
  newTag: string,
  currentTag: string,
  fileSha: string,
) =>
  invoke<CreatedPr>("create_deploy_pr", {
    repo,
    app,
    env,
    valuesFile,
    tagPath,
    newTag,
    currentTag,
    fileSha,
  });
export const getPrStatus = async (repo: string, prNumber: number) =>
  invoke<PrStatus>("get_pr_status", { repo, prNumber });
export const cancelDeployPr = async (repo: string, prNumber: number) =>
  invoke("cancel_deploy_pr", { repo, prNumber });

// Optimization tab
export const getResourceRecommendations = async (
  prometheusUrl: string,
  apps: AppOptimizeInput[],
) =>
  invoke<ResourceRecommendation[]>("get_resource_recommendations", {
    prometheusUrl,
    apps,
  });
export const getOpenOptimizationPr = async (
  repo: string,
  app: string,
  component?: string,
) =>
  invoke<OpenPr | null>("get_open_optimization_pr", { repo, app, component });
export const createOptimizationPr = async (
  repo: string,
  appName: string,
  componentLabel: string | undefined,
  valuesFile: string,
  resourcesPath: string,
  recommendation: ResourceRecommendation,
  customValues?: CustomResourceValues,
) =>
  invoke<CreatedPr>("create_optimization_pr", {
    repo,
    appName,
    componentLabel,
    valuesFile,
    resourcesPath,
    recommendation,
    customValues,
  });
export const closePr = async (repo: string, prNumber: number) =>
  invoke("cancel_deploy_pr", { repo, prNumber });

// Settings
export const updateGithubPat = async (newPat: string) =>
  invoke("update_github_pat", { newPat });
export const updatePreferences = async (
  refreshIntervalSecs: number,
  logTailLines: number,
  optimizationTierCUnlocked: boolean,
) =>
  invoke("update_preferences", {
    refreshIntervalSecs,
    logTailLines,
    optimizationTierCUnlocked,
  });
