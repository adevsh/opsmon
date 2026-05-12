# opsmon

A native desktop dashboard for managing a self-hosted k3s Kubernetes cluster.
Built with Tauri 2, Svelte 5, and Rust — no browser, no cloud, no telemetry.

```
◈ OPSMON  │  vps → infrastructure-k3s  │  vps-infrastructure-k3s         23:41:07 ▮
┌──────────┬────────────────────────────────────────────────────────────────────────┐
│ Cluster  │  ◎ OPTIMIZE                              [⟳ rescan]  [window: 7d ▾]   │
│  ⬡ Pods  │  ──────────────────────────────────────────────────────────────────    │
│  ◻ Nodes │  APP              TIER   CPU req/lim      MEM req/lim    STATUS        │
│ GitOps   │  website          A      100m/500m        128Mi/256Mi    ↓ savings     │
│  ⟳ ArgoCD│  argocd           B      200m/500m        256Mi/512Mi    ✓ well-sized  │
│  ⏵ Pipes │  traefik          B      100m/300m        64Mi/128Mi     ⚠ review      │
│  ⇡ Deploy│  harbor-core      B      200m/1000m       512Mi/1Gi      ↓ savings     │
│ Infra    │  cert-manager     B      100m/500m        128Mi/256Mi    ↓ savings     │
│  ⇄ Ingres│                                                                        │
│  ⊟ Reg   │  STATUS LEGEND:  ✓ well-sized  ↓ savings available  ⚠ review          │
│ Observe  └────────────────────────────────────────────────────────────────────────┘
│  ≡ Logs  ● cluster healthy  │  12 pods  │  1 node
│  ⌇ Metric
│  ◎ Optimi
│ System
│  ⚙ Sett
└──────────
```

## What it does

| Tab | Purpose |
|-----|---------|
| **Pods** | Live pod table with status dots, restart counts, CPU/memory requests. Click any row to tail logs inline. |
| **Nodes** | Node list with role, k8s version, CPU/memory capacity. |
| **ArgoCD** | App sync + health status, live diffs, one-click sync. Auto-refreshes every 30 s. |
| **Pipelines** | Woodpecker CI pipeline list with animated per-step icons (`✓` / `◌` / `✗`). Live log tailing. |
| **Deploy** | GitOps deploy workflow — selects an app + environment, lists Harbor image tags, opens a PR against the Helm values file. State machine: IDLE → PENDING → IN_PROGRESS → DONE / UNHEALTHY. Surfaces Woodpecker and ArgoCD timeouts. Rollback is a new PR pointing at the captured pre-deploy tag. |
| **Ingress** | Traefik router table with TLS cert expiry, colour-coded by days remaining. Auto-refreshes. |
| **Registry** | Harbor image list with push time, size, and CVE counts coloured green / amber / red. Auto-refreshes. |
| **Logs** | Loki or direct pod-log streaming. Namespace dropdown, level filter, auto-scroll. |
| **Metrics** | Prometheus: per-pod CPU (amber bars) and memory (blue bars), disk %, network in/out (formatted as KB/s or MB/s). |
| **Optimize** | Resource right-sizing using Prometheus `quantile_over_time`. Tiers apps A / B / C by risk. Computes p50/p99 CPU and p95/max memory recommendations, shows confidence (HIGH / MEDIUM / LOW / REVIEW), and opens GitOps PRs to patch `resources:` blocks in Helm values files. |
| **Settings** | GitHub PAT refresh, preference toggles (Tier C unlock, refresh interval, log tail lines). |

---

## Stack

```
Frontend          Backend (native)         External APIs
──────────        ────────────────         ──────────────────────────────
Svelte 5          Rust (stable ≥ 1.77)     Kubernetes API     (kube-rs)
Tailwind v4       Tauri 2                  ArgoCD REST API
TypeScript        tokio                    Woodpecker REST API
Vite 7            kube-rs 0.91             Harbor REST API
                  reqwest 0.12             Traefik API
                  serde_yaml               Prometheus /api/v1/query
                  tauri-plugin-keychain    Loki /loki/api/v1/query_range
                                           GitHub Contents API
```

All secrets live in the macOS Keychain — nothing sensitive is written to disk.

---

## Prerequisites

| Tool | Min version | Install |
|------|-------------|---------|
| Rust | stable 1.77+ | `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh` |
| Bun | 1.3+ | `curl -fsSL https://bun.sh/install \| bash` |
| Tauri CLI | 2.x | `cargo install tauri-cli@^2 --locked` |
| Xcode CLT | latest | `xcode-select --install` |

Your cluster also needs:

- k3s (or k8s ≥ 1.29) with a reachable kubeconfig
- ArgoCD (GitOps controller)
- Woodpecker CI (pipelines matched by branch name)
- Harbor (container registry)
- Traefik ingress controller with `/api` exposed
- Prometheus + cAdvisor / kube-state-metrics
- Loki (optional — falls back to direct pod logs)

---

## Quick start

```bash
# 1. Clone and install JS dependencies
git clone <repo-url>
cd opsmon
make install

# 2. Scaffold the local config files
make config-init
#  → edit ~/.config/opsmon/bootstrap.toml  — set github_repo = "yourorg/infra"
#  → edit ~/.config/opsmon/config.toml     — fill in each service URL

# 3. Store secrets in the macOS Keychain
make keychain
#  → prompts for GitHub PAT, ArgoCD token, Woodpecker token, Harbor credentials

# 4. Verify all secrets are present
make keychain-verify

# 5. Launch the app
make dev
```

---

## Configuration

### `~/.config/opsmon/bootstrap.toml`

Minimal local file — tells the app where the infra repo lives. Everything else is fetched from GitHub.

```toml
github_repo = "yourorg/infra"   # owner/repo format
# GitHub PAT stored in Keychain under "opsmon.github_pat"
```

### `~/.config/opsmon/config.toml`

Service URLs and preferences. No secrets here.

```toml
kubeconfig_path = "~/.kube/config"

argocd_url      = "https://argocd.example.com"
woodpecker_url  = "https://ci.example.com"
harbor_url      = "https://harbor.example.com"
traefik_api_url = "http://traefik.kube-system.svc:8080/api"
prometheus_url  = "http://prometheus.monitoring.svc:9090"
loki_url        = "http://loki-stack.monitoring.svc:3100"

[preferences]
refresh_interval_secs        = 30
default_namespace            = "all"
log_tail_lines               = 200
optimization_tier_c_unlocked = false   # set true to allow PRs for kube-system
```

### `.opsmon.yaml` (committed to your infra repo)

App definitions used by the Deploy and Optimize tabs. Fetched from GitHub on every startup — no local copy.

```yaml
version: 1

cluster:
  name: prod-cluster
  argocd_url: https://argocd.example.com

apps:
  # App that appears in both Deploy and Optimize tabs
  - name: website
    display: "Main Website"
    repo: yourorg/infra
    values_file: apps/website/values.yaml
    image_tag_path: image.tag
    harbor_repository: library/website
    environments:
      - name: prod
        argocd_app: website
    optimization:
      observation_days: 7
      resources_path: resources   # dot-notation path in values_file
      tier: A                     # A = normal, B = confirm required, C = view-only

  # Optimize-only app (system component)
  - name: argocd
    display: "ArgoCD"
    repo: yourorg/infra
    optimization:
      observation_days: 14
      resources_path: server.resources
      tier: B
      note: "verify against reconcile-spike windows before applying"

  # Multi-component app (each component gets its own PR)
  - name: harbor
    display: "Harbor Registry"
    repo: yourorg/infra
    optimization:
      tier: B
      resources_paths:
        - path: core.resources
          label: "Core"
        - path: registry.resources
          label: "Registry"
```

### Keychain secrets

All stored under the service name `opsmon`:

| Key | What it is | Source |
|-----|------------|--------|
| `opsmon.github_pat` | GitHub PAT (`repo` scope) | GitHub → Settings → Developer Settings → PATs |
| `opsmon.argocd_token` | ArgoCD API token | ArgoCD → Settings → Accounts |
| `opsmon.woodpecker_token` | Woodpecker API token | Woodpecker → User Settings → API Token |
| `opsmon.harbor_username` | Harbor robot account name | Harbor → Robot Accounts |
| `opsmon.harbor_password` | Harbor robot account secret | Harbor → Robot Accounts |

Use `make keychain` to store all at once, or set individually:

```bash
security add-generic-password -U -s opsmon -a opsmon.github_pat -w "ghp_..."
```

---

## Makefile reference

```
make setup           Install full toolchain: Rust stable + Bun + Tauri CLI + JS deps
make install         Install JS deps only (run after git pull)

make dev             Launch full app (Tauri window + Vite hot reload)
make dev-ui          Frontend only in a browser (no native window — fast UI iteration)

make check           Type-check: svelte-check + cargo check (no build output)
make lint            clippy with -D warnings + svelte-check
make fmt             Format Rust source with rustfmt
make fmt-check       Dry-run format check (safe for CI)

make build           Release build for the host platform (→ src-tauri/target/release/bundle/)
make dmg             Build macOS .dmg installer

make keychain        Interactive: store all secrets in the macOS Keychain
make keychain-verify Show which secrets are present / missing
make config-init     Scaffold ~/.config/opsmon/ template files (no overwrite)

make version         Print the git-derived version string
make tag VERSION=…   Create and push a signed git tag (e.g. make tag VERSION=v0.2.0)

make clean           Remove Rust target + Vite dist
make clean-config    Remove ~/.config/opsmon/ — does NOT touch the Keychain
```

---

## Project layout

```
opsmon/
├── src/                         Svelte 5 frontend
│   ├── App.svelte               Shell: sidebar nav, titlebar, statusbar, view routing
│   ├── app.css                  Warm phosphor theme — CSS custom properties, global classes
│   ├── lib/
│   │   ├── api.ts               All invoke() wrappers, one per Tauri command
│   │   └── types.ts             TypeScript types mirroring Rust structs
│   └── views/
│       ├── Pods.svelte          Pod table with coloured status dots + inline log drawer
│       ├── Nodes.svelte         Node list with capacity
│       ├── ArgoCD.svelte        Sync status, health, diff, one-click sync
│       ├── Pipelines.svelte     Pipeline list with animated step-icon chain
│       ├── Deploy.svelte        Full state machine (IDLE→PENDING→IN_PROGRESS→DONE/UNHEALTHY)
│       ├── Ingress.svelte       Traefik router table with TLS cert coloring
│       ├── Registry.svelte      Harbor image list with CVE count coloring
│       ├── Logs.svelte          Loki / pod log streaming with namespace dropdown
│       ├── Metrics.svelte       Prometheus metrics: CPU/memory bars, disk, network
│       ├── Optimize.svelte      Right-sizing: Prometheus → recommendations → GitOps PRs
│       └── Settings.svelte      PAT update, preferences, connection info
│
├── src-tauri/                   Rust / Tauri native backend
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   └── src/
│       ├── lib.rs               Plugin init, Tauri command registry
│       └── commands/
│           ├── github.rs        Shared GitHub API primitives (auth, file r/w, PRs, YAML)
│           ├── config.rs        Config read/write, PAT update, preference persistence
│           ├── k8s.rs           Kubernetes: pods, nodes, logs  (kube-rs)
│           ├── argocd.rs        ArgoCD REST: list apps, diff, sync
│           ├── woodpecker.rs    Woodpecker REST: pipeline list, step logs
│           ├── harbor.rs        Harbor REST: repositories, artifact tags
│           ├── traefik.rs       Traefik API: router list, TLS cert expiry
│           ├── metrics.rs       Prometheus instant queries, Loki queries
│           ├── deploy.rs        GitOps deploy: Helm tag bump → PR → poll ArgoCD
│           └── optimize.rs      Right-sizing: Prometheus queries → recommendations → PR
│
├── Makefile
├── package.json
├── vite.config.ts
├── svelte.config.js
└── tsconfig.json
```

---

## Design system

The UI uses a **warm phosphor** palette — amber text on near-black brown, inspired by vintage CRT monitors. All colors are CSS custom properties defined in `src/app.css`. Hardcoded hex values in component files are a build DoD violation.

```css
--bg:     #1a1208   /* main background */
--bg2:    #221a0e   /* sidebar, panels, titlebar */
--bg3:    #2a2010   /* inputs, stat boxes, drawers */
--text:   #e8a84a   /* body text */
--muted:  #9e6e2a   /* secondary labels, timestamps */
--bright: #ffd080   /* primary values, pod names, titles */
--accent: #ff9820   /* actions, warnings, amber tags */
--green:  #b8c84a   /* healthy / passing — not pure #00ff00 */
--red:    #e8603a   /* errors only — used sparingly */
--blue:   #7ab8d8   /* memory bars, TLS indicators */
```

---

## Deploy state machine

A deploy is **Done** only when ArgoCD reports `Synced AND Healthy`. Rollback opens a new PR — it is not a separate code path.

```
IDLE ──[Deploy]──► PENDING ──[PR merged]──► IN_PROGRESS
                      │                          │
                  [Cancel]                  Woodpecker polls by branch
                      │                    ArgoCD polls after pipeline green
                      ▼                          │
                    IDLE            ┌────[Synced + Healthy]────► DONE
                                    │
                                    └────[Synced + Degraded > 5 min]──► UNHEALTHY
                                                                            │
                                                                    [Rollback to prev tag]
                                                                            │
                                                                          PENDING
```

Edge cases implemented: EC-D1 (concurrent PR guard), EC-D2 (2 h pending warning), EC-D3 (Woodpecker 10-min timeout), EC-D4 (ArgoCD 5-min sync timeout), EC-D5 (unhealthy + rollback), EC-D6 (out-of-band file edit detection), EC-D7 (PAT expired banner), EC-D8 (state restoration on restart).

## Optimization flow

```
Tab open
  └── fetch .opsmon.yaml from infra repo (GitHub API)
  └── for each app with an optimization: block:
        ├── read current resources: block from values_file (GitHub API)
        └── fire 4 Prometheus instant queries in parallel:
              quantile_over_time(cpu_request_percentile / 100, rate(cpu)[window])  → CPU request
              quantile_over_time(cpu_limit_percentile  / 100, rate(cpu)[window])  → CPU limit
              quantile_over_time(mem_request_percentile / 100, mem_working_set[window]) → mem request
              max_over_time(mem_working_set[window]) × (1 + headroom_pct / 100)    → mem limit

Post-process per app:
  aggregate:  MAX across pods (worst-case sizing for replicated deployments)
  round up:   CPU to nearest 5 m,  memory to nearest 4 Mi
  confidence: HIGH (> 2016 data points, low variance)
              MEDIUM (> 1008 data points or low variance)
              LOW    (< 1008 data points)
              REVIEW (p99 / p50 CPU ratio > 3.0 — bursty workload)

Apply:
  tier A → PR with no extra confirmation
  tier B → mandatory inline confirmation dialog (no "don't show again")
  tier C → view-only unless optimization_tier_c_unlocked = true

Each PR:
  - re-fetches values_file (freshness guard)
  - patches resources: block at dot-notation resources_path
  - branch: optimize/{app}-resources-{unix_timestamp}
  - PR body includes: observation window, confidence, before/after table
  - multi-component apps → separate PR per component (never bundled)
```

Edge cases implemented: EC-O1 (insufficient data), EC-O2 (high variance → REVIEW), EC-O3 (increase recommendations shown in amber), EC-O4 (Tier B confirmation mandatory), EC-O5 (multi-component separate PRs), EC-O6 (live YAML diff preview, resources_path not found → block PR).

---

## License

Private — all rights reserved.
