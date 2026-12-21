export const QueryKey = {
    assets: () => ["tally", "assets"] as const,
    routingReady: () => ["tally", "routingReady"] as const,
    creditLines: (account: string | null | undefined) =>
        ["tally", "creditLines", account ?? ""] as const,
    bookAuths: (account: string | null | undefined) =>
        ["tally", "bookAuths", account ?? ""] as const,
    obligations: (account: string | null | undefined) =>
        ["tally", "obligations", account ?? ""] as const,
    nettingSettings: (account: string | null | undefined) =>
        ["tally", "nettingSettings", account ?? ""] as const,
    settlementOpportunities: (
        account: string | null | undefined,
        assetId: number,
    ) => ["tally", "settlementOpportunities", account ?? "", assetId] as const,
    forwardOffers: (account: string | null | undefined) =>
        ["tally", "forwardOffers", account ?? ""] as const,
    claimOffers: (account: string | null | undefined) =>
        ["tally", "claimOffers", account ?? ""] as const,
    buyClaimOffers: (account: string | null | undefined) =>
        ["tally", "claimOffers", account ?? ""] as const,
    fxOffers: (account: string | null | undefined) =>
        ["tally", "fxOffers", account ?? ""] as const,
    cashQuotes: (poster: string | null | undefined) =>
        ["tally", "cashQuotes", poster ?? "*"] as const,
    tallyRelays: (owner: string | null | undefined) =>
        ["tally", "tallyRelays", owner ?? "*"] as const,
    tokenRelays: (owner: string | null | undefined) =>
        ["tally", "tokenRelays", owner ?? ""] as const,
    tokenSwapPairs: (user: string | null | undefined) =>
        ["tally", "tokenSwapPairs", user ?? ""] as const,
    cashVault: (account: string | null | undefined) =>
        ["tally", "cashVault", account ?? ""] as const,
    walletBalance: (account: string | null | undefined, tokenId: number) =>
        ["tally", "walletBalance", account ?? "", tokenId] as const,
    pendingTokenBalance: (account: string | null | undefined, tokenId: number) =>
        ["tally", "pendingTokenBalance", account ?? "", tokenId] as const,
    tokenPrecision: (tokenId: number) =>
        ["tally", "tokenPrecision", tokenId] as const,
    requests: (account: string | null | undefined) =>
        ["tally", "requests", account ?? ""] as const,
    payAuths: (account: string | null | undefined) =>
        ["tally", "payAuths", account ?? ""] as const,
    invites: (account: string | null | undefined) =>
        ["tally", "invites", account ?? ""] as const,
    activity: (
        account: string | null | undefined,
        counterparty: string,
        assetId: number,
    ) => ["tally", "activity", account ?? "", counterparty, assetId] as const,
    activityWith: (
        account: string | null | undefined,
        counterparty: string,
    ) => ["tally", "activityWith", account ?? "", counterparty] as const,
    activityFeed: (account: string | null | undefined) =>
        ["tally", "activityFeed", account ?? ""] as const,
};
