<script lang="ts">
  import { getConnectionConfig, listHarborRepositories } from "../lib/api";
  import type { HarborArtifact } from "../lib/types";

  let harborUrl = $state("");
  let artifacts = $state<HarborArtifact[]>([]);
  let loading = $state(false);
  let error = $state("");

  const formatSizeMb = (bytes: number) => `${(bytes / (1024 * 1024)).toFixed(2)} MB`;

  const formatTimestamp = (value: string) => {
    if (!value || value === "-") {
      return "-";
    }
    const parsed = new Date(value);
    if (Number.isNaN(parsed.getTime())) {
      return value;
    }
    return parsed.toLocaleString("en-GB", { hour12: false });
  };

  const refresh = async () => {
    loading = true;
    try {
      artifacts = await listHarborRepositories(harborUrl);
      error = "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  };

  const cveClass = (n: number) =>
    n === 0 ? "tag tag-green" : n <= 5 ? "tag tag-amber" : "tag tag-red";

  $effect(() => {
    const bootstrap = async () => {
      try {
        const cfg = await getConnectionConfig();
        harborUrl = cfg.harbor_url;
        error = "";
      } catch (e) {
        error = e instanceof Error ? e.message : String(e);
      }
      await refresh();
    };
    bootstrap();
    const timer = setInterval(refresh, 30000);
    return () => clearInterval(timer);
  });
</script>

<style>
  .tag-latest { color: var(--bright); font-weight: 500; }
</style>

<div class="view">
  <div class="view-header">Registry</div>
  <div class="view-body">
    <div class="meta-line">URL: {harborUrl || "-"}</div>
    <button class="action-btn" onclick={refresh}>Load Images</button>
    {#if error}
      <div class="error">{error}</div>
    {/if}
    {#if loading}
      <div>Loading images...</div>
    {:else if artifacts.length === 0}
      <div>No registry data</div>
    {:else}
      <table class="data-table">
        <thead>
          <tr>
            <th>Image</th>
            <th>Tag</th>
            <th>Size</th>
            <th>Pushed</th>
            <th>Scan</th>
          </tr>
        </thead>
        <tbody>
          {#each artifacts as artifact}
            <tr>
              <td>{artifact.repository}</td>
              <td class:tag-latest={artifact.tag === "latest"}>{artifact.tag}</td>
              <td>{formatSizeMb(artifact.size_bytes)}</td>
              <td>{formatTimestamp(artifact.pushed_at)}</td>
              <td>
                <span class={cveClass(artifact.cve_count)}>
                  {artifact.cve_count === 0 ? "✓" : ""}{artifact.cve_count} CVEs
                </span>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </div>
</div>
