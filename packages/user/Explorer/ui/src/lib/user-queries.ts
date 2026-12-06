/**
 * Queries backing the signed-in user's dashboard.
 *
 * Everything is read through the explorer plugin, which forwards queries to the
 * VirtualServer and tokens2 plugins. Those attach the user's credentials, so
 * data only visible to the account that owns it (balances, resource buffer,
 * consumption) is included once the user grants Explorer permission.
 */
import { explorer } from "@/lib/plugin";
import { gqlString } from "@/lib/queries";

import { graphqlAuth } from "@shared/lib/graphql/graphql-auth";
import { callPluginFunction } from "@shared/lib/plugins";
import { Quantity } from "@shared/lib/quantity";

// ---------------------------------------------------------------------------
// Network-wide billing facts (public)
// ---------------------------------------------------------------------------

export interface BillingConfig {
    /** ID of the tokens2 token resources are billed in. */
    token: number;
    feeReceiver: string;
    enabled: boolean;
}

/** `null` when resource billing has never been initialized on this network. */
export const fetchBillingConfig = async (): Promise<BillingConfig | null> => {
    const data = await graphqlAuth<{
        getBillingConfig: {
            token: number;
            feeReceiver: string;
            enabled: boolean;
        } | null;
    }>(
        explorer.virtualServer.graphql,
        `
            {
                getBillingConfig {
                    token
                    feeReceiver
                    enabled
                }
            }
        `,
    );
    return data.getBillingConfig;
};

export interface BillingTokenInfo {
    id: string;
    /** Token symbol, or `ID: {id}` when the token has no symbol. */
    symbol: string;
    precision: number;
}

/** Public details of the token resources are billed in; `null` if there is no such token. */
export const fetchBillingToken = async (
    tokenId: number,
): Promise<BillingTokenInfo | null> => {
    const token = await callPluginFunction(explorer.tokens.getToken, [
        tokenId,
    ]);
    if (!token) return null;
    const symbol = token.symbol.trim();
    return {
        id: String(token.id),
        symbol: symbol ? symbol.toUpperCase() : `ID: ${token.id}`,
        precision: token.precision,
    };
};

export interface RateLimitPricing {
    /** Smallest billable unit (CPU: ns, NET: bits). */
    billableUnit: number;
    /** Price per billable unit, in billing-token base units. */
    pricePerUnit: number;
    availableUnits: number;
    /** Average usage over the pricing window, as a percentage string. */
    avgUsagePct: string;
    thresholds: { idlePct: string; congestedPct: string };
}

export interface ResourcePricing {
    cpu: RateLimitPricing | null;
    net: RateLimitPricing | null;
    disk: {
        remainingCapacity: number;
        maxCapacity: number;
        /** Cost of storing one MiB, decimal string in billing-token units. */
        costPerMiB: string;
    } | null;
}

const RATE_FIELDS = `billableUnit pricePerUnit availableUnits avgUsagePct thresholds { idlePct congestedPct }`;

/** Current market prices for CPU, network and storage. Requires billing to be initialized. */
export const fetchResourcePricing = async (): Promise<ResourcePricing> => {
    const data = await graphqlAuth<{
        cpuPricing: RateLimitPricing | null;
        networkPricing: RateLimitPricing | null;
        diskPricing: { remainingCapacity: number; maxCapacity: number } | null;
        diskCost: string;
    }>(
        explorer.virtualServer.graphql,
        `{
            cpuPricing { ${RATE_FIELDS} }
            networkPricing { ${RATE_FIELDS} }
            diskPricing { remainingCapacity maxCapacity }
            diskCost(bytes: 1048576)
        }`,
    );
    return {
        cpu: data.cpuPricing,
        net: data.networkPricing,
        disk: data.diskPricing
            ? { ...data.diskPricing, costPerMiB: String(data.diskCost) }
            : null,
    };
};

// ---------------------------------------------------------------------------
// Resources (VirtualServer, user-authorized)
// ---------------------------------------------------------------------------

export interface UserResources {
    /** Current balance of the resource buffer, in billing-token units. */
    balance: number;
    /** Size of the buffer, in billing-token units. */
    bufferCapacity: number;
    /** 0 means "never auto-refill". */
    autoFillThresholdPercent: number;
}

export const fetchUserResources = async (
    user: string,
): Promise<UserResources | null> => {
    const data = await graphqlAuth<{
        userResources: {
            balance: string | number;
            bufferCapacity: string | number;
            autoFillThresholdPercent: string | number;
        } | null;
    }>(
        explorer.virtualServer.graphql,
        `{ userResources(account: ${gqlString(user)}) {
            balance bufferCapacity autoFillThresholdPercent
        } }`,
    );
    if (!data.userResources) return null;
    return {
        balance: Number(data.userResources.balance),
        bufferCapacity: Number(data.userResources.bufferCapacity),
        autoFillThresholdPercent: Number(
            data.userResources.autoFillThresholdPercent,
        ),
    };
};

export type ResourceKind = "CPU" | "NET" | "DISK";

export interface ConsumptionEvent {
    blockNum: number | null;
    blockTime: string | null;
    resource: ResourceKind;
    /** CPU in ms, NET/DISK in bytes. Negative DISK means storage was freed. */
    amount: number;
    unit: string;
    /** Signed decimal string in billing-token units (negative = refund). */
    cost: string;
}

interface BlockContext {
    blockNum: number | null;
    blockTime: string | null;
}

/**
 * What the account's recent transactions cost, by resource, newest first.
 *
 * This is the record the NETWORK keeps, which is off unless the account
 * turned it on (the billing service's `set_billing_events`,
 * gofractally/psibase#2408): one record per transaction, with what its
 * bytes, its time and its storage each cost. An account that has not
 * turned it on has no record here; what its transactions cost is told to
 * its own client as it happens and kept there.
 */
export const fetchConsumedHistory = async (
    user: string,
    last = 200,
): Promise<ConsumptionEvent[]> => {
    const data = await graphqlAuth<{
        billedHistory: {
            edges: {
                node: {
                    block: BlockContext | null;
                    netBytes: string | number;
                    cpuMs: string | number;
                    diskBytes: string | number;
                    netCost: string;
                    cpuCost: string;
                    diskCost: string;
                };
            }[];
        };
    }>(
        explorer.virtualServer.graphql,
        `{ billedHistory(account: ${gqlString(user)}, last: ${last}) {
            edges { node {
                block { blockNum blockTime }
                netBytes cpuMs diskBytes netCost cpuCost diskCost
            } }
        } }`,
    );
    return data.billedHistory.edges
        .flatMap(({ node }) => {
            const at = {
                blockNum: node.block?.blockNum ?? null,
                blockTime: node.block?.blockTime ?? null,
            };
            const rows: ConsumptionEvent[] = [
                { ...at, resource: "NET", amount: Number(node.netBytes), unit: "bytes", cost: node.netCost },
                { ...at, resource: "CPU", amount: Number(node.cpuMs), unit: "ms", cost: node.cpuCost },
                { ...at, resource: "DISK", amount: Number(node.diskBytes), unit: "bytes", cost: node.diskCost },
            ];
            // (A transaction that wrote and freed nothing has no storage
            // line.)
            return rows.filter((row) => row.amount !== 0 || Number(row.cost) !== 0);
        })
        .reverse(); // newest first
};

// ---------------------------------------------------------------------------
// Tokens (tokens2, user-authorized)
// ---------------------------------------------------------------------------

export interface UserTokenBalance {
    id: number;
    balance: Quantity;
    /** `null` when the token has no symbol. */
    symbol: string | null;
    precision: number;
}

/** What the signed-in user can spend, a line per token they hold some of. */
export const fetchUserBalances = async (): Promise<UserTokenBalance[]> => {
    const lines = await callPluginFunction(
        explorer.tokens.getUserBalances,
        [],
    );
    return lines.map((line) => ({
        id: line.tokenId,
        symbol: line.symbol || null,
        precision: line.precision,
        balance: new Quantity(
            line.balance,
            line.precision,
            line.tokenId,
            line.symbol || null,
        ),
    }));
};
