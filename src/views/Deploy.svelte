<script lang="ts">
  import {
    cancelDeployPr,
    createDeployPr,
    fetchOpsmonConfig,
    getConnectionConfig,
    getCurrentTag,
    getOpenDeployPr,
    getPrStatus,
    listArgoApps,
    listHarborTags,
    listPipelines,
    validateGithubPat,
  } from "../lib/api";
  import type {
    ArgoApp,
    CreatedPr,
    CurrentTag,
    DeployAppConfig,
    ImageTag,
    OpenPr,
    Pipeline,
    PrStatus,
  } from "../lib/types";

  type Stage = "idle" | "pending" | "in_progress" | "done" | "unhealthy" | "error";

  let { onprchange = (_: string | null) => {} }: { onprchange?: (msg: string | null) => void } = $props();

  // Data
  let apps = $state<DeployAppConfig[]>([]);
  let selectedAppName = $state("");
  let selectedEnv = $state("prod");
  let selectedTag = $state("");
  let tags = $state<ImageTag[]>([]);
  let current = $state<CurrentTag | null>(null);
  let openPr = $state<OpenPr | null>(null);
  let createdPr = $state<CreatedPr | null>(null);
  let prStatus = $state<PrStatus | null>(null);
  let pipeline = $state<Pipeline | null>(null);
  let argoApp = $state<ArgoApp | null>(null);
  let patValid = $state<boolean | null>(null);

  // UI
  let loading = $state(false);
  let error = $state("");
  let stage = $state<Stage>("idle");
  let argocdUrl = $state("");
  let woodpeckerUrl = $state("");

  // Timing (EC-D2/D3/D4/D5)
  let previousTag = $state<string | null>(null);
  let mergedAt = $state<number | null>(null);
  let argoSyncStartedAt = $state<number | null>(null);

  // Derived
  const selectedApp = $derived(apps.find((a) => a.name === selectedAppName) ?? null);
  const valuesFile = $derived(selectedApp?.values_file ?? "");
  const tagPath = $derived(selectedApp?.image_tag_path ?? "");
  const harborRepo = $derived(selectedApp?.harbor_repository ?? "");
  const appEnv = $derived(selectedApp?.environments?.find((e) => e.name === selectedEnv) ?? null);
  const activePr = $derived(openPr ?? createdPr);
  const activePrBranch = $derived(
    activePr ? ("head_ref" in activePr ? activePr.head_ref : activePr.branch) : ""
  );
  const canDeploy = $derived(
    !!selectedApp && !!valuesFile && !!tagPath && !!selectedTag && !!current &&
    current.tag !== selectedTag && patValid === true && !openPr && stage === "idle"
  );
  const pendingHours = $derived(
    activePr ? (Date.now() - new Date(activePr.created_at).getTime()) / 3_600_000 : 0
  );
  const woodpeckerTimedOut = $derived(
    stage === "in_progress" && !pipeline && mergedAt !== null &&
    Date.now() - mergedAt > 10 * 60 * 1000
  );
  const argoTimedOut = $derived(
    stage === "in_progress" && pipeline?.status === "success" &&
    argoSyncStartedAt !== null && !argoApp &&
    Date.now() - argoSyncStartedAt > 5 * 60 * 1000
  );

  // Statusbar sync
  $effect(() => {
    if ((stage === "pending" || stage === "in_progress") && activePr) {
      onprchange(stage === "pending"
        ? `deploy PR #${activePr.number} pending`
        : "deploy in progress");
    } else {
      onprchange(null);
    }
  });

  const refreshAppData = async () => {
    if (!selectedApp || !valuesFile || !tagPath) return;
    const [tagInfo, tagList, open] = await Promise.all([
      getCurrentTag(selectedApp.repo, valuesFile, tagPath),
      harborRepo ? listHarborTags(harborRepo) : Promise.resolve([]),
      getOpenDeployPr(selectedApp.repo, selectedApp.name, selectedEnv),
    ]);
    current = tagInfo;
    tags = tagList;
    openPr = open;
    if (!selectedTag && tagList.length > 0) selectedTag = tagList[0].tag;
  };

  const refreshProgress = async () => {
    if (!selectedApp || !activePr) return;

    // PENDING: poll PR until merged
    if (stage === "idle" || stage === "pending") {
      if (!activePr) return;
      stage = "pending";
      prStatus = await getPrStatus(selectedApp.repo, activePr.number);
      if (prStatus.merged) {
        mergedAt = Date.now();
        pipeline = null;
        argoApp = null;
        argoSyncStartedAt = null;
        stage = "in_progress";
      }
      return;
    }

    if (stage !== "in_progress") return;

    // EC-D3: poll Woodpecker by branch name
    if (woodpeckerUrl) {
      const pipelines = await listPipelines(woodpeckerUrl, 20);
      pipeline = pipelines.find((p) => p.branch === activePrBranch) ?? null;
      if (pipeline?.status === "success" && argoSyncStartedAt === null) {
        argoSyncStartedAt = Date.now();
      }
    }

    // EC-D4: poll ArgoCD once Woodpecker is green or 2 min after merge
    const shouldCheckArgo = pipeline?.status === "success" ||
      (mergedAt !== null && Date.now() - mergedAt > 2 * 60 * 1000);
    if (shouldCheckArgo && appEnv) {
      const argoApps = await listArgoApps(argocdUrl);
      argoApp = argoApps.find((a) => a.name === appEnv.argocd_app) ?? null;
      if (argoApp?.sync_status === "Synced") {
        if (argoApp.health_status === "Healthy") {
          stage = "done";
        } else if (
          argoApp.health_status === "Degraded" &&
          argoSyncStartedAt !== null &&
          Date.now() - argoSyncStartedAt > 5 * 60 * 1000
        ) {
          stage = "unhealthy"; // EC-D5
        }
      }
    }
  };

  const bootstrap = async () => {
    loading = true;
    try {
      const [isValid, opsmon, conn] = await Promise.all([
        validateGithubPat(),
        fetchOpsmonConfig(),
        getConnectionConfig(),
      ]);
      patValid = isValid;
      apps = opsmon.apps;
      argocdUrl = opsmon.cluster.argocd_url ?? conn.argocd_url;
      woodpeckerUrl = conn.woodpecker_url;
      if (!selectedAppName && apps.length > 0) selectedAppName = apps[0].name;
      await refreshAppData();
      // EC-D8: restore state from external APIs on startup
      if (openPr) {
        stage = "pending";
        if (selectedApp) {
          prStatus = await getPrStatus(selectedApp.repo, openPr.number);
          if (prStatus.merged) {
            mergedAt = prStatus.merged_at ? new Date(prStatus.merged_at).getTime() : Date.now();
            stage = "in_progress";
          }
        }
      }
      error = "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  };

  const onDeploy = async () => {
    if (!selectedApp || !current || !canDeploy) return;
    loading = true;
    error = "";
    try {
      previousTag = current.tag; // EC-D5: capture pre-deploy tag for rollback
      createdPr = await createDeployPr(
        selectedApp.repo, selectedApp.name, selectedEnv,
        valuesFile, tagPath, selectedTag, current.tag, current.file_sha,
      );
      openPr = null;
      mergedAt = null;
      pipeline = null;
      argoApp = null;
      argoSyncStartedAt = null;
      stage = "pending";
      await refreshAppData();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
      stage = "error";
    } finally {
      loading = false;
    }
  };

  const onCancel = async () => {
    const pr = activePr;
    if (!selectedApp || !pr) return;
    loading = true;
    try {
      await cancelDeployPr(selectedApp.repo, pr.number);
      openPr = null;
      createdPr = null;
      prStatus = null;
      pipeline = null;
      argoApp = null;
      mergedAt = null;
      stage = "idle";
      await refreshAppData();
      error = "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  };

  const onRollback = async () => {
    if (!previousTag) return;
    selectedTag = previousTag;
    stage = "idle"; // allow canDeploy to pass
    await onDeploy();
  };

  const resetToIdle = async () => {
    stage = "idle";
    createdPr = null;
    openPr = null;
    prStatus = null;
    pipeline = null;
    argoApp = null;
    mergedAt = null;
    await refreshAppData();
  };

  $effect(() => {
    bootstrap();
    const timer = setInterval(refreshProgress, 5000);
    return () => clearInterval(timer);
  });
</script>

<div class="view">
  <div class="view-header">
    <span>⇡ DEPLOY</span>
    {#if patValid === false}
      <span class="pat-expired">⚠ GitHub PAT expired — update in Settings</span>
    {/if}
  </div>
  <div class="view-body">
    {#if error}
      <div class="error">{error}</div>
    {/if}

    <!-- ─── IDLE / ERROR: app + tag selector ─── -->
    {#if stage === "idle" || stage === "error"}
      {#if loading}
        <div class="stage-waiting">◌ loading…</div>
      {:else}
        <div class="form-grid">
          <select class="search" bind:value={selectedAppName} onchange={refreshAppData}>
            {#each apps as app}
              <option value={app.name}>{app.display || app.name}</option>
            {/each}
          </select>
          <select class="search" bind:value={selectedEnv} onchange={refreshAppData}>
            {#each selectedApp?.environments ?? [{ name: "prod", argocd_app: selectedApp?.name ?? "" }] as env}
              <option value={env.name}>{env.name}</option>
            {/each}
          </select>
          <select class="search" bind:value={selectedTag}>
            {#each tags as t}
              <option value={t.tag}>{t.tag}</option>
            {/each}
          </select>
          <button class="action-btn" onclick={onDeploy} disabled={!canDeploy}>Deploy</button>
          <button class="action-btn" onclick={bootstrap}>Refresh</button>
        </div>

        <div class="stat-grid">
          <div class="stat-box">
            <span class="stat-label">Current Tag</span>
            <span class="stat-value">{current?.tag || "-"}</span>
          </div>
          <div class="stat-box">
            <span class="stat-label">Target Tag</span>
            <span class="stat-value">{selectedTag || "-"}</span>
          </div>
          <div class="stat-box">
            <span class="stat-label">Environment</span>
            <span class="stat-value">{selectedEnv}</span>
          </div>
          <div class="stat-box">
            <span class="stat-label">PAT</span>
            <span class="stat-value" style="font-size:14px">
              {patValid === null ? "◌" : patValid ? "✓" : "✗"}
            </span>
          </div>
        </div>

        {#if current && selectedTag && current.tag !== selectedTag}
          <div class="diff-line">{current.tag} → {selectedTag}</div>
        {/if}
      {/if}
    {/if}

    <!-- ─── PENDING: PR open, awaiting review ─── -->
    {#if stage === "pending"}
      <div class="stage-panel stage-pending">
        <div class="stage-title">⏳ Deploy pending review</div>
        {#if activePr}
          <div class="stage-body">
            PR <a href={activePr.html_url} target="_blank">#{activePr.number}</a>
            — {activePr.title}
          </div>
        {/if}
        {#if pendingHours > 2}
          <div class="warn-amber">
            ⚠ Pending for {pendingHours.toFixed(1)} hours — needs review
          </div>
        {/if}
        <div class="action-row">
          <button class="action-btn" onclick={onCancel} disabled={loading}>Cancel PR</button>
        </div>
      </div>
    {/if}

    <!-- ─── IN_PROGRESS: CI + ArgoCD ─── -->
    {#if stage === "in_progress"}
      <div class="stage-panel stage-progress">
        <div class="stage-title">⟳ Deploy in progress</div>

        <div class="stage-section-label">CI Pipeline (Woodpecker)</div>
        {#if !pipeline}
          {#if woodpeckerTimedOut}
            <div class="warn-amber">
              ⚠ Pipeline not triggered — check Woodpecker
            </div>
          {:else}
            <div class="stage-waiting">◌ waiting for pipeline on branch {activePrBranch}…</div>
          {/if}
        {:else}
          <div class="step-chain">
            {#each pipeline.steps as step, i}
              <span class="step step-{step.status.toLowerCase()}">
                {#if step.status === "success"}✓
                {:else if step.status === "running" || step.status === "started"}<span class="pulse-inline">◌</span>
                {:else if step.status === "failure" || step.status === "failed"}✗
                {:else}○{/if}
                {step.name}
              </span>
              {#if i < pipeline.steps.length - 1}<span class="step-sep">→</span>{/if}
            {/each}
          </div>
          <div class="stage-body" style="color: var(--muted)">
            status: {pipeline.status}
          </div>
        {/if}

        <div class="stage-section-label">ArgoCD sync</div>
        {#if !argoApp}
          {#if argoTimedOut}
            <div class="warn-amber">⚠ ArgoCD not syncing — check ArgoCD for errors</div>
          {:else}
            <div class="stage-waiting">◌ waiting for ArgoCD sync…</div>
          {/if}
        {:else}
          <div class="stage-body">
            {argoApp.name} — sync: {argoApp.sync_status} · health: {argoApp.health_status}
          </div>
        {/if}

        <div class="action-row">
          <button class="action-btn" onclick={onCancel} disabled={loading}>Cancel</button>
        </div>
      </div>
    {/if}

    <!-- ─── DONE ─── -->
    {#if stage === "done"}
      <div class="stage-panel stage-done">
        <div class="stage-title">✓ Deployment complete</div>
        <div class="stage-body">
          {selectedApp?.name} → {selectedTag} is Synced + Healthy in {selectedEnv}
        </div>
        <div class="action-row">
          <button class="action-btn" onclick={resetToIdle}>New deploy</button>
        </div>
      </div>
    {/if}

    <!-- ─── UNHEALTHY (EC-D5) ─── -->
    {#if stage === "unhealthy"}
      <div class="stage-panel stage-unhealthy">
        <div class="stage-title">✗ Deployed but unhealthy</div>
        <div class="stage-body">
          Pods may be crash-looping. ArgoCD shows Synced but Degraded.
        </div>
        {#if previousTag}
          <div class="action-row">
            <button class="action-btn action-rollback" onclick={onRollback} disabled={loading}>
              Rollback to {previousTag}
            </button>
            <button class="action-btn" onclick={resetToIdle} disabled={loading}>Reset</button>
          </div>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  a { color: var(--accent); }
  .pat-expired {
    margin-left: 12px;
    font-size: 11px;
    color: var(--accent);
    border: 1px solid var(--accent);
    padding: 2px 8px;
  }
  .stage-waiting {
    font-size: 11px;
    color: var(--muted);
    animation: pulse 1s ease-in-out infinite;
  }
  .stage-panel {
    border: 1px solid var(--border);
    padding: 14px 16px;
    background: var(--bg3);
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-bottom: 12px;
  }
  .stage-pending  { border-color: var(--accent); }
  .stage-progress { border-color: var(--accent); }
  .stage-done     { border-color: var(--green); }
  .stage-unhealthy { border-color: var(--red); }
  .stage-title { font-size: 13px; font-weight: 500; color: var(--bright); }
  .stage-done .stage-title     { color: var(--green); }
  .stage-unhealthy .stage-title { color: var(--red); }
  .stage-body { font-size: 11px; color: var(--text); }
  .stage-section-label {
    font-size: 9px;
    color: var(--dim);
    letter-spacing: 1.5px;
    text-transform: uppercase;
    margin-top: 4px;
  }
  .warn-amber {
    font-size: 11px;
    color: var(--accent);
    border-left: 2px solid var(--accent);
    padding: 4px 8px;
  }
  .action-row { display: flex; gap: 8px; flex-wrap: wrap; }
  .action-rollback { border-color: var(--red); color: var(--red); }
  .action-rollback:hover { background: color-mix(in srgb, var(--red) 10%, transparent); }

  .step-chain {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
    font-size: 11px;
  }
  .step { display: inline-flex; align-items: center; gap: 3px; }
  .step-success  { color: var(--green); }
  .step-running, .step-started { color: var(--accent); }
  .step-failure, .step-failed  { color: var(--red); }
  .step-pending, .step-skipped { color: var(--dim); }
  .step-sep { color: var(--dim); margin: 0 2px; }
  .pulse-inline { animation: pulse 1s ease-in-out infinite; display: inline-block; }
  @keyframes pulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.4; } }
</style>
