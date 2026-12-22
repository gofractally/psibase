// The app's own client plugin (../../../client-plugin/api/src/lib.rs and
// src/live.rs), as the page uses it. A page reaches its own app's plugin
// and no other (Supervisor/DOCK-APPS.md): in the dock the call is carried
// by the dock to the network's one supervisor.
//
// The page is a VIEW of the plugin. Everything it SHOWS of the bridge is
// the answer of a live query (lib/live.ts, src/queries); what it DOES is
// one of the intents below. The wallet's keys are asked for by the
// `wallet_` methods (keys-plugin.ts reads the answers).
import { type ClientPluginState, clientPlugin } from "@psibase/common-lib";

/** A whole number of satoshis (or a request's number) as the plugin's JSON takes a 64-bit number: bare where JavaScript is exact, else its digits. */
export const u64Arg = (value: bigint): number | string => (value <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(value) : value.toString());

type VaultKey = { seed: string; path: number[]; tweak: string };

/** WHAT THE PAGE ASKS THE PLUGIN TO DO: its intents, and the wallet's keys. Nothing of the bridge is read by a call. */
type Methods = {
    deposit_address: { args: Record<string, never>; result: string };
    withdraw: { args: { address: string; amount: number | string; max_fee: number | string }; result: string };
    cancel: { args: { request: number | string }; result: string };
    // A person's own proof (lib/proofs.ts puts it together): hex text, as a Bitcoin server gives it.
    prove_deposit: { args: { headers: string[]; raw: string; block: string; siblings: string[]; position: number; vout: number }; result: string };
    bring_headers: { args: { headers: string[] }; result: string };
    prove_payout: { args: { headers: string[]; raw: string; block: string; siblings: string[]; position: number }; result: string };
    // Has the bridge fix the next batch's payment and ask its signers: anybody's to send once a withdrawal's batch is due.
    make_batch: { args: Record<string, never>; result: string };
    // Has the person's client ask them, once, whether this app may start batches in the background; whether that is on.
    ask_background: { args: Record<string, never>; result: boolean };
    // The wallet's keys (bytes are hex text here).
    wallet_status: { args: Record<string, never>; result: number };
    wallet_xpub: { args: { key: VaultKey }; result: string };
    wallet_sign: { args: { items: { kind: number; key: VaultKey; digest: string }[] }; result: string[] };
    wallet_names: { args: Record<string, never>; result: string[] };
    wallet_ticket: { args: { kind: number; seed: string }; result: string };
};

/** One answer of a live query, as the page's host hands it on: the answer's bytes are read by the query's own reader. */
export type LiveItem = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };

/** What lib/live.ts needs of a plugin: a live query, and when the session it was asked of is over. */
export interface LivePlugin {
    /** Opens a live query (the bytes of a prepared request); returns what lets go of it. */
    live(query: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
}

let plugin: ReturnType<typeof clientPlugin<Methods>> | undefined;
/** The app's own client plugin: made when first asked for. */
export const bridgePlugin = () => (plugin ??= clientPlugin<Methods>());
