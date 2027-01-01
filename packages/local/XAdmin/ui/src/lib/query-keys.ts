export const queryKeys = {
    config: ["config"] as const,
    configUpdate: ["configUpdate"] as const,
    configNetworkVariables: ["config", "networkVariables"] as const,
    configServerSpecs: ["config", "serverSpecs"] as const,
    connect: ["connect"] as const,
    localPackages: ["localPackages"] as const,
    importKey: ["importKey"] as const,
    installedLocalPackages: ["installedLocalPackages"] as const,
    packages: ["packages"] as const,
    peers: ["peers"] as const,
    peerUsers: ["peerUsers"] as const,
    setPeerUser: ["setPeerUser"] as const,
    producers: ["producers"] as const,
    statuses: ["statuses"] as const,
    adminAccounts: ["adminAccounts"] as const,
    billingService: ["billingService"] as const,
    setAdminAccount: ["setAdminAccount"] as const,

    // the node's keys
    addServerKey: ["addServerKey"] as const,
};
