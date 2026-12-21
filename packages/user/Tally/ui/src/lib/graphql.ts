import { z } from "zod";

import { graphql } from "@shared/lib/graphql";
import { graphqlAuth } from "@shared/lib/graphql/graphql-auth";
import { AuthorizedGraphqlPlugin } from "@shared/lib/plugins/authorized-graphql-plugin";
import { zAccountNumber } from "@shared/lib/schemas/account";

import { PPM_SCALE, TALLY_SERVICE } from "./constants";

const zAsset = z.object({
    id: z.number(),
    symbol: z.string(),
    precision: z.number(),
    description: z.string(),
});

const zBookAuth = z.object({
    debtor: z.string(),
    creditor: z.string(),
    assetId: z.number(),
    remaining: z.string(),
    expiresAt: z.number(),
});

const zCreditLine = z.object({
    creditor: z.string(),
    debtor: z.string(),
    assetId: z.number(),
    limit: z.string(),
    depleteOnDebit: z.boolean(),
    exposure: z.string(),
    /// When depleting; "0" on revolving lines.
    remaining: z.string(),
});

/** What `debtor` owes `creditor` in `assetId`. One row per pair direction. */
const zObligation = z.object({
    creditor: z.string(),
    debtor: z.string(),
    assetId: z.number(),
    amount: z.string(),
});

const zNettingSetting = z.object({
    assetId: z.number(),
    counterparty: z.string(),
    isGlobal: z.boolean(),
    allowed: z.boolean(),
});

const zSettlementOpportunity = z.object({
    assetId: z.number(),
    // Unlike a path quote, settle takes the human decimal unchanged.
    amount: z
        .string()
        .regex(/^\d+(?:\.\d+)?$/)
        .regex(/[1-9]/),
    settlement: z.string().min(1),
    expiresAt: z.number().int(),
});

const zForwardOffer = z.object({
    poster: z.string(),
    nextHop: z.string(),
    assetId: z.number(),
    feeFixed: z.string(),
    feePpm: z.number(),
    expiresAt: z.number(),
    isGlobal: z.boolean(),
    allowUnknown: z.boolean(),
});

export const CLAIM_SIDE_BUY = 1;
export const CLAIM_SIDE_SELL = 2;

const zClaimOffer = z.object({
    poster: z.string(),
    debtor: z.string(),
    assetId: z.number(),
    side: z.number(),
    feeFixed: z.string(),
    feePpm: z.number(),
    remaining: z.string(),
    expiresAt: z.number(),
    isGlobal: z.boolean(),
    isBuy: z.boolean(),
    isSell: z.boolean(),
});

const zCashQuote = z.object({
    poster: z.string(),
    assetId: z.number(),
    tokenId: z.number(),
    isOut: z.boolean(),
    feeFixed: z.string(),
    fxRate: z.string(),
    remaining: z.string(),
    expiresAt: z.number(),
});

const zCashVault = z.object({
    poster: z.string(),
    tokenId: z.number(),
    balance: z.string(),
});

const zPoolFeePpm = z.number().int().nonnegative().lt(PPM_SCALE);

const zTallyRelay = z.object({
    owner: z.string(),
    assetLo: z.number(),
    assetHi: z.number(),
    reserveLo: z.string(),
    reserveHi: z.string(),
    feePpm: zPoolFeePpm,
});

const zTokenRelay = z.object({
    owner: z.string(),
    assetId: z.number(),
    tokenId: z.number(),
    reserveTally: z.string(),
    tokenReserve: z.string(),
    feePpm: zPoolFeePpm,
});

const zFxOffer = z.object({
    poster: z.string(),
    fromAsset: z.number(),
    toAsset: z.number(),
    posterIsCreditor: z.boolean(),
    feeFixed: z.string(),
    fxRate: z.string(),
    remaining: z.string(),
    expiresAt: z.number(),
    /** Creditor side only: settles debt already owed, never opens a trade. */
    rebookOnly: z.boolean().default(false),
});

const zPayRequest = z.object({
    id: z.number(),
    groupId: z.number().int().nullable(),
    kind: z.number(),
    poster: z.string(),
    counterparty: z.string(),
    assetId: z.number(),
    amount: z.string(),
    remaining: z.string(),
    memo: z.string(),
    expiresAt: z.number(),
    createdAt: z.number(),
});

const zPayAuth = z.object({
    id: z.number(),
    payer: z.string(),
    payee: z.string(),
    assetId: z.number(),
    amount: z.string(),
    maxSpend: z.string(),
    periodSeconds: z.number(),
    nextDue: z.number(),
    endsAt: z.number(),
});

export const REQUEST_INVOICE = 1;
export const REQUEST_PLEASE_BOOK = 2;

const zTallyInvite = z.object({
    id: z.number(),
    inviter: z.string(),
    assetId: z.number(),
    limit: z.string(),
    depleteOnDebit: z.boolean(),
    createdAt: z.number(),
    expiry: z.number(),
    claimedBy: z.string().nullish(),
    /** What the inviter will owe the claimee, booked at the claim. */
    deposit: z.string().default("0"),
});

const zActivity = z.object({
    /** The history row's own id. Unique per row, so it keys a list and spots new rows. */
    id: z.string().optional(),
    account: z.string(),
    counterparty: z.string(),
    assetId: z.number(),
    kind: z.string(),
    amount: z.string(),
    netted: z.string(),
    otherAssetId: z.number(),
    actor: z.string(),
    requestId: z.number().optional(),
    memo: z.string().optional(),
    blockTime: z.string().optional(),
    /**
     * Set only on a row the UI builds by merging the two hops of a payment
     * you forwarded. The chain never sends it.
     */
    forwarded: z
        .object({
            inAmount: z.string(),
            inAssetId: z.number(),
            outAmount: z.string(),
            outAssetId: z.number(),
            /** Who you forwarded it on to. */
            next: z.string(),
            /** What you kept. Unset when the currency changed, so it can't be told. */
            fee: z.string().optional(),
        })
        .optional(),
});

export type Asset = z.infer<typeof zAsset>;
export type BookAuth = z.infer<typeof zBookAuth>;
export type CreditLine = z.infer<typeof zCreditLine>;
export type Obligation = z.infer<typeof zObligation>;
export type NettingSetting = z.infer<typeof zNettingSetting>;
export type SettlementOpportunity = z.infer<typeof zSettlementOpportunity>;
export type ForwardOffer = z.infer<typeof zForwardOffer>;
export type ClaimOffer = z.infer<typeof zClaimOffer>;
/** @deprecated use ClaimOffer */
export type BuyClaimOffer = ClaimOffer;
export type CashQuote = z.infer<typeof zCashQuote>;
export type CashVault = z.infer<typeof zCashVault>;
export type TallyRelay = z.infer<typeof zTallyRelay>;
export type TokenRelay = z.infer<typeof zTokenRelay>;
export type FxOffer = z.infer<typeof zFxOffer>;
export type PayRequest = z.infer<typeof zPayRequest>;
export type PayAuth = z.infer<typeof zPayAuth>;
export type TallyInvite = z.infer<typeof zTallyInvite>;
export type ActivityEvent = z.infer<typeof zActivity>;

/** Tally's `authorized.graphql`. The host adds the signed-in user's token. */
export const tallyAuthorized = new AuthorizedGraphqlPlugin(TALLY_SERVICE);

/** Public marketplace data: assets, offers, IOU pools. No sign-in needed. */
const gql = <T>(query: string) => graphql<T>(query, { service: TALLY_SERVICE });

/**
 * Private data: your lines, balances, routing fees, requests, repeating
 * payments, invites, token pools and history. The query service only answers a signed-in
 * caller, and only with rows the caller is a party to.
 */
const gqlAuth = <T>(query: string) =>
    graphqlAuth<T>(tallyAuthorized.authorized.graphql, query);

/** Whether the service has a routing key. Public: needs no sign-in. */
export async function fetchRoutingReady(): Promise<boolean> {
    const data = await gql<{ routingReady: boolean }>(`{ routingReady }`);
    return data.routingReady;
}

export async function fetchAssets(): Promise<Asset[]> {
    const data = await gql<{ assets: Asset[] }>(
        `{ assets { id symbol precision description } }`,
    );
    return zAsset
        .array()
        .parse(data.assets)
        .map((a) => ({
            ...a,
            symbol: a.symbol.toUpperCase(),
        }));
}

const bookAuthFields = `debtor creditor assetId remaining expiresAt`;

export async function fetchBookAuths(account: string): Promise<BookAuth[]> {
    const data = await gqlAuth<{ bookAuths: BookAuth[] }>(
        `{ bookAuths(account: "${account}") { ${bookAuthFields} } }`,
    );
    return zBookAuth.array().parse(data.bookAuths);
}

export async function fetchCreditLines(account: string): Promise<CreditLine[]> {
    const data = await gqlAuth<{ creditLines: CreditLine[] }>(
        `{ creditLines(account: "${account}") {
            creditor debtor assetId limit depleteOnDebit exposure remaining
        } }`,
    );
    return zCreditLine.array().parse(data.creditLines);
}

const forwardOfferFields = `poster nextHop assetId feeFixed feePpm expiresAt isGlobal allowUnknown`;

export async function fetchObligations(account: string): Promise<Obligation[]> {
    const data = await gqlAuth<{ obligations: Obligation[] }>(
        `{ obligations(account: "${account}") {
            creditor debtor assetId amount
        } }`,
    );
    return zObligation.array().parse(data.obligations);
}

export async function fetchNettingSettings(): Promise<NettingSetting[]> {
    const data = await gqlAuth<{ nettingSettings: NettingSetting[] }>(
        `{ nettingSettings { assetId counterparty isGlobal allowed } }`,
    );
    return zNettingSetting.array().parse(data.nettingSettings);
}

export async function fetchSettlementOpportunities(
    assetId: number,
): Promise<SettlementOpportunity[]> {
    const data = await gqlAuth<{
        settlementOpportunities: SettlementOpportunity[];
    }>(
        `{ settlementOpportunities(assetId: ${assetId}) {
            assetId amount settlement expiresAt
        } }`,
    );
    return zSettlementOpportunity.array().parse(data.settlementOpportunities);
}

export async function fetchForwardOffers(
    account: string,
): Promise<ForwardOffer[]> {
    const data = await gqlAuth<{ forwardOffers: ForwardOffer[] }>(
        `{ forwardOffers(poster: "${account}") { ${forwardOfferFields} } }`,
    );
    return zForwardOffer.array().parse(data.forwardOffers);
}

export async function fetchClaimOffers(account: string): Promise<ClaimOffer[]> {
    const data = await gql<{ claimOffers: ClaimOffer[] }>(
        `{ claimOffers(poster: "${account}") {
            poster debtor assetId side feeFixed feePpm remaining expiresAt
            isGlobal isBuy isSell
        } }`,
    );
    return zClaimOffer.array().parse(data.claimOffers);
}

export async function fetchBuyClaimOffers(
    account: string,
): Promise<ClaimOffer[]> {
    const all = await fetchClaimOffers(account);
    return all.filter((o) => o.isBuy);
}

const inviteFields = `id inviter assetId limit depleteOnDebit createdAt expiry claimedBy deposit`;

export async function fetchInvites(inviter: string): Promise<TallyInvite[]> {
    const data = await gqlAuth<{ invites: TallyInvite[] }>(
        `{ invites(inviter: "${inviter}") { ${inviteFields} } }`,
    );
    return zTallyInvite.array().parse(data.invites);
}

export async function fetchInvite(id: number): Promise<TallyInvite | null> {
    const data = await gql<{ invite: TallyInvite | null }>(
        `{ invite(id: ${id}) { ${inviteFields} } }`,
    );
    return data.invite === null || data.invite === undefined
        ? null
        : zTallyInvite.parse(data.invite);
}

export async function fetchRequests(account: string): Promise<PayRequest[]> {
    const data = await gqlAuth<{ requests: PayRequest[] }>(
        `{ requests(account: "${account}") {
            id groupId kind poster counterparty assetId amount remaining memo
            expiresAt createdAt
        } }`,
    );
    return zPayRequest.array().parse(data.requests);
}

const payAuthFields = `id payer payee assetId amount maxSpend periodSeconds nextDue endsAt`;

export async function fetchPayAuths(account: string): Promise<PayAuth[]> {
    const data = await gqlAuth<{ payAuths: PayAuth[] }>(
        `{ payAuths(account: "${account}") { ${payAuthFields} } }`,
    );
    return zPayAuth.array().parse(data.payAuths);
}

const cashQuoteFields = `poster assetId tokenId isOut feeFixed fxRate remaining expiresAt`;

export async function fetchCashQuotes(poster: string): Promise<CashQuote[]> {
    const data = await gql<{ cashQuotes: CashQuote[] }>(
        `{ cashQuotes(poster: ${JSON.stringify(poster.trim())}) { ${cashQuoteFields} } }`,
    );
    return zCashQuote.array().parse(data.cashQuotes);
}

const tallyRelayFields = `owner assetLo assetHi reserveLo reserveHi feePpm`;

export async function fetchTallyRelays(owner?: string): Promise<TallyRelay[]> {
    const arg = owner?.trim() ? `(owner: "${owner.trim()}")` : "";
    const data = await gql<{ tallyRelays: TallyRelay[] }>(
        `{ tallyRelays${arg} { ${tallyRelayFields} } }`,
    );
    return zTallyRelay.array().parse(data.tallyRelays);
}

const tokenRelayFields = `owner assetId tokenId reserveTally tokenReserve feePpm`;

export async function fetchTokenRelays(owner: string): Promise<TokenRelay[]> {
    const data = await gqlAuth<{ tokenRelays: TokenRelay[] }>(
        `{ tokenRelays(owner: ${JSON.stringify(owner)}) { ${tokenRelayFields} } }`,
    );
    return zTokenRelay.array().parse(data.tokenRelays);
}

export async function fetchCashVault(poster: string): Promise<CashVault[]> {
    const data = await gql<{ cashVault: CashVault[] }>(
        `{ cashVault(poster: "${poster}") { poster tokenId balance } }`,
    );
    return zCashVault.array().parse(data.cashVault);
}

const MAX_SELL_POOLS = 4;
const zPositiveRaw = z.string().regex(/^0*[1-9]\d*$/);
const zTokenSwapLeg = z.object({
    owner: zAccountNumber,
    tokens: zPositiveRaw,
    owed: zPositiveRaw,
});
export type TokenSwapLeg = z.infer<typeof zTokenSwapLeg>;

const zTokenSwapPlan = z.object({
    sell: z.boolean(),
    route: z.string().min(1).nullable(),
    hopCount: z.number().int().nonnegative(),
    amountIn: zPositiveRaw,
    owed: zPositiveRaw,
    tokens: zPositiveRaw,
    owner: zAccountNumber.nullable(),
    legs: zTokenSwapLeg.array().max(MAX_SELL_POOLS),
});

/** Raw totals. Only direct split sales have legs. Owners are for signing only. */
export type TokenSwapPlanResult = z.infer<typeof zTokenSwapPlan>;

const zTokenSwapPair = z.object({
    assetId: z.number(),
    tokenId: z.number(),
});
export type TokenSwapPair = z.infer<typeof zTokenSwapPair>;

/** IOU and token pairs some pool swaps. No owners: the plan picks the pool. */
export async function fetchTokenSwapPairs(): Promise<TokenSwapPair[]> {
    const data = await gqlAuth<{ tokenSwapPairs: TokenSwapPair[] }>(
        `{ tokenSwapPairs { assetId tokenId } }`,
    );
    return zTokenSwapPair.array().parse(data.tokenSwapPairs);
}

/** `amount` is a human decimal: the IOU when buying, tokens when selling. */
export async function fetchTokenSwapPlan(
    assetId: number,
    tokenId: number,
    amount: string,
    sell: boolean,
    maxHops: number,
): Promise<TokenSwapPlanResult> {
    const pools = sell ? `, maxPools: ${MAX_SELL_POOLS}` : "";
    const data = await gqlAuth<{ tokenSwapPlan: TokenSwapPlanResult }>(
        `{ tokenSwapPlan(assetId: ${assetId}, tokenId: ${tokenId}, amount: ${JSON.stringify(amount)}, sell: ${sell}, maxHops: ${maxHops}${pools}) {
            sell route hopCount amountIn owed tokens owner
            legs { owner tokens owed }
        } }`,
    );
    const result = zTokenSwapPlan.safeParse(data.tokenSwapPlan);
    if (!result.success || result.data.sell !== sell) {
        throw new Error("Invalid swap quote. Try again.");
    }
    return result.data;
}

/** Tokens in your own wallet, as a human decimal. Only you may ask. */
export async function fetchWalletBalance(
    account: string,
    tokenId: number,
): Promise<string> {
    const data = await gqlAuth<{ walletBalance: string }>(
        `{ walletBalance(account: ${JSON.stringify(account)}, tokenId: ${tokenId}) }`,
    );
    return z.string().parse(data.walletBalance);
}

export async function fetchPendingTokenBalance(
    account: string,
    tokenId: number,
): Promise<string> {
    const data = await gqlAuth<{ pendingTokenBalance: string }>(
        `{ pendingTokenBalance(account: ${JSON.stringify(account)}, tokenId: ${tokenId}) }`,
    );
    return z.string().parse(data.pendingTokenBalance);
}

export async function fetchTokenPrecision(tokenId: number): Promise<number> {
    const data = await gql<{ tokenPrecision: number }>(
        `{ tokenPrecision(tokenId: ${tokenId}) }`,
    );
    return z.number().parse(data.tokenPrecision);
}

export async function fetchFxOffers(account: string): Promise<FxOffer[]> {
    const data = await gql<{ fxOffers: FxOffer[] }>(
        `{ fxOffers(poster: "${account}") {
            poster fromAsset toAsset posterIsCreditor feeFixed fxRate remaining expiresAt
            rebookOnly
        } }`,
    );
    return zFxOffer.array().parse(data.fxOffers);
}

const activityNodeFields = `
    account
    counterparty
    assetId
    kind
    amount
    netted
    otherAssetId
    actor
    requestId
    memo
    block { blockTime }
`;

function parseActivityConnection(data: {
    activity?: {
        edges?: {
            cursor?: string;
            node: {
                account: string;
                counterparty: string;
                assetId: number | string;
                kind: string;
                amount: string;
                netted: string;
                otherAssetId: number | string;
                actor: string;
                requestId?: number | string;
                memo?: string;
                block?: { blockTime?: string | null } | null;
            } | null;
        }[];
    };
}): ActivityEvent[] {
    // `last` is Relay chronological (oldest of the page first). Newest on top.
    return (data.activity?.edges ?? [])
        .flatMap((e) => (e.node ? [{ id: e.cursor, n: e.node }] : []))
        .map(({ id, n }) =>
            zActivity.parse({
                id: id || undefined,
                account: n.account,
                counterparty: n.counterparty,
                assetId: Number(n.assetId),
                kind: n.kind,
                amount: n.amount,
                netted: n.netted,
                otherAssetId: Number(n.otherAssetId),
                actor: n.actor,
                requestId: n.requestId === undefined ? 0 : Number(n.requestId),
                memo: n.memo ?? "",
                blockTime: n.block?.blockTime ?? undefined,
            }),
        )
        .reverse();
}

export async function fetchActivity(
    account: string,
    counterparty: string,
    assetId: number,
): Promise<ActivityEvent[]> {
    const data = await gqlAuth<{
        activity: {
            edges: {
                node: {
                    account: string;
                    counterparty: string;
                    assetId: number | string;
                    kind: string;
                    amount: string;
                    netted: string;
                    otherAssetId: number | string;
                    actor: string;
                    requestId?: number | string;
                    memo?: string;
                    block?: { blockTime?: string | null } | null;
                } | null;
            }[];
        };
    }>(
        `{ activity(account: "${account}", counterparty: "${counterparty}", assetId: ${assetId}, last: 50) {
            edges { cursor node { ${activityNodeFields} } }
        } }`,
    );
    return parseActivityConnection(data);
}

/** Activity with one counterparty, all assets, newest first. */
export async function fetchActivityWith(
    account: string,
    counterparty: string,
    last = 200,
): Promise<ActivityEvent[]> {
    const data = await gqlAuth<{
        activity: {
            edges: {
                node: {
                    account: string;
                    counterparty: string;
                    assetId: number | string;
                    kind: string;
                    amount: string;
                    netted: string;
                    otherAssetId: number | string;
                    actor: string;
                    requestId?: number | string;
                    memo?: string;
                    block?: { blockTime?: string | null } | null;
                } | null;
            }[];
        };
    }>(
        `{ activity(account: "${account}", counterparty: "${counterparty}", last: ${last}) {
            edges { cursor node { ${activityNodeFields} } }
        } }`,
    );
    return parseActivityConnection(data);
}

/** All activity for `account`, newest first. */
export async function fetchActivityFeed(
    account: string,
    last = 200,
): Promise<ActivityEvent[]> {
    const data = await gqlAuth<{
        activity: {
            edges: {
                node: {
                    account: string;
                    counterparty: string;
                    assetId: number | string;
                    kind: string;
                    amount: string;
                    netted: string;
                    otherAssetId: number | string;
                    actor: string;
                    requestId?: number | string;
                    memo?: string;
                    block?: { blockTime?: string | null } | null;
                } | null;
            }[];
        };
    }>(
        `{ activity(account: "${account}", last: ${last}) {
            edges { cursor node { ${activityNodeFields} } }
        } }`,
    );
    return parseActivityConnection(data);
}
