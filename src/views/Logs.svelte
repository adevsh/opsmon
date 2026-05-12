<script lang="ts">
  import { getConnectionConfig, getPodLogs, listPods, queryLoki } from "../lib/api";
  import type { LokiLogLine, LogLine, PodSummary } from "../lib/types";

  let namespace = $state("all");
  let pod = $state("");
  let logs = $state<LogLine[]>([]);
  let pods = $state<PodSummary[]>([]);
  let loading = $state(false);
  let error = $state("");
  let tail = $state(200);
  let levelFilter = $state("all");
  let podSearch = $state("");
  let lokiUrl = $state("");
  let logContainer = $state<HTMLElement | null>(null);
  let userScrolledUp = $state(false);

  const namespaces = $derived(["all", ...new Set(pods.map((p) => p.namespace))]);

  const checkScrollBottom = (el: HTMLElement) => {
    userScrolledUp = el.scrollTop + el.clientHeight < el.scrollHeight - 8;
  };

  const formatTimestamp = (value: string) => {
    if (!value) {
      return "-";
    }
    const parsed = new Date(value);
    if (Number.isNaN(parsed.getTime())) {
      if (/^\d+$/.test(value)) {
        const ns = Number(value);
        if (!Number.isNaN(ns) && ns > 0) {
          return new Date(ns / 1_000_000).toLocaleString("en-GB", { hour12: false });
        }
      }
      return value;
    }
    return parsed.toLocaleString("en-GB", { hour12: false });
  };

  const visibleLogs = (): LogLine[] =>
    logs.filter((line: LogLine) => {
      const byLevel = levelFilter === "all" ? true : line.level === levelFilter;
      const q = podSearch.trim().toLowerCase();
      const byPod = q === "" ? true : `${line.namespace}/${line.pod}`.toLowerCase().includes(q);
      return byLevel && byPod;
    });

  const refreshPods = async () => {
    try {
      pods = await listPods(namespace === "all" ? undefined : namespace);
      if (!pod && pods.length > 0) {
        pod = pods[0].name;
      }
      error = "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  };

  const refreshLogs = async () => {
    if (!pod) {
      logs = [];
      return;
    }
    const selectedPod = pods.find((item: PodSummary) => item.name === pod);
    const selectedNamespace =
      namespace === "all"
        ? (selectedPod?.namespace ?? "default")
        : namespace;
    loading = true;
    try {
      if (lokiUrl) {
        const query =
          pod.trim().length > 0
            ? `{namespace="${selectedNamespace}",pod="${pod}"}`
            : selectedNamespace === "all"
              ? `{job=~".+"}`
              : `{namespace="${selectedNamespace}"}`;
        const lokiLines = await queryLoki(lokiUrl, query, tail);
        logs = lokiLines.map((line: LokiLogLine) => ({
          timestamp: line.timestamp,
          pod: line.source || pod,
          namespace: selectedNamespace,
          message: line.message,
          level: line.level,
        }));
      } else {
        logs = await getPodLogs(pod, selectedNamespace, tail, 300);
      }
      error = "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  };

  $effect(() => {
    const bootstrap = async () => {
      try {
        const cfg = await getConnectionConfig();
        namespace = cfg.preferences.default_namespace || "all";
        tail = cfg.preferences.log_tail_lines || 200;
        lokiUrl = cfg.loki_url || "https://loki.adevshankar.com";
        error = "";
      } catch (e) {
        error = e instanceof Error ? e.message : String(e);
      }
      await refreshPods();
    };
    bootstrap();
  });

  $effect(() => {
    refreshLogs();
    const timer = setInterval(refreshLogs, 3000);
    return () => clearInterval(timer);
  });

  $effect(() => {
    // Auto-scroll to bottom when logs update, unless user has scrolled up
    if (logContainer && !userScrolledUp && logs.length > 0) {
      logContainer.scrollTop = logContainer.scrollHeight;
    }
  });
</script>

<div class="view">
  <div class="view-header">Logs</div>
  <div class="view-body">
    <div class="meta-line">Source: {lokiUrl ? `loki (${lokiUrl})` : "kubernetes pod logs"}</div>
    <div class="form-grid">
      <select class="search" bind:value={namespace} onchange={refreshPods}>
        {#each namespaces as ns}
          <option value={ns}>{ns}</option>
        {/each}
      </select>
      <input class="search" bind:value={pod} placeholder="pod name" />
      <input class="search" bind:value={tail} placeholder="tail lines" />
      <select class="search" bind:value={levelFilter}>
        <option value="all">all levels</option>
        <option value="info">info</option>
        <option value="warn">warn</option>
        <option value="error">error</option>
        <option value="success">success</option>
      </select>
      <input class="search" bind:value={podSearch} placeholder="source filter" />
      <button class="action-btn" onclick={refreshPods}>Reload Pods</button>
      <button class="action-btn" onclick={refreshLogs}>Reload Logs</button>
    </div>
    {#if error}
      <div class="error">{error}</div>
    {/if}
    {#if loading}
      <div>Loading logs...</div>
    {/if}
    <div class="drawer" bind:this={logContainer} onscroll={() => logContainer && checkScrollBottom(logContainer)}>
      <div class="drawer-title">Pod Logs {userScrolledUp ? "· (scrolled up)" : ""}</div>
      {#if visibleLogs().length === 0}
        <div class="view-body">No log lines</div>
      {:else}
        <table class="data-table logs-table">
          <thead>
            <tr>
              <th>Timestamp</th>
              <th>Source</th>
              <th>Message</th>
            </tr>
          </thead>
          <tbody>
            {#each visibleLogs() as line}
              <tr>
                <td class="log-ts">{formatTimestamp(line.timestamp)}</td>
                <td class="log-src">{line.namespace}/{line.pod}</td>
                <td class="log-msg" class:log-warn={line.level === "warn"} class:log-error={line.level === "error"} class:log-success={line.level === "success"}>
                  {line.message}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </div>
  </div>
</div>
