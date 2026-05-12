<script lang="ts">
  import {
    closePr,
    createOptimizationPr,
    fetchOpsmonConfig,
    getConnectionConfig,
    getOpenOptimizationPr,
    getPrStatus,
    getResourceRecommendations,
  } from "../lib/api";
  import type {
    AppOptimizeInput,
    ConnectionConfig,
    CreatedPr,
    CustomResourceValues,
    DeployAppConfig,
    OpsmonConfig,
    OpenPr,
    PrStatus,
    ResourceRecommendation,
  } from "../lib/types";

  let { onprchange = (_: string | null) => {} }: { onprchange?: (msg: string | null) => void } = $props();

  let recommendations = $state<ResourceRecommendation[]>([]);
  let loading = $state(false);
  let error = $state("");
  let selectedWindow = $state<7 | 14 | 30>(7);

  let config = $state<OpsmonConfig | null>(null);
  let conn = $state<ConnectionConfig | null>(null);

  let selected = $state<ResourceRecommendation | null>(null);
  let openPr = $state<OpenPr | null>(null);
  let openPrLoading = $state(false);

  let customDraft = $state<CustomResourceValues | null>(null);
  let pendingConfirm = $state<{ rec: ResourceRecommendation; custom: CustomResourceValues | null } | null>(null);

  let createdPr = $state<CreatedPr | null>(null);
  let prStatus = $state<PrStatus | null>(null);
  let prPolling = $state<ReturnType<typeof setInterval> | null>(null);
  let prError = $state("");

  const tierCUnlocked = $derived(conn?.preferences.optimization_tier_c_unlocked ?? false);

  function buildInputs(apps: DeployAppConfig[]): AppOptimizeInput[] {
    const inputs: AppOptimizeInput[] = [];
    for (const app of apps) {
      const opt = app.optimization;
      if (!opt) continue;
      const ns = opt.namespace ?? app.name;
      const vf = opt.values_file ?? app.values_file ?? "";
      const base: Omit<AppOptimizeInput, "values_file" | "resources_path" | "component_label"> = {
        name: app.name,
        namespace: ns,
        tier: opt.tier,
        note: opt.note,
        observation_days: selectedWindow || (opt.observation_days ?? 7),
        cpu_request_percentile: opt.cpu_request_percentile ?? 50,
        cpu_limit_percentile: opt.cpu_limit_percentile ?? 99,
        mem_request_percentile: opt.mem_request_percentile ?? 95,
        mem_limit_headroom_pct: opt.mem_limit_headroom_pct ?? 20,
        repo: app.repo,
      };
      if (opt.resources_paths && opt.resources_paths.length > 0) {
        for (const rp of opt.resources_paths) {
          inputs.push({ ...base, values_file: vf, resources_path: rp.path, component_label: rp.label });
        }
      } else if (opt.resources_path) {
        inputs.push({ ...base, values_file: vf, resources_path: opt.resources_path });
      }
    }
    return inputs;
  }

  function statusFor(rec: ResourceRecommendation): "savings" | "review" | "viewonly" | "wellsized" {
    if (rec.tier === "C" && !tierCUnlocked) return "viewonly";
    if (rec.confidence === "REVIEW") return "review";
    const anySaving = [
      rec.cpu_request_delta_pct,
      rec.cpu_limit_delta_pct,
      rec.mem_request_delta_pct,
      rec.mem_limit_delta_pct,
    ].some((d) => d < -15);
    return anySaving ? "savings" : "wellsized";
  }

  function recKey(rec: ResourceRecommendation) {
    return rec.component_label ? `${rec.app_name}-${rec.component_label}` : rec.app_name;
  }

  function fmtDelta(pct: number): string {
    return `${pct > 0 ? "↑" : "↓"}${Math.abs(pct).toFixed(0)}%`;
  }

  function deltaClass(pct: number): string {
    return pct > 0 ? "delta-up" : "delta-down";
  }

  function yamlBlockAfter(rec: ResourceRecommendation, custom: CustomResourceValues | null): string {
    const cpuReq = custom?.cpu_request ?? rec.rec_cpu_request;
    const cpuLim = custom?.cpu_limit ?? rec.rec_cpu_limit;
    const memReq = custom?.mem_request ?? rec.rec_mem_request;
    const memLim = custom?.mem_limit ?? rec.rec_mem_limit;
    return `requests:\n  cpu: ${cpuReq}\n  memory: ${memReq}\nlimits:\n  cpu: ${cpuLim}\n  memory: ${memLim}`;
  }

  function appRepo(rec: ResourceRecommendation): string {
    return config?.apps.find((a) => a.name === rec.app_name)?.repo ?? "";
  }

  async function runScan() {
    if (!config || !conn) return;
    loading = true;
    error = "";
    selected = null;
    openPr = null;
    customDraft = null;
    pendingConfirm = null;
    stopPolling();
    createdPr = null;
    prStatus = null;
    prError = "";
    try {
      const inputs = buildInputs(config.apps);
      if (inputs.length === 0) {
        recommendations = [];
        error = "No apps with optimization block found in .opsmon.yaml";
        return;
      }
      recommendations = await getResourceRecommendations(conn.prometheus_url, inputs);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  async function selectRow(rec: ResourceRecommendation) {
    selected = rec;
    customDraft = null;
    pendingConfirm = null;
    createdPr = null;
    prStatus = null;
    prError = "";
    stopPolling();
    openPrLoading = true;
    openPr = null;
    try {
      openPr = await getOpenOptimizationPr(appRepo(rec), rec.app_name, rec.component_label);
    } catch {
      openPr = null;
    } finally {
      openPrLoading = false;
    }
  }

  function startPolling(repo: string, prNum: number) {
    stopPolling();
    prPolling = setInterval(async () => {
      try {
        prStatus = await getPrStatus(repo, prNum);
        if (prStatus.merged || prStatus.state === "closed") stopPolling();
      } catch {
        /* keep polling */
      }
    }, 5000);
  }

  function stopPolling() {
    if (prPolling !== null) {
      clearInterval(prPolling);
      prPolling = null;
    }
  }

  async function applyPr(rec: ResourceRecommendation, custom: CustomResourceValues | null) {
    prError = "";
    try {
      const pr = await createOptimizationPr(
        appRepo(rec),
        rec.app_name,
        rec.component_label,
        rec.values_file,
        rec.resources_path,
        rec,
        custom ?? undefined,
      );
      createdPr = pr;
      prStatus = null;
      openPr = { number: pr.number, title: pr.title, html_url: pr.html_url, head_ref: pr.branch, created_at: pr.created_at };
      startPolling(appRepo(rec), pr.number);
    } catch (e) {
      prError = e instanceof Error ? e.message : String(e);
    }
  }

  async function handleApply(rec: ResourceRecommendation, custom: CustomResourceValues | null = null) {
    if (rec.tier === "B") {
      pendingConfirm = { rec, custom };
      return;
    }
    await applyPr(rec, custom);
  }

  async function confirmTierB() {
    if (!pendingConfirm) return;
    const { rec, custom } = pendingConfirm;
    pendingConfirm = null;
    await applyPr(rec, custom);
  }

  async function handleCancel() {
    if (!createdPr || !selected) return;
    try {
      await closePr(appRepo(selected), createdPr.number);
      prStatus = null;
      createdPr = null;
      openPr = null;
      stopPolling();
    } catch (e) {
      prError = e instanceof Error ? e.message : String(e);
    }
  }

  $effect(() => {
    if (createdPr && prStatus && !prStatus.merged && prStatus.state !== "closed") {
      onprchange(`optimize PR #${createdPr.number} pending`);
    } else {
      onprchange(null);
    }
  });

  $effect(() => {
    const init = async () => {
      try {
        [config, conn] = await Promise.all([fetchOpsmonConfig(), getConnectionConfig()]);
      } catch (e) {
        error = e instanceof Error ? e.message : String(e);
        return;
      }
      await runScan();
    };
    init();
    return () => stopPolling();
  });
</script>

<div class="view">
  <div class="view-header">
    <span>◎ OPTIMIZE</span>
    <div class="header-actions">
      <button class="btn-ghost" onclick={runScan} disabled={loading}>⟳ rescan</button>
      <select class="window-select" bind:value={selectedWindow} onchange={runScan} disabled={loading}>
        <option value={7}>window: 7d</option>
        <option value={14}>window: 14d</option>
        <option value={30}>window: 30d</option>
      </select>
    </div>
  </div>

  <div class="view-body">
    {#if error}
      <div class="error">{error}</div>
    {/if}

    {#if loading}
      <div class="scanning">◌ scanning cluster…</div>
    {:else if recommendations.length === 0 && !error}
      <div class="muted-msg">No optimization data. Add an <code>optimization:</code> block to apps in .opsmon.yaml.</div>
    {:else}
      <table class="data-table">
        <thead>
          <tr>
            <th>APP</th>
            <th>TIER</th>
            <th>CPU req/lim</th>
            <th>MEM req/lim</th>
            <th>STATUS</th>
          </tr>
        </thead>
        <tbody>
          {#each recommendations as rec}
            {@const st = statusFor(rec)}
            <tr
              class:selected-row={selected && recKey(selected) === recKey(rec)}
              onclick={() => selectRow(rec)}
            >
              <td class="bright">{rec.app_name}{rec.component_label ? ` (${rec.component_label})` : ""}</td>
              <td>
                <span class="tier-badge tier-{rec.tier.toLowerCase()}">{rec.tier}</span>
              </td>
              <td class="mono">{rec.current_cpu_request}/{rec.current_cpu_limit}</td>
              <td class="mono">{rec.current_mem_request}/{rec.current_mem_limit}</td>
              <td>
                {#if st === "savings"}
                  <span class="tag tag-green">↓ savings available</span>
                {:else if st === "review"}
                  <span class="tag tag-amber">⚠ review</span>
                {:else if st === "viewonly"}
                  <span class="tag tag-dim">👁 view only</span>
                {:else}
                  <span class="tag tag-green">✓ well-sized</span>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>

      <div class="legend">
        STATUS LEGEND: &nbsp;
        <span class="tag tag-green">✓ well-sized</span> &nbsp;
        <span class="tag tag-green">↓ savings available</span> &nbsp;
        <span class="tag tag-amber">⚠ review</span> &nbsp;
        <span class="tag tag-dim">👁 view only (Tier C)</span>
      </div>
    {/if}

    <!-- ─── Detail panel ─── -->
    {#if selected}
      {@const rec = selected}
      {@const st = statusFor(rec)}
      <div class="detail-panel">
        <div class="detail-title">
          {rec.app_name}{rec.component_label ? ` — ${rec.component_label}` : ""} — Optimization Detail
        </div>
        <div class="detail-meta">
          Observation: {rec.observation_days} days · {rec.data_points.toLocaleString()} data points
          · Confidence: <span class="conf conf-{rec.confidence.toLowerCase()}">{rec.confidence}</span>
        </div>

        {#if rec.data_points < 288}
          <div class="advisory amber">⚠ Less than 1 day of data — recommendation unreliable</div>
        {:else if rec.data_points < 1008}
          <div class="advisory">Only {(rec.data_points / 288).toFixed(1)} days of data — wait for more before applying</div>
        {/if}

        {#if rec.confidence === "REVIEW"}
          <div class="advisory amber">
            {rec.note ?? "High variance workload — p99 limit may still be insufficient during peak. Verify against actual peak usage."}
          </div>
        {/if}

        <table class="data-table detail-table">
          <thead>
            <tr>
              <th></th>
              <th>CURRENT REQUEST</th>
              <th>CURRENT LIMIT</th>
              <th>REC REQUEST</th>
              <th>REC LIMIT</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td class="row-label">CPU</td>
              <td class="mono">{rec.current_cpu_request}</td>
              <td class="mono">{rec.current_cpu_limit}</td>
              <td class="mono">
                {customDraft ? customDraft.cpu_request : rec.rec_cpu_request}
                {#if !customDraft}
                  <span class={deltaClass(rec.cpu_request_delta_pct)}> {fmtDelta(rec.cpu_request_delta_pct)}</span>
                {/if}
              </td>
              <td class="mono">
                {customDraft ? customDraft.cpu_limit : rec.rec_cpu_limit}
                {#if !customDraft}
                  <span class={deltaClass(rec.cpu_limit_delta_pct)}> {fmtDelta(rec.cpu_limit_delta_pct)}</span>
                {/if}
              </td>
            </tr>
            <tr>
              <td class="row-label">Memory</td>
              <td class="mono">{rec.current_mem_request}</td>
              <td class="mono">{rec.current_mem_limit}</td>
              <td class="mono">
                {customDraft ? customDraft.mem_request : rec.rec_mem_request}
                {#if !customDraft}
                  <span class={deltaClass(rec.mem_request_delta_pct)}> {fmtDelta(rec.mem_request_delta_pct)}</span>
                {/if}
              </td>
              <td class="mono">
                {customDraft ? customDraft.mem_limit : rec.rec_mem_limit}
                {#if !customDraft}
                  <span class={deltaClass(rec.mem_limit_delta_pct)}> {fmtDelta(rec.mem_limit_delta_pct)}</span>
                {/if}
              </td>
            </tr>
          </tbody>
        </table>

        {#if [rec.cpu_request_delta_pct, rec.cpu_limit_delta_pct, rec.mem_request_delta_pct, rec.mem_limit_delta_pct].some((d) => d > 0)}
          <div class="advisory amber">↑ Current allocation is below observed usage</div>
        {/if}

        <!-- YAML diff (EC-O6) -->
        <div class="yaml-diff">
          <div class="yaml-label">Will update in <code>{rec.values_file}</code> at <code>{rec.resources_path}</code>:</div>
          <div class="yaml-cols">
            <div>
              <div class="yaml-head">Before</div>
              <pre class="yaml-block">{rec.yaml_block_before}</pre>
            </div>
            <div>
              <div class="yaml-head">After</div>
              <pre class="yaml-block">{yamlBlockAfter(rec, customDraft)}</pre>
            </div>
          </div>
        </div>

        {#if openPrLoading}
          <div class="muted-msg">◌ checking for open PRs…</div>
        {:else if openPr && !createdPr}
          <div class="open-pr-banner">
            Optimization PR pending — <a href={openPr.html_url} target="_blank">PR #{openPr.number} ↗</a>
          </div>
        {/if}

        {#if createdPr}
          <div class="created-pr">
            <span>PR <a href={createdPr.html_url} target="_blank">#{createdPr.number}</a> opened</span>
            {#if !prStatus}
              <span class="muted-msg"> · ◌ polling…</span>
            {:else if prStatus.merged}
              <span style="color: var(--green)"> · merged ✓</span>
            {:else if prStatus.state === "closed"}
              <span class="muted-msg"> · closed</span>
            {:else}
              <span class="muted-msg"> · {prStatus.mergeable_state}</span>
              <button class="btn-ghost btn-sm" onclick={handleCancel}>cancel PR</button>
            {/if}
          </div>
        {/if}

        {#if prError}
          <div class="error">{prError}</div>
        {/if}

        <!-- Customize panel -->
        {#if customDraft}
          <div class="customize-panel">
            <div class="detail-title">Customize — {rec.app_name}{rec.component_label ? ` (${rec.component_label})` : ""}</div>
            <div class="customize-grid">
              <label>CPU request <input class="input-sm" bind:value={customDraft.cpu_request} /></label>
              <label>CPU limit <input class="input-sm" bind:value={customDraft.cpu_limit} /></label>
              <label>Mem request <input class="input-sm" bind:value={customDraft.mem_request} /></label>
              <label>Mem limit <input class="input-sm" bind:value={customDraft.mem_limit} /></label>
            </div>
            <div class="action-row">
              <button class="btn-primary" onclick={() => handleApply(rec, customDraft)}>Apply custom values as PR</button>
              <button
                class="btn-ghost"
                onclick={() => {
                  customDraft = {
                    cpu_request: rec.rec_cpu_request,
                    cpu_limit: rec.rec_cpu_limit,
                    mem_request: rec.rec_mem_request,
                    mem_limit: rec.rec_mem_limit,
                  };
                }}
              >Reset to recommended</button>
              <button class="btn-ghost" onclick={() => (customDraft = null)}>Cancel</button>
            </div>
          </div>
        {/if}

        <!-- Tier B confirmation (EC-O4) — mandatory, no skip -->
        {#if pendingConfirm && pendingConfirm.rec === rec}
          <div class="confirm-dialog">
            <div class="confirm-title">⚠ This will modify {rec.app_name} resource limits.</div>
            <div class="confirm-body">
              Downtime here may impact cluster-level services.<br />
              Verify Confidence is HIGH before proceeding.
            </div>
            <div class="confirm-meta">
              Confidence: <span class="conf conf-{rec.confidence.toLowerCase()}">{rec.confidence}</span>
              &nbsp;·&nbsp; Observation: {rec.observation_days} days
            </div>
            <div class="action-row">
              <button class="btn-primary" onclick={confirmTierB}>I understand — create PR</button>
              <button class="btn-ghost" onclick={() => (pendingConfirm = null)}>Cancel</button>
            </div>
          </div>
        {/if}

        <!-- Main action row -->
        {#if !pendingConfirm && !customDraft}
          <div class="action-row">
            {#if st === "viewonly"}
              <span class="muted-msg">Enable Tier C in settings to create PRs for kube-system apps.</span>
            {:else if openPr && !createdPr}
              <!-- PR already open: block new Apply -->
            {:else if rec.data_points < 288}
              <button class="btn-primary" disabled title="Insufficient data — wait for more Prometheus data">Apply as PR</button>
            {:else}
              <button class="btn-primary" onclick={() => handleApply(rec)}>Apply as PR</button>
            {/if}
            <button
              class="btn-ghost"
              onclick={() => {
                customDraft = {
                  cpu_request: rec.rec_cpu_request,
                  cpu_limit: rec.rec_cpu_limit,
                  mem_request: rec.rec_mem_request,
                  mem_limit: rec.rec_mem_limit,
                };
              }}
            >Customize</button>
            <button class="btn-ghost" onclick={() => { selected = null; stopPolling(); }}>Dismiss</button>
          </div>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .header-actions {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .window-select {
    background: var(--bg3);
    border: 1px solid var(--border);
    color: var(--text);
    font-family: inherit;
    font-size: 11px;
    padding: 2px 6px;
    cursor: pointer;
  }
  .scanning {
    color: var(--muted);
    font-size: 11px;
    padding: 16px 0;
    animation: pulse 1s ease-in-out infinite;
  }
  @keyframes pulse {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.4; }
  }
  .muted-msg { color: var(--muted); font-size: 11px; }
  .bright { color: var(--bright); }
  .mono { font-family: inherit; }
  .legend {
    margin-top: 8px;
    font-size: 10px;
    color: var(--muted);
    letter-spacing: 0.5px;
  }
  .selected-row td { background: color-mix(in srgb, var(--text) 8%, transparent); }

  .tier-badge {
    font-size: 9px;
    padding: 1px 5px;
    border: 1px solid;
    letter-spacing: 1px;
    text-transform: uppercase;
  }
  .tier-a { color: var(--green); border-color: var(--green); }
  .tier-b { color: var(--accent); border-color: var(--accent); }
  .tier-c { color: var(--dim); border-color: var(--dim); }

  .delta-down { color: var(--green); }
  .delta-up   { color: var(--accent); }

  .conf { font-weight: 500; }
  .conf-high   { color: var(--green); }
  .conf-medium { color: var(--text); }
  .conf-low    { color: var(--accent); }
  .conf-review { color: var(--accent); }

  .detail-panel {
    margin-top: 20px;
    border: 1px solid var(--border);
    padding: 14px 16px;
    background: var(--bg2);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .detail-title {
    color: var(--bright);
    font-size: 12px;
    font-weight: 500;
    border-bottom: 1px solid var(--border);
    padding-bottom: 6px;
    margin-bottom: 2px;
  }
  .detail-meta { font-size: 11px; color: var(--muted); }
  .row-label { color: var(--muted); font-size: 10px; letter-spacing: 1px; text-transform: uppercase; width: 60px; }

  .advisory {
    font-size: 11px;
    color: var(--muted);
    border-left: 2px solid var(--border);
    padding: 4px 8px;
  }
  .advisory.amber {
    color: var(--accent);
    border-left-color: var(--accent);
  }

  .yaml-diff { font-size: 11px; }
  .yaml-label { color: var(--muted); margin-bottom: 6px; }
  .yaml-label code { color: var(--text); }
  .yaml-cols { display: flex; gap: 24px; flex-wrap: wrap; }
  .yaml-head { font-size: 9px; color: var(--dim); letter-spacing: 1px; text-transform: uppercase; margin-bottom: 4px; }
  .yaml-block {
    background: var(--bg3);
    border: 1px solid var(--border);
    padding: 8px 10px;
    font-size: 10px;
    color: var(--text);
    margin: 0;
    min-width: 220px;
    line-height: 1.6;
  }

  .open-pr-banner {
    font-size: 11px;
    color: var(--accent);
    border: 1px solid var(--accent);
    padding: 6px 10px;
  }
  .open-pr-banner a { color: var(--accent); }
  .created-pr {
    font-size: 11px;
    color: var(--text);
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .created-pr a { color: var(--accent); }

  .action-row {
    display: flex;
    gap: 8px;
    align-items: center;
    flex-wrap: wrap;
  }
  .btn-primary {
    background: var(--bg3);
    border: 1px solid var(--accent);
    color: var(--accent);
    font-family: inherit;
    font-size: 11px;
    padding: 4px 12px;
    cursor: pointer;
  }
  .btn-primary:hover { background: color-mix(in srgb, var(--accent) 12%, transparent); }
  .btn-primary:disabled { opacity: 0.4; cursor: not-allowed; }
  .btn-ghost {
    background: none;
    border: 1px solid var(--border);
    color: var(--muted);
    font-family: inherit;
    font-size: 11px;
    padding: 4px 10px;
    cursor: pointer;
  }
  .btn-ghost:hover { color: var(--text); border-color: var(--text); }
  .btn-ghost:disabled { opacity: 0.4; cursor: not-allowed; }
  .btn-sm { padding: 2px 8px; font-size: 10px; }

  .customize-panel {
    border: 1px solid var(--border);
    padding: 12px;
    background: var(--bg3);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .customize-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
    font-size: 11px;
    color: var(--text);
  }
  .customize-grid label { display: flex; flex-direction: column; gap: 3px; }
  .input-sm {
    background: var(--bg);
    border: 1px solid var(--border);
    color: var(--text);
    font-family: inherit;
    font-size: 11px;
    padding: 3px 6px;
    width: 120px;
  }

  .confirm-dialog {
    border: 1px solid var(--accent);
    padding: 12px;
    background: var(--bg3);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .confirm-title { color: var(--accent); font-size: 12px; font-weight: 500; }
  .confirm-body  { font-size: 11px; color: var(--text); line-height: 1.5; }
  .confirm-meta  { font-size: 11px; color: var(--muted); }
</style>
