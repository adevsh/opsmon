<script lang="ts">
  import { listNodes } from "../lib/api";
  import type { NodeSummary } from "../lib/types";

  let nodes = $state<NodeSummary[]>([]);
  let loading = $state(true);
  let error = $state("");

  const refresh = async () => {
    try {
      nodes = await listNodes();
      error = "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  };

  $effect(() => {
    refresh();
    const timer = setInterval(refresh, 30000);
    return () => clearInterval(timer);
  });
</script>

<div class="view">
  <div class="view-header">Nodes</div>
  <div class="view-body">
    {#if error}
      <div class="error">{error}</div>
    {/if}
    {#if loading}
      <div>Loading nodes...</div>
    {:else if nodes.length === 0}
      <div>No node data</div>
    {:else}
      <table class="data-table">
        <thead>
          <tr>
            <th>Name</th>
            <th>Role</th>
            <th>Status</th>
            <th>Version</th>
            <th>CPU</th>
            <th>MEM</th>
            <th>OS</th>
          </tr>
        </thead>
        <tbody>
          {#each nodes as node}
            <tr>
              <td>{node.name}</td>
              <td>{node.role}</td>
              <td>
                <span class="status-badge" class:status-ok={node.status === "Ready"} class:status-warn={node.status !== "Ready"}>
                  {node.status}
                </span>
              </td>
              <td>{node.version}</td>
              <td>{node.cpu_capacity}</td>
              <td>{node.mem_capacity}</td>
              <td>{node.os_image}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </div>
</div>
