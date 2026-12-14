// The BRIDGE half of the app: bitcoin that three signers hold (two of them
// must sign), which is a token on this psibase network. Everything of it is
// on the chain and comes through the app's own client plugin
// (../../client-plugin), as the signed-in account: this page fetches
// nothing of the chain itself and builds no transaction.
//
// What joins the two halves is here: a deposit is a payment the WALLET
// made to the account's deposit address, so the deposits "in progress" are
// read from the wallet's own history, and a withdrawal is paid to an
// address of the wallet's.
//
// (Pure: the types and what the page makes of them. The plugin itself is
// reached in bridge-plugin.ts.)
import type { NetworkId } from "./bitcoin/networks";
import type { WalletTx } from "./bitcoin/scan";

// ---- the plugin's interface (client-plugin/api/src/lib.rs) ----
// Amounts are whole satoshis as digits; bytes are hex text in JSON.

export interface Bridge {
    ready: boolean;
    /** As the Bitcoin relay names it: `bitcoin`, `signet` or `regtest`. */
    network: string;
    token: number;
    paused: boolean;
    reason: string;
    required: number;
    relay_height: number;
    relay_time: number;
    relay_paused: boolean;
    min_deposit: string;
    min_withdrawal: string;
    service_fee: string;
    deposit_fee_bps: number;
}

export interface Withdrawal {
    id: string;
    address: string;
    amount: string;
    max_fee: string;
    service_fee: string;
    status: number;
    batch: number;
    signed: number;
    txid: string;
    can_cancel: boolean;
}

export interface Overview {
    user: string;
    bridge: Bridge;
    mine: {
        held: string;
        addresses: { index: number; address: string }[];
        withdrawals: Withdrawal[];
    };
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

/**
 * Of those payments, the ones the bridge has not credited yet. `credited`
 * is the bridge's word for each, in the same order; a payment it has not
 * been asked about is still in progress.
 */
export const depositsInProgress = (payments: DepositPayment[], credited: boolean[] | undefined) =>
    payments.filter((_, i) => credited?.[i] !== true);

/** "3 of 6 confirmations": how far a deposit is, of what the bridge needs. */
export const depositProgressText = (confirmations: number, required: number) =>
    confirmations >= required
        ? `${required} of ${required} confirmations, waiting for its proof here`
        : `${confirmations} of ${required} confirmations`;

/** "batch 12, signed 2 of 3": how far a withdrawal is. */
export const withdrawalProgressText = (w: Pick<Withdrawal, "status" | "batch" | "signed">) =>
    w.status === 1
        ? `batch ${w.batch}, signed ${Math.min(w.signed, 3)} of 3`
        : w.status === 0
            ? "waiting for the next batch"
            : "waiting until the bridge can pay it";

/** "Bitcoin block 91,204, 4 minutes ago" */
export const relayText = (bridge: Pick<Bridge, "relay_height" | "relay_time">, ago: (seconds: number) => string) =>
    `Bitcoin block ${bridge.relay_height.toLocaleString("en")}${bridge.relay_time ? `, ${ago(bridge.relay_time)}` : ""}`;

/** What the relay calls a Bitcoin network, as the page names it. */
export const bridgeNetworkName = (relayName: string) =>
    relayName === "bitcoin" ? "Bitcoin" : relayName === "signet" ? "Signet" : relayName === "regtest" ? "Regtest" : relayName;

/** Whether the wallet is looking at the Bitcoin network the bridge holds its bitcoin on. */
export const onBridgeNetwork = (wallet: NetworkId, bridge: NetworkId | undefined) => bridge !== undefined && wallet === bridge;

/** The most the account will pay in network fees for a withdrawal, unless it says otherwise: 0.0001. */
export const DEFAULT_MAX_FEE = 10_000n;
