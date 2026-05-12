<script lang="ts">
  import { getConnectionConfig, listNodes, listPods } from "./lib/api";
  import type { NodeSummary, PodSummary } from "./lib/types";
  import Pods from "./views/Pods.svelte";
  import Nodes from "./views/Nodes.svelte";
  import ArgoCD from "./views/ArgoCD.svelte";
  import Pipelines from "./views/Pipelines.svelte";
  import Ingress from "./views/Ingress.svelte";
  import Registry from "./views/Registry.svelte";
  import Logs from "./views/Logs.svelte";
  import Metrics from "./views/Metrics.svelte";
  import Deploy from "./views/Deploy.svelte";
  import Optimize from "./views/Optimize.svelte";
  import Settings from "./views/Settings.svelte";

  let activeView = $state("pods");
  let clock = $state("");
  let clusterName = $state("infrastructure-k3s");
  let contextName = $state("vps-infrastructure-k3s");
  let nodeCount = $state(0);
  let podCount = $state(0);
  let degradedCount = $state(0);
  let deployPrMsg = $state<string | null>(null);
  let optimizePrMsg = $state<string | null>(null);

  const navItems = [
    {
      section: "Cluster",
      items: [
        { id: "pods", icon: "⬡", label: "Pods" },
        { id: "nodes", icon: "◻", label: "Nodes" },
      ],
    },
    {
      section: "GitOps",
      items: [
        { id: "argocd", icon: "⟳", label: "ArgoCD" },
        { id: "pipelines", icon: "⏵", label: "Pipelines" },
        { id: "deploy", icon: "⇡", label: "Deploy" },
      ],
    },
    {
      section: "Infra",
      items: [
        { id: "ingress", icon: "⇄", label: "Ingress" },
        { id: "registry", icon: "⊟", label: "Registry" },
      ],
    },
    {
      section: "Observe",
      items: [
        { id: "logs", icon: "≡", label: "Logs" },
        { id: "metrics", icon: "⌇", label: "Metrics" },
        { id: "optimize", icon: "◎", label: "Optimize" },
      ],
    },
    {
      section: "System",
      items: [
        { id: "settings", icon: "⚙", label: "Settings" },
      ],
    },
  ];

  $effect(() => {
    const updateClock = () => {
      clock = new Date().toLocaleTimeString("en-GB", { hour12: false });
    };
    updateClock();
    const timer = setInterval(updateClock, 1000);
    return () => clearInterval(timer);
  });

  $effect(() => {
    const refreshStatus = async () => {
      try {
        const cfg = await getConnectionConfig();
        contextName = cfg.preferences.default_namespace === "all"
          ? "vps-infrastructure-k3s"
          : cfg.preferences.default_namespace;
      } catch {
      }
      try {
        const pods = await listPods();
        podCount = pods.length;
        degradedCount = pods.filter((pod: PodSummary) => pod.status !== "Running").length;
      } catch {
      }
      try {
        const nodes = await listNodes();
        nodeCount = nodes.length;
        degradedCount += nodes.filter((node: NodeSummary) => node.status !== "Ready").length;
      } catch {
      }
    };
    refreshStatus();
    const timer = setInterval(refreshStatus, 30000);
    return () => clearInterval(timer);
  });
</script>

<div class="app-shell">
  <header class="titlebar">
    <span class="logo">◈ OPSMON</span>
    <span class="sep">│</span>
    <span class="host">vps → <em>{clusterName}</em></span>
    <span class="sep">│</span>
    <span class="version">{contextName}</span>
    <span class="clock">{clock} <span class="blink">▮</span></span>
  </header>

  <nav class="sidebar">
    {#each navItems as group}
      <div class="nav-section">{group.section}</div>
      {#each group.items as item}
        <button
          class="nav-item"
          class:active={activeView === item.id}
          onclick={() => (activeView = item.id)}
        >
          <span class="nav-icon">{item.icon}</span>
          {item.label}
        </button>
      {/each}
    {/each}
  </nav>

  <main class="content">
    {#if activeView === "pods"}
      <Pods />
    {:else if activeView === "nodes"}
      <Nodes />
    {:else if activeView === "argocd"}
      <ArgoCD />
    {:else if activeView === "pipelines"}
      <Pipelines />
    {:else if activeView === "deploy"}
      <Deploy onprchange={(msg) => (deployPrMsg = msg)} />
    {:else if activeView === "ingress"}
      <Ingress />
    {:else if activeView === "registry"}
      <Registry />
    {:else if activeView === "logs"}
      <Logs />
    {:else if activeView === "metrics"}
      <Metrics />
    {:else if activeView === "optimize"}
      <Optimize onprchange={(msg) => (optimizePrMsg = msg)} />
    {:else if activeView === "settings"}
      <Settings />
    {/if}
  </main>

  <footer class="statusbar">
    <span>● {degradedCount === 0 ? "cluster healthy" : "cluster degraded"}</span>
    <span class="sep">│</span>
    <span>{podCount} pods</span>
    <span class="sep">│</span>
    <span>{nodeCount} nodes</span>
    {#if deployPrMsg}
      <span class="sep">│</span>
      <span class="statusbar-accent">{deployPrMsg}</span>
    {/if}
    {#if optimizePrMsg}
      <span class="sep">│</span>
      <span class="statusbar-accent">{optimizePrMsg}</span>
    {/if}
  </footer>
</div>
