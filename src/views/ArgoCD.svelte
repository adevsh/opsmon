<script lang="ts">
  import { getArgoDiff, getConnectionConfig, listArgoApps, syncArgoApp } from "../lib/api";
  import type { ArgoApp, ArgoDiff } from "../lib/types";

  let baseUrl = $state("");
  let apps = $state<ArgoApp[]>([]);
  let error = $state("");
  let loading = $state(false);
  let expanded = $state<string | null>(null);
  let diff = $state<ArgoDiff | null>(null);

  const loadConfig = async () => {
    try {
      const cfg = await getConnectionConfig();
      baseUrl = cfg.argocd_url;
      error = "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  };

  const refresh = async () => {
    loading = true;
    try {
      apps = await listArgoApps(baseUrl);
      error = "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  };

  const toggleDiff = async (app: ArgoApp) => {
    if (expanded === app.name) {
      expanded = null;
      diff = null;
      return;
    }
    expanded = app.name;
    try {
      diff = await getArgoDiff(baseUrl, app.name);
      error = "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
      diff = null;
    }
  };

  const syncNow = async (appName: string) => {
    try {
      await syncArgoApp(baseUrl, appName);
      await refresh();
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
    const timer = setInterval(refresh, 30000);
    return () => clearInterval(timer);
  });
</script>

<div class="view">
  <div class="view-header">ArgoCD</div>
  <div class="view-body">
    <div class="meta-line">URL: {baseUrl || "-"}</div>
    <button class="action-btn" onclick={refresh}>Load Apps</button>
    {#if error}
      <div class="error">{error}</div>
    {/if}
    {#if loading}
      <div>Loading apps...</div>
    {:else if apps.length === 0}
      <div>No ArgoCD app data</div>
    {:else}
      <table class="data-table">
        <thead>
          <tr>
            <th>App</th>
            <th>Repo</th>
            <th>Sync</th>
            <th>Health</th>
            <th>Env</th>
            <th>Last Sync</th>
          </tr>
        </thead>
        <tbody>
          {#each apps as app}
            <tr onclick={() => toggleDiff(app)}>
              <td>{app.name}</td>
              <td>{app.repo}</td>
              <td>
                <span
                  class="status-badge"
                  class:status-ok={app.sync_status === "Synced"}
                  class:status-warn={app.sync_status !== "Synced"}
                >
                  {app.sync_status}
                </span>
              </td>
              <td>
                <span
                  class="status-badge"
                  class:status-ok={app.health_status === "Healthy"}
                  class:status-warn={app.health_status !== "Healthy"}
                >
                  {app.health_status}
                </span>
              </td>
              <td>{app.environment}</td>
              <td>{app.last_sync_ago_secs}s</td>
            </tr>
            {#if expanded === app.name && diff}
              <tr>
                <td colspan="6">
                  <div class="drawer">
                    <div class="drawer-title">Diff for {app.name}</div>
                    {#if diff.diffs.length === 0}
                      <div class="view-body">No diff</div>
                    {:else}
                      {#each diff.diffs as line}
                        <div class="diff-line">
                          {line.field}: {line.old_value} → {line.new_value}
                        </div>
                      {/each}
                    {/if}
                    <button class="action-btn" onclick={() => syncNow(app.name)}>Sync now</button>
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
