<script lang="ts">
  import { getConnectionConfig, getPipelineLogs, listPipelines } from "../lib/api";
  import type { Pipeline } from "../lib/types";

  let baseUrl = $state("");
  let pipelines = $state<Pipeline[]>([]);
  let loading = $state(false);
  let error = $state("");
  let expanded = $state<number | null>(null);
  let selectedLog = $state("");
  let activePipeline = $state<Pipeline | null>(null);

  const loadConfig = async () => {
    try {
      const cfg = await getConnectionConfig();
      baseUrl = cfg.woodpecker_url;
      error = "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  };

  const refresh = async () => {
    if (!baseUrl) {
      return;
    }
    loading = true;
    try {
      pipelines = await listPipelines(baseUrl, 10);
      error = "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  };

  const openLogs = async (pipeline: Pipeline) => {
    expanded = pipeline.number;
    activePipeline = pipeline;
    selectedLog = "";
    const [owner, repo] = pipeline.repo.split("/");
    const runningStep = pipeline.steps.find((step) => step.id > 0) ?? pipeline.steps[0];
    if (!runningStep || !owner || !repo) {
      return;
    }
    try {
      selectedLog = await getPipelineLogs(
        baseUrl,
        owner,
        repo,
        pipeline.number,
        runningStep.id,
      );
      error = "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  };

  const refreshActiveLogs = async () => {
    if (!activePipeline) {
      return;
    }
    const [owner, repo] = activePipeline.repo.split("/");
    const runningStep =
      activePipeline.steps.find((step: Pipeline["steps"][number]) => step.id > 0) ??
      activePipeline.steps[0];
    if (!runningStep || !owner || !repo) {
      return;
    }
    try {
      selectedLog = await getPipelineLogs(
        baseUrl,
        owner,
        repo,
        activePipeline.number,
        runningStep.id,
      );
      error = "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  };

  $effect(() => {
    const bootstrap = async () => {
      await loadConfig();
      await refresh();
    };
    bootstrap();
    const timer = setInterval(() => {
      refresh();
    }, 15000);
    return () => clearInterval(timer);
  });

  $effect(() => {
    if (!activePipeline) {
      return;
    }
    refreshActiveLogs();
    const timer = setInterval(refreshActiveLogs, 3000);
    return () => clearInterval(timer);
  });
</script>

<style>
  .steps { display: flex; align-items: center; gap: 3px; flex-wrap: wrap; font-size: 10px; }
  .step  { display: inline-flex; align-items: center; gap: 2px; }
  .step-success                  { color: var(--green); }
  .step-running, .step-started   { color: var(--accent); }
  .step-failure, .step-failed    { color: var(--red); }
  .step-pending, .step-skipped   { color: var(--dim); }
  .step-sep { color: var(--dim); margin: 0 1px; }
  .pulse-step { animation: pulse 1s ease-in-out infinite; display: inline-block; }
  @keyframes pulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.4; } }
</style>

<div class="view">
  <div class="view-header">Pipelines</div>
  <div class="view-body">
    <div class="meta-line">URL: {baseUrl || "-"}</div>
    <button class="action-btn" onclick={refresh}>Load Pipelines</button>
    {#if error}
      <div class="error">{error}</div>
    {/if}
    {#if loading}
      <div>Loading pipelines...</div>
    {:else if pipelines.length === 0}
      <div>No pipeline data</div>
    {:else}
      <table class="data-table">
        <thead>
          <tr>
            <th>#</th>
            <th>Repo</th>
            <th>Branch</th>
            <th>Message</th>
            <th>Status</th>
            <th>Steps</th>
          </tr>
        </thead>
        <tbody>
          {#each pipelines as pipeline}
            <tr onclick={() => openLogs(pipeline)}>
              <td>{pipeline.number}</td>
              <td>{pipeline.repo}</td>
              <td>{pipeline.branch}</td>
              <td>{pipeline.commit_message}</td>
              <td>
                <span
                  class="status-badge"
                  class:status-ok={pipeline.status === "success"}
                  class:status-warn={pipeline.status === "running" || pipeline.status === "pending"}
                  class:status-error={pipeline.status === "failure" || pipeline.status === "failed"}
                >
                  {pipeline.status}
                </span>
              </td>
              <td class="steps">
                {#each pipeline.steps as step, i}
                  <span class="step step-{step.status.toLowerCase()}">
                    {#if step.status === "success"}✓
                    {:else if step.status === "running" || step.status === "started"}<span class="pulse-step">◌</span>
                    {:else if step.status === "failure" || step.status === "failed"}✗
                    {:else}○{/if}
                    {step.name}
                  </span>
                  {#if i < pipeline.steps.length - 1}<span class="step-sep">→</span>{/if}
                {/each}
              </td>
            </tr>
            {#if expanded === pipeline.number}
              <tr>
                <td colspan="6">
                  <div class="drawer">
                    <div class="drawer-title">Pipeline #{pipeline.number} logs</div>
                    <pre class="log-lines">{selectedLog || "No log loaded"}</pre>
                  </div>
                </td>
              </tr>
            {/if}
          {/each}
        </tbody>
      </table>
    {/if}
  </div>
</div>
