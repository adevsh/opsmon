<script lang="ts">
  import { getPodLogs, listPods } from "../lib/api";
  import type { LogLine, PodSummary } from "../lib/types";

  let pods = $state<PodSummary[]>([]);
  let logs = $state<LogLine[]>([]);
  let loading = $state(true);
  let error = $state("");
  let search = $state("");
  let activePod = $state<PodSummary | null>(null);

  const runningCount = $derived(pods.filter((p) => p.status === "Running").length);
  const totalRestarts = $derived(pods.reduce((sum, p) => sum + p.restarts, 0));
  const filtered = $derived(
    pods.filter((pod) => {
      const query = search.toLowerCase();
      return (
        pod.name.toLowerCase().includes(query) ||
        pod.namespace.toLowerCase().includes(query)
      );
    }),
  );

  const refresh = async () => {
    try {
      const result = await listPods();
      pods = result;
      error = "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  };

  const openLogs = async (pod: PodSummary) => {
    activePod = pod;
    try {
      logs = await getPodLogs(pod.name, pod.namespace, 150, 3600);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  };

  $effect(() => {
    refresh();
    const timer = setInterval(refresh, 30000);
    return () => clearInterval(timer);
  });
</script>

<div class="view">
  <div class="view-header">Pods</div>
  <div class="view-body">
    <div class="stat-grid">
      <div class="stat-box"><span class="stat-label">Running</span><span class="stat-value">{runningCount}</span></div>
      <div class="stat-box"><span class="stat-label">Total Pods</span><span class="stat-value">{pods.length}</span></div>
      <div class="stat-box"><span class="stat-label">24h Restarts</span><span class="stat-value">{totalRestarts}</span></div>
      <div class="stat-box"><span class="stat-label">Search</span><input class="search" bind:value={search} placeholder="pod or namespace" /></div>
    </div>
    {#if error}
      <div class="error">{error}</div>
    {/if}
    {#if loading}
      <div>Loading pods...</div>
    {:else if filtered.length === 0}
      <div>No pod data</div>
    {:else}
      <table class="data-table">
        <thead>
          <tr>
            <th>Name</th>
            <th>Namespace</th>
            <th>Status</th>
            <th>Restarts</th>
            <th>CPU req</th>
            <th>MEM req</th>
            <th>Node</th>
          </tr>
        </thead>
        <tbody>
          {#each filtered as pod}
            <tr onclick={() => openLogs(pod)}>
              <td>{pod.name}</td>
              <td>{pod.namespace}</td>
              <td>
                <span class="dot {pod.status === 'Running' ? 'dot-green' : pod.status === 'Pending' ? 'dot-amber' : pod.status === 'Failed' ? 'dot-red' : 'dot-dim'}"></span>
                <span class="tag {pod.status === 'Running' ? 'tag-green' : pod.status === 'Pending' ? 'tag-amber' : pod.status === 'Failed' ? 'tag-red' : 'tag-dim'}">{pod.status}</span>
              </td>
              <td>{pod.restarts}</td>
              <td>{pod.cpu_request}</td>
              <td>{pod.mem_request}</td>
              <td>{pod.node}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
    {#if activePod}
      <div class="drawer">
        <div class="drawer-title">{activePod.namespace}/{activePod.name} logs</div>
        <pre class="log-lines">{logs.map((line) => line.message).join("\n")}</pre>
      </div>
    {/if}
  </div>
</div>
