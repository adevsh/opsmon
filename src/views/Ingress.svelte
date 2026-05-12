<script lang="ts">
  import { getConnectionConfig, listRouters } from "../lib/api";
  import type { TraefikRouter } from "../lib/types";

  let traefikApiUrl = $state("");
  let routers = $state<TraefikRouter[]>([]);
  let loading = $state(false);
  let error = $state("");

  const certText = (days: number | null) => {
    if (days === null) {
      return "no tls cert";
    }
    return `${days}d`;
  };

  const certClass = (days: number | null) => {
    if (days === null) {
      return "cert-muted";
    }
    if (days < 3) {
      return "cert-red";
    }
    if (days < 14) {
      return "cert-amber-bold";
    }
    if (days <= 30) {
      return "cert-amber";
    }
    return "cert-muted";
  };

  const refresh = async () => {
    loading = true;
    try {
      routers = await listRouters(traefikApiUrl);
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
        traefikApiUrl = cfg.traefik_api_url;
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

<div class="view">
  <div class="view-header">Ingress</div>
  <div class="view-body">
    <div class="meta-line">URL: {traefikApiUrl || "-"}</div>
    <button class="action-btn" onclick={refresh}>Load Routers</button>
    {#if error}
      <div class="error">{error}</div>
    {/if}
    {#if loading}
      <div>Loading routers...</div>
    {:else if routers.length === 0}
      <div>No router data</div>
    {:else}
      <table class="data-table">
        <thead>
          <tr>
            <th>Route</th>
            <th>Service</th>
            <th>TLS</th>
            <th>Cert Expiry</th>
            <th>Source</th>
            <th>Status</th>
          </tr>
        </thead>
        <tbody>
          {#each routers as router}
            <tr>
              <td>{router.rule}</td>
              <td>{router.service}</td>
              <td>{router.tls ? "yes" : "no"}</td>
              <td class={certClass(router.cert_expiry_days)}>{certText(router.cert_expiry_days)}</td>
              <td>
                <span
                  class="source-badge"
                  class:source-fallback={router.status === "k8s-fallback"}
                >
                  {router.status === "k8s-fallback" ? "k8s-fallback" : "traefik-api"}
                </span>
              </td>
              <td>{router.status}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </div>
</div>
