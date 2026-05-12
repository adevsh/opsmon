<script lang="ts">
  import {
    getConnectionConfig,
    updateGithubPat,
    updatePreferences,
    validateGithubPat,
  } from "../lib/api";
  import type { ConnectionConfig } from "../lib/types";

  let conn = $state<ConnectionConfig | null>(null);
  let patValid = $state<boolean | null>(null);
  let loading = $state(true);
  let saveMsg = $state("");
  let error = $state("");

  // PAT update
  let newPat = $state("");
  let patUpdating = $state(false);

  // Preferences (editable)
  let refreshInterval = $state(30);
  let logTailLines = $state(200);
  let tierCUnlocked = $state(false);

  const load = async () => {
    loading = true;
    try {
      [conn, patValid] = await Promise.all([
        getConnectionConfig(),
        validateGithubPat(),
      ]);
      if (conn) {
        refreshInterval = conn.preferences.refresh_interval_secs;
        logTailLines = conn.preferences.log_tail_lines;
        tierCUnlocked = conn.preferences.optimization_tier_c_unlocked;
      }
      error = "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  };

  const savePreferences = async () => {
    saveMsg = "";
    error = "";
    try {
      await updatePreferences(refreshInterval, logTailLines, tierCUnlocked);
      conn = await getConnectionConfig();
      saveMsg = "Preferences saved.";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  };

  const savePat = async () => {
    if (!newPat.trim()) return;
    patUpdating = true;
    error = "";
    try {
      await updateGithubPat(newPat.trim());
      patValid = await validateGithubPat();
      newPat = "";
      saveMsg = "GitHub PAT updated.";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      patUpdating = false;
    }
  };

  $effect(() => { load(); });
</script>

<div class="view">
  <div class="view-header">⚙ SETTINGS</div>
  <div class="view-body">
    {#if loading}
      <div class="muted-msg">◌ loading…</div>
    {:else}
      {#if error}
        <div class="error">{error}</div>
      {/if}
      {#if saveMsg}
        <div class="save-msg">{saveMsg}</div>
      {/if}

      <!-- GitHub PAT -->
      <div class="settings-section">
        <div class="section-title">GitHub PAT</div>
        <div class="section-row">
          <span class="row-label">Status</span>
          {#if patValid === null}
            <span class="muted-msg">◌ checking…</span>
          {:else if patValid}
            <span class="ok">✓ valid</span>
          {:else}
            <span class="bad">✗ invalid or expired</span>
          {/if}
        </div>
        <div class="section-row gap-row">
          <input
            class="input-field"
            type="password"
            bind:value={newPat}
            placeholder="paste new PAT here"
          />
          <button class="action-btn" onclick={savePat} disabled={patUpdating || !newPat.trim()}>
            {patUpdating ? "◌" : "Update PAT"}
          </button>
        </div>
      </div>

      <!-- Preferences -->
      <div class="settings-section">
        <div class="section-title">Preferences</div>
        <div class="section-row">
          <span class="row-label">Refresh interval (s)</span>
          <input class="input-sm" type="number" bind:value={refreshInterval} min={10} max={300} />
        </div>
        <div class="section-row">
          <span class="row-label">Log tail lines</span>
          <input class="input-sm" type="number" bind:value={logTailLines} min={50} max={2000} />
        </div>
        <div class="section-row">
          <span class="row-label">Enable Tier C optimize PRs</span>
          <label class="toggle">
            <input type="checkbox" bind:checked={tierCUnlocked} />
            <span class="toggle-label">{tierCUnlocked ? "enabled" : "disabled"}</span>
          </label>
        </div>
        <div class="section-row">
          <button class="action-btn" onclick={savePreferences}>Save preferences</button>
        </div>
      </div>

      <!-- Connection info (read-only) -->
      {#if conn}
        <div class="settings-section">
          <div class="section-title">Connection (read-only)</div>
          {#each [
            ["ArgoCD", conn.argocd_url],
            ["Woodpecker", conn.woodpecker_url],
            ["Harbor", conn.harbor_url],
            ["Traefik", conn.traefik_api_url],
            ["Prometheus", conn.prometheus_url],
            ["Loki", conn.loki_url],
            ["Kubeconfig", conn.kubeconfig_path],
          ] as [label, value]}
            <div class="section-row">
              <span class="row-label">{label}</span>
              <span class="row-value">{value || "-"}</span>
            </div>
          {/each}
        </div>
      {/if}
    {/if}
  </div>
</div>

<style>
  .muted-msg { color: var(--muted); font-size: 11px; }
  .save-msg { color: var(--green); font-size: 11px; padding: 6px 0; }
  .ok  { color: var(--green); font-size: 11px; }
  .bad { color: var(--red);   font-size: 11px; }

  .settings-section {
    border: 1px solid var(--border);
    background: var(--bg3);
    padding: 12px 14px;
    margin-bottom: 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .section-title {
    font-size: 9px;
    letter-spacing: 2px;
    text-transform: uppercase;
    color: var(--dim);
    padding-bottom: 6px;
    border-bottom: 1px solid var(--border);
  }
  .section-row {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 11px;
    color: var(--text);
  }
  .gap-row { flex-wrap: wrap; }
  .row-label { color: var(--muted); min-width: 160px; }
  .row-value { color: var(--text); font-size: 10px; word-break: break-all; }

  .input-field {
    background: var(--bg);
    border: 1px solid var(--border);
    color: var(--text);
    font-family: inherit;
    font-size: 11px;
    padding: 4px 8px;
    width: 280px;
  }
  .input-sm {
    background: var(--bg);
    border: 1px solid var(--border);
    color: var(--text);
    font-family: inherit;
    font-size: 11px;
    padding: 3px 6px;
    width: 80px;
  }
  .toggle { display: flex; align-items: center; gap: 8px; cursor: pointer; }
  .toggle-label { font-size: 11px; color: var(--text); }
</style>
