export type BootstrapConfig = {
  clusterName: string;
  contextName: string;
};

export const loadBootstrapConfig = async (): Promise<BootstrapConfig> => {
  return {
    clusterName: "infrastructure-k3s",
    contextName: "vps-infrastructure-k3s",
  };
};
