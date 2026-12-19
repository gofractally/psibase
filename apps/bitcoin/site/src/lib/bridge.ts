// The BRIDGE half of the app: bitcoin that three signers hold (two of them
// must sign), which is a token on this psibase network. Everything of it is
// on the chain and comes through the app's own client plugin
// (../../client-plugin), as the signed-in account: this page fetches
// nothing of the chain itself and builds no transaction.
//
// What the page shows of it is the answer of ONE live query
// (src/queries/bridge.graphql), which the plugin answers again whenever it
// changes; the records below are that answer's, as the query's own reader
// types them (amounts are whole satoshis, as bigint).
//
// What joins the two halves is here: a deposit is a payment the WALLET
// made to the account's deposit address, so the deposits "in progress" are
// read from the wallet's own history, and a withdrawal is paid to an
// address of the wallet's.
//
// (Pure: the types and what the page makes of them. The plugin itself is
// reached in bridge-plugin.ts.)
import type { BridgeData } from "@/generated/bridge.pql";

import type { NetworkId } from "./bitcoin/networks";
import type { WalletTx } from "./bitcoin/scan";

/** The bridge, and the Bitcoin relay it reads. */
export type Bridge = NonNullable<BridgeData["bridge"]>;
/** What is the signed-in account's own at the bridge. */
export type Mine = NonNullable<BridgeData["mine"]>;
/** A withdrawal of the account's that is not settled yet. */
export type Withdrawal = Mine["withdrawals"][number];

/** Everything the page's Bridge part shows, as one answer: whose it is, the bridge, and what is the account's own. */
export interface Overview {
    user: string;
    bridge: Bridge;
    mine: Mine;
}

// ---- what the page makes of it ----

/** The most outputs the bridge is asked about at once (the plugin's bound). */
export const MAX_ASKED = 32;

/** A payment of the wallet's to one of the account's deposit addresses. */
export interface DepositPayment {
    txid: string;
    vout: number;
    sats: bigint;
    /** Bitcoin's confirmations of it so far; 0 while it waits for its first. */
    confirmations: number;
}

/**
 * The wallet's payments to the account's deposit addresses, newest first:
 * every output of the wallet's history that pays one of `addresses`. At
 * most `MAX_ASKED`, the newest.
 */
export const depositPayments = (history: WalletTx[], addresses: string[]): DepositPayment[] => {
    const mine = new Set(addresses);
    const found: DepositPayment[] = [];
    for (const tx of history)
        tx.outputs.forEach((out, vout) => {
            if (out.address !== undefined && mine.has(out.address))
                found.push({ txid: tx.txid, vout, sats: out.value, confirmations: tx.confirmations });
        });
    return found.slice(0, MAX_ASKED);
};

/** A payment as the bridge is asked about it: `<txid>:<index>`. */
export const outpointOf = (payment: Pick<DepositPayment, "txid" | "vout">) => `${payment.txid}:${payment.vout}`;

/**
 * Of those payments, the ones the bridge has not credited yet. `credited`
 * is the bridge's word for each, in the same order; a payment it has not
 * been asked about is still in progress.
 */
export const depositsInProgress = (payments: DepositPayment[], credited: readonly boolean[] | null | undefined) =>
    payments.filter((_, i) => credited?.[i] !== true);

/**
 * "3 of 6 confirmations": how far a deposit is, of what the bridge needs.
 * Once Bitcoin has made it deep enough, what is left is its proof here:
 * `proof` says how far that is (lib/proofs.ts `proofStateText`).
 */
export const depositProgressText = (confirmations: number, required: number, proof = "waiting for its proof here") =>
    confirmations >= required ? `${required} of ${required} confirmations, ${proof}` : `${confirmations} of ${required} confirmations`;

/**
 * "batch 12, signed 2 of 3": how far a withdrawal is. Once two have
 * signed, what is left is the account's own to do: `payout` says how far
 * that is (lib/proofs.ts `payoutStateText`).
 */
export const withdrawalProgressText = (w: Pick<Withdrawal, "status" | "batch" | "signed">, payout?: string, batch?: string) =>
    w.status === 1
        ? `batch ${w.batch}, signed ${Math.min(w.signed, 3)} of 3${payout && w.signed >= 2 ? `, ${payout}` : ""}`
        : w.status === 0
            ? `waiting for the next batch${batch ? `, ${batch}` : ""}`
            : "waiting until the bridge can pay it";

/** A withdrawal that waits for a batch, and from when (seconds since 1970) the bridge lets anybody have that batch made. */
export interface QueuedWithdrawal {
    id: bigint;
    due: number;
}

/** The account's withdrawals that wait for a batch, the oldest first. (One whose time the bridge did not say is not among them.) */
export const queuedWithdrawals = (withdrawals: readonly Pick<Withdrawal, "id" | "status" | "due">[]): QueuedWithdrawal[] =>
    withdrawals
        .filter((w) => w.status === 0 && BigInt(w.due) > 0n)
        .map((w) => ({ id: BigInt(w.id), due: Number(w.due) }))
        .sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));

/** A batch's payment that two of the three signers have signed: whole, and anybody's to send to Bitcoin. */
export interface SignedPayout {
    batch: number;
    /** The payment's id as Bitcoin shows it. */
    txid: string;
}

/** The account's payments out that are signed and not settled, one for each batch, the oldest batch first. */
export const signedPayouts = (withdrawals: readonly Pick<Withdrawal, "status" | "batch" | "signed" | "txid">[]): SignedPayout[] => {
    const byBatch = new Map<number, SignedPayout>();
    for (const w of withdrawals) if (w.status === 1 && w.signed >= 2 && w.txid) byBatch.set(w.batch, { batch: w.batch, txid: w.txid });
    return [...byBatch.values()].sort((a, b) => a.batch - b.batch);
};

/** "Bitcoin block 91,204, 4 minutes ago" */
export const relayText = (bridge: Pick<Bridge, "relayHeight" | "relayTime">, ago: (seconds: number) => string) =>
    `Bitcoin block ${bridge.relayHeight.toLocaleString("en")}${bridge.relayTime ? `, ${ago(bridge.relayTime)}` : ""}`;

/** "0.1%": a share in hundredths of a percent. */
export const shareText = (bps: number) => `${bps / 100}%`;

/**
 * "0.1% of the amount", and where another fee was announced: "0.1% of the
 * amount (0.25% from 14 March 2027)". `day` writes the announced fee's
 * first day.
 */
export const depositFeeText = (bridge: Pick<Bridge, "depositFeeBps" | "nextFeeBps" | "nextFeeAt">, day: (seconds: number) => string) =>
    bridge.nextFeeAt > 0n && bridge.nextFeeBps !== bridge.depositFeeBps
        ? `${shareText(bridge.depositFeeBps)} of the amount (${shareText(bridge.nextFeeBps)} from ${day(Number(bridge.nextFeeAt))})`
        : `${shareText(bridge.depositFeeBps)} of the amount`;

/**
 * The unit of what the bridge holds: the token's own symbol, in the small
 * letters this network writes a token in. The wallet's bitcoin is written
 * BTC (tBTC, sBTC, rBTC on a test network): the two are never the same word.
 */
export const BRIDGE_UNIT = "btc";

/** What the relay calls a Bitcoin network, as the page names it. */
export const bridgeNetworkName = (relayName: string) =>
    relayName === "bitcoin" ? "Bitcoin" : relayName === "signet" ? "Signet" : relayName === "regtest" ? "Regtest" : relayName;

/** Whether the wallet is looking at the Bitcoin network the bridge holds its bitcoin on. */
export const onBridgeNetwork = (wallet: NetworkId, bridge: NetworkId | undefined) => bridge !== undefined && wallet === bridge;

/** The most the account will pay in network fees for a withdrawal, unless it says otherwise: 0.0001. */
export const DEFAULT_MAX_FEE = 10_000n;
