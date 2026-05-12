<script lang="ts">
  import { getConnectionConfig, queryPrometheus } from "../lib/api";
  import type { PrometheusResult } from "../lib/types";

  let prometheusUrl = $state("");
  let cpu = $state<PrometheusResult[]>([]);
  let mem = $state<PrometheusResult[]>([]);
  let nodeUptime = $state<PrometheusResult[]>([]);
  let disk = $state<PrometheusResult[]>([]);
  let netIn = $state<PrometheusResult[]>([]);
  let netOut = $state<PrometheusResult[]>([]);
  let loading = $state(false);
  let error = $state("");

  const fmtBytes = (b: number): string => {
    if (b < 1024) return `${b.toFixed(0)} B/s`;
    if (b < 1024 * 1024) return `${(b / 1024).toFixed(1)} KB/s`;
    if (b < 1024 * 1024 * 1024) return `${(b / 1024 / 1024).toFixed(1)} MB/s`;
    return `${(b / 1024 / 1024 / 1024).toFixed(2)} GB/s`;
  };

  const totalMemGb = $derived(mem.reduce((sum, p) => sum + p.value, 0) / (1024 ** 3));
  const totalCpuM = $derived(cpu.reduce((sum, p) => sum + p.value, 0));
  const maxCpu = $derived(Math.max(1, ...cpu.map((p) => p.value)));
  const maxMem = $derived(Math.max(1, ...mem.map((p) => p.value)));

  const refresh = async () => {
    if (!prometheusUrl) {
      error = "Prometheus URL is not configured";
      return;
    }
    loading = true;
    try {
      const [
        cpuRes,
        memRes,
        upRes,
        diskRes,
        inRes,
        outRes,
      ] = await Promise.all([
        queryPrometheus(prometheusUrl, 'sum(rate(container_cpu_usage_seconds_total{container!=""}[5m])) by (pod) * 1000'),
        queryPrometheus(prometheusUrl, 'sum(container_memory_working_set_bytes{container!=""}) by (pod)'),
        queryPrometheus(prometheusUrl, "node_time_seconds - node_boot_time_seconds"),
        queryPrometheus(prometheusUrl, '(node_filesystem_size_bytes - node_filesystem_free_bytes) / node_filesystem_size_bytes * 100'),
        queryPrometheus(prometheusUrl, "rate(node_network_receive_bytes_total[5m])"),
        queryPrometheus(prometheusUrl, "rate(node_network_transmit_bytes_total[5m])"),
      ]);
      cpu = cpuRes.sort((a, b) => b.value - a.value);
      mem = memRes.sort((a, b) => b.value - a.value);
      nodeUptime = upRes;
      disk = diskRes;
      netIn = inRes;
      netOut = outRes;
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
        prometheusUrl = cfg.prometheus_url || "https://prom.adevshankar.com";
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
  <div class="view-header">Metrics</div>
  <div class="view-body">
    <div class="meta-line">URL: {prometheusUrl || "-"}</div>
    <button class="action-btn" onclick={refresh}>Refresh Metrics</button>
    {#if error}
      <div class="error">{error}</div>
    {/if}
    {#if loading}
      <div>Loading metrics...</div>
    {/if}
    <div class="stat-grid">
      <div class="stat-box"><span class="stat-label">Uptime (s)</span><span class="stat-value">{Math.round(nodeUptime[0]?.value ?? 0)}</span></div>
      <div class="stat-box"><span class="stat-label">Disk %</span><span class="stat-value">{(disk[0]?.value ?? 0).toFixed(1)}</span></div>
      <div class="stat-box"><span class="stat-label">Net In</span><span class="stat-value" style="font-size:14px">{fmtBytes(netIn[0]?.value ?? 0)}</span></div>
      <div class="stat-box"><span class="stat-label">Net Out</span><span class="stat-value" style="font-size:14px">{fmtBytes(netOut[0]?.value ?? 0)}</span></div>
    </div>
    <div class="stat-grid">
      <div class="stat-box"><span class="stat-label">Total CPU m</span><span class="stat-value">{totalCpuM.toFixed(0)}</span></div>
      <div class="stat-box"><span class="stat-label">Total Memory GB</span><span class="stat-value">{totalMemGb.toFixed(2)}</span></div>
    </div>
    <table class="data-table">
      <thead>
        <tr>
          <th>Pod</th>
          <th>CPU m</th>
          <th>CPU Bar</th>
          <th>Memory GB</th>
          <th>Memory Bar</th>
        </tr>
      </thead>
      <tbody>
        {#each cpu as row}
          <tr>
            <td>{row.pod}</td>
            <td>{row.value.toFixed(1)}</td>
            <td>
              <div class="bar bar-cpu" style={`width:${(row.value / maxCpu) * 100}%`}></div>
            </td>
            <td>{((mem.find((m) => m.pod === row.pod)?.value ?? 0) / (1024 ** 3)).toFixed(2)}</td>
            <td>
              <div
                class="bar bar-mem"
                style={`width:${((mem.find((m) => m.pod === row.pod)?.value ?? 0) / maxMem) * 100}%`}
              ></div>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</div>
