// The app's own client plugin (../../../client-plugin/api/src/lib.rs), as
// the page uses it. A page reaches its own app's plugin and no other
// (Supervisor/DOCK-APPS.md): in the dock the call is carried by the dock to
// the network's one supervisor.
//
// The page is a VIEW of the plugin. Everything it SHOWS is the answer of a
// live query (live.ts, ../queries); what it DOES is one of the four intents
// below, as the account it shows. Nothing is read by a call: the two that
// answer an Ethereum call say it from what the plugin holds.
import type { ClientPluginState } from "@psibase/common-lib";

/** A whole number of units (or a request's or a batch's number) as the plugin's JSON takes a 64-bit number: bare where JavaScript is exact, else its digits. */
export const u64Arg = (value: bigint): number | string => (value <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(value) : value.toString());

/** A transaction for the person's own Ethereum wallet, as the plugin says it: a 64-bit number is its digits, bytes are hex. */
export type EthCall = {
    /** The Ethereum network it is for. */
    chain_id: string | number;
    /** The contract called (40 hex digits, no `0x`). */
    to: string;
    /** The ETH sent with it, in wei, as digits. */
    value_wei: string;
    /** The call's data (hex). */
    data: string;
    /** What it does, in the plugin's words. */
    text: string;
};

/** WHAT THE PAGE ASKS THE PLUGIN TO DO: its intents. Each of the first two answers the id of the transaction that was applied. */
export type Methods = {
    withdraw: { args: { address: string; amount: number | string }; result: string };
    cancel: { args: { request: number | string }; result: string };
    deposit_call: { args: { amount: number | string }; result: EthCall };
    batch_call: { args: { nonce: number | string }; result: EthCall };
};

/** One answer of a live query, as the page's host hands it on: the answer's bytes are read by the query's own reader. */
export type LiveItem = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };

/** What live.ts needs of a plugin: a live query, and when the session it was asked of is over. */
export interface LivePlugin {
    /** Opens a live query (the bytes of a prepared request); returns what lets go of it. */
    live(query: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
}

/** What the page needs of the plugin: its live queries, and its intents as one account. */
export interface EthPlugin extends LivePlugin {
    callAs<K extends keyof Methods>(account: string | null, method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]>;
}

// ---- the intents, as the page sends them ----

/** Asks the bridge to pay `units` to the Ethereum address as the person typed it: the plugin reads the address, and refuses what is not one in its own words. */
export const moveOut = (plugin: EthPlugin, account: string, address: string, units: bigint) => plugin.callAs(account, "withdraw", { address, amount: u64Arg(units) });

/** Cancels the account's withdrawal `request`. */
export const cancelMoveOut = (plugin: EthPlugin, account: string, request: bigint) => plugin.callAs(account, "cancel", { request: u64Arg(request) });

/** The deposit of `units` for the account, as a call for the person's own Ethereum wallet. Nothing is sent. */
export const depositCall = (plugin: EthPlugin, account: string, units: bigint) => plugin.callAs(account, "deposit_call", { amount: u64Arg(units) });

/** The call that executes batch `nonce` on the vault, from what the plugin holds of it. Nothing is sent. */
export const batchCall = (plugin: EthPlugin, account: string | null, nonce: bigint) => plugin.callAs(account, "batch_call", { nonce: u64Arg(nonce) });

/** Why a call was not done, in the words it was refused with. */
export const refusalOf = (error: unknown): string => (error as Error | null)?.message || String(error);
