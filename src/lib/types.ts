export type PodSummary = {
  name: string;
  namespace: string;
  status: string;
  restarts: number;
  cpu_request: string;
  mem_request: string;
  node: string;
};

export type NodeSummary = {
  name: string;
  role: string;
  status: string;
  version: string;
  cpu_capacity: string;
  mem_capacity: string;
  os_image: string;
};

export type LogLine = {
  timestamp: string;
  pod: string;
  namespace: string;
  message: string;
  level: string;
};

export type ArgoApp = {
  name: string;
  repo: string;
  sync_status: string;
  health_status: string;
  environment: string;
  last_sync_ago_secs: number;
};

export type DiffLine = {
  field: string;
  old_value: string;
  new_value: string;
};

export type ArgoDiff = {
  app_name: string;
  diffs: DiffLine[];
};

export type PipelineStep = {
  id: number;
  name: string;
  status: string;
};

export type Pipeline = {
  id: number;
  repo_id: number;
  number: number;
  repo: string;
  branch: string;
  commit_message: string;
  status: string;
  steps: PipelineStep[];
  duration_secs: number;
  created_ago_secs: number;
};

export type TraefikRouter = {
  name: string;
  rule: string;
  service: string;
  tls: boolean;
  cert_expiry_days: number | null;
  status: string;
};

export type HarborArtifact = {
  repository: string;
  tag: string;
  size_bytes: number;
  pushed_ago_secs: number;
  pushed_at: string;
  scan_status: string;
  cve_count: number;
};

export type Preferences = {
  refresh_interval_secs: number;
  default_namespace: string;
  log_tail_lines: number;
  optimization_tier_c_unlocked: boolean;
};

export type ConnectionConfig = {
  kubeconfig_path: string;
  argocd_url: string;
  woodpecker_url: string;
  harbor_url: string;
  traefik_api_url: string;
  prometheus_url: string;
  loki_url: string;
  preferences: Preferences;
};

export type PrometheusResult = {
  pod: string;
  value: number;
};

export type LokiLogLine = {
  timestamp: string;
  source: string;
  message: string;
  level: string;
};

export type EnvConfig = {
  name: string;
  argocd_app: string;
};

export type ResourcesPathConfig = {
  path: string;
  label: string;
};

export type OptimizationConfig = {
  observation_days?: number;
  cpu_request_percentile?: number;
  cpu_limit_percentile?: number;
  mem_request_percentile?: number;
  mem_limit_headroom_pct?: number;
  resources_path?: string;
  resources_paths?: ResourcesPathConfig[];
  values_file?: string;
  tier: "A" | "B" | "C";
  note?: string;
  namespace?: string;
};

export type DeployAppConfig = {
  name: string;
  display: string;
  repo: string;
  values_file?: string;
  image_tag_path?: string;
  harbor_repository?: string;
  environments?: EnvConfig[];
  optimization?: OptimizationConfig;
};

export type OpsmonConfig = {
  version: number;
  cluster: { name?: string; argocd_url?: string };
  apps: DeployAppConfig[];
};

export type CurrentTag = {
  tag: string;
  file_sha: string;
};

export type ImageTag = {
  tag: string;
  pushed_at: string;
};

export type OpenPr = {
  number: number;
  title: string;
  html_url: string;
  head_ref: string;
  created_at: string;
};

export type CreatedPr = {
  number: number;
  title: string;
  html_url: string;
  created_at: string;
  branch: string;
};

export type PrStatus = {
  state: string;
  merged: boolean;
  mergeable_state: string;
  merged_at?: string | null;
};

export type AppOptimizeInput = {
  name: string;
  namespace: string;
  tier: string;
  note?: string;
  observation_days: number;
  cpu_request_percentile: number;
  cpu_limit_percentile: number;
  mem_request_percentile: number;
  mem_limit_headroom_pct: number;
  values_file: string;
  resources_path: string;
  component_label?: string;
  repo: string;
};

export type CustomResourceValues = {
  cpu_request: string;
  cpu_limit: string;
  mem_request: string;
  mem_limit: string;
};

export type ResourceRecommendation = {
  app_name: string;
  component_label?: string;
  pod_pattern: string;
  namespace: string;
  tier: string;
  confidence: string;
  data_points: number;
  observation_days: number;
  note?: string;
  current_cpu_request: string;
  current_cpu_limit: string;
  current_mem_request: string;
  current_mem_limit: string;
  rec_cpu_request: string;
  rec_cpu_limit: string;
  rec_mem_request: string;
  rec_mem_limit: string;
  cpu_request_delta_pct: number;
  cpu_limit_delta_pct: number;
  mem_request_delta_pct: number;
  mem_limit_delta_pct: number;
  resources_path: string;
  values_file: string;
  yaml_block_before: string;
};
