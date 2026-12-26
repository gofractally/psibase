// The app's own client plugin (../../../client-plugin/api/src/lib.rs), as
// the page uses it. A page reaches its own app's plugin and no other
// (Supervisor/DOCK-APPS.md): in the dock the call is carried by the dock to
// the network's one supervisor.
//
// The page is a VIEW of the plugin. Everything it SHOWS is the answer of a
// live query (live.ts, ../queries); what it DOES is one of the intents
// below, as the account it shows. Of the bridge's, nothing is read by a
// call: those that answer an Ethereum call say it from what the plugin
// holds. A coin is named to the plugin by its token, as the plugin said it. The wallet's are the plugin's own doors to the vault and to an
// Ethereum node: the page asks neither itself.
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

/** What a contract says of itself (`wallet_token`): a stranger's words. */
export type TokenSaid = { contract: string; symbol: string; name: string; decimals: number | null };

/** What a send would cost now (`wallet_quote`): a 64-bit number is a number or its digits, an amount is hex (32 bytes, the big end first). */
export type Quote = {
    from: string;
    coin: string;
    to: string;
    amount: string;
    nonce: number | string;
    estimate: number | string;
    gas: number | string;
    base_fee: number | string;
    tip: number | string;
    max_fee: number | string;
    /** What Ethereum's fee is likely to be, in wei. */
    fee: string;
    /** The most it can be, in wei. */
    fee_most: string;
    /** The Ethereum node that said it. */
    server: string;
};

/** A send, as the two intents take it: addresses as 40 hex digits (`to` as the person typed it: the plugin reads it), the amount as 64 hex digits. */
export type SendArgs = { from: string; coin: string; to: string; amount: string };

/** A move in from the wallet, as the two intents take it: the address sending (40 hex digits), the coin's token here, and how much in the bridge's units. */
export type MoveInArgs = { from: string; token: number; units: number | string };

/** One Ethereum transaction of a move in, as the review lists it (`movein_quote`). */
export type MoveInTx = {
    /** What it does, in the plugin's words. */
    text: string;
    /** The contract called (40 hex digits). */
    to: string;
    nonce: number | string;
    gas: number | string;
    /** The most Ethereum's fee for it can be, in wei (hex, 32 bytes). */
    fee_most: string;
};

/** The review of a move in (`movein_quote`): every Ethereum transaction the press sends, in order, their fees, and the bridge's fee. */
export type MoveInReview = {
    from: string;
    token: number;
    units: number | string;
    /** The amount in the coin's smallest part (hex, 32 bytes). */
    amount: string;
    txs: MoveInTx[];
    /** The most Ethereum's fees can be together, in wei (hex, 32 bytes). */
    fee_most: string;
    max_fee: number | string;
    /** The bridge's fee, the part of it that goes to whoever brings the deposit over, and what is credited: in the bridge's units. */
    bridge_fee: number | string;
    publisher_part: number | string;
    credited: number | string;
    /** Another fee is announced: from when it applies (seconds since 1970; 0: none is), and what is credited if the deposit is brought over from then on. */
    next_fee_at: number | string;
    next_credited: number | string;
    /** The Ethereum node that said it. */
    server: string;
};

/** A ticket's kind (`wallet_ticket`). */
export const SHOW_PHRASE = 1;
export const BRING_IN_PHRASE = 2;

type Nothing = Record<string, never>;

/** WHAT THE PAGE ASKS THE PLUGIN TO DO: its intents. Each of the first two answers the id of the transaction that was applied. */
export type Methods = {
    withdraw: { args: { token: number; address: string; amount: number | string }; result: string };
    cancel: { args: { request: number | string }; result: string };
    deposit_call: { args: { token: number; amount: number | string }; result: EthCall };
    approve_call: { args: { token: number; amount: number | string }; result: EthCall };
    register_call: { args: { contract: string }; result: EthCall };
    batch_call: { args: { nonce: number | string }; result: EthCall };
    claim_call: { args: { token: number; recipient: string }; result: EthCall };
    // The account's own Ethereum wallet. The first six are the only calls that reach the vault or an Ethereum node.
    wallet_open: { args: { seed: string; more: number }; result: unknown };
    wallet_read: { args: Nothing; result: unknown };
    wallet_token: { args: { contract: string }; result: TokenSaid };
    wallet_quote: { args: SendArgs; result: Quote };
    wallet_send: { args: SendArgs; result: string };
    wallet_ticket: { args: { kind: number }; result: string };
    wallet_add_token: { args: { contract: string }; result: unknown };
    wallet_remove_token: { args: { contract: string }; result: unknown };
    servers_pick: { args: { address: string }; result: unknown };
    servers_own: { args: { address: string }; result: unknown };
    servers_next: { args: { on: boolean }; result: unknown };
    // A deposit the person brings over themselves. `movein_quote` and the reads ask an Ethereum node (and a beacon node); `movein_send` asks the vault too; `deposit_bring` publishes on this network.
    movein_quote: { args: MoveInArgs; result: MoveInReview };
    movein_send: { args: MoveInArgs; result: string };
    deposit_add: { args: { hash: string }; result: unknown };
    deposit_read: { args: Nothing; result: unknown };
    deposit_bring: { args: { hash: string }; result: string[] };
    deposit_forget: { args: { hash: string }; result: unknown };
    beacons_pick: { args: { address: string }; result: unknown };
    beacons_own: { args: { address: string }; result: unknown };
    beacons_next: { args: { on: boolean }; result: unknown };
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

/** Asks the bridge to pay `units` of the coin `token` to the Ethereum address as the person typed it: the plugin reads the address, and refuses what is not one in its own words. */
export const moveOut = (plugin: EthPlugin, account: string, token: number, address: string, units: bigint) => plugin.callAs(account, "withdraw", { token, address, amount: u64Arg(units) });

/** Cancels the account's withdrawal `request`. */
export const cancelMoveOut = (plugin: EthPlugin, account: string, request: bigint) => plugin.callAs(account, "cancel", { request: u64Arg(request) });

/** The deposit of `units` of the coin `token` for the account, as a call for the person's own Ethereum wallet. Nothing is sent. */
export const depositCall = (plugin: EthPlugin, account: string, token: number, units: bigint) => plugin.callAs(account, "deposit_call", { token, amount: u64Arg(units) });

/** The call that allows the vault to take `units` of the coin `token`: what a coin's deposit needs first. Nothing is sent. */
export const approveCall = (plugin: EthPlugin, account: string, token: number, units: bigint) => plugin.callAs(account, "approve_call", { token, amount: u64Arg(units) });

/** The vault's registration of the contract at `contract` (as the person typed it), as a call: what brings a coin over. Nothing is sent. */
export const registerCall = (plugin: EthPlugin, account: string, contract: string) => plugin.callAs(account, "register_call", { contract });

/** The call that sends on what the vault keeps of the coin `token` for `recipient` (40 hex digits). Nothing is sent. */
export const claimCall = (plugin: EthPlugin, account: string, token: number, recipient: string) => plugin.callAs(account, "claim_call", { token, recipient });

/** The call that executes batch `nonce` on the vault, from what the plugin holds of it. Nothing is sent. */
export const batchCall = (plugin: EthPlugin, account: string | null, nonce: bigint) => plugin.callAs(account, "batch_call", { nonce: u64Arg(nonce) });

// ---- the wallet's intents ----

/** ASKS THE VAULT (its state, its wallets) and shows the wallet `seed` (empty: the one shown before), with `more` addresses beyond those held. */
export const walletOpen = (plugin: EthPlugin, account: string, seed = "", more = 0) => plugin.callAs(account, "wallet_open", { seed, more });

/** READS ETHEREUM ONCE, from the node picked. Called when the person opens the wallet, comes back to it, or asks: never because time passed. */
export const walletRead = (plugin: EthPlugin, account: string) => plugin.callAs(account, "wallet_read", {});

/** What the contract at `contract` (as the person typed it) says of itself. */
export const walletToken = (plugin: EthPlugin, account: string, contract: string) => plugin.callAs(account, "wallet_token", { contract });

/** Puts the contract last asked about on the list of coins. */
export const walletAddToken = (plugin: EthPlugin, account: string, contract: string) => plugin.callAs(account, "wallet_add_token", { contract });

/** Takes a coin off the list. */
export const walletRemoveToken = (plugin: EthPlugin, account: string, contract: string) => plugin.callAs(account, "wallet_remove_token", { contract });

/** What a send would cost now. Nothing is signed. */
export const walletQuote = (plugin: EthPlugin, account: string, send: SendArgs) => plugin.callAs(account, "wallet_quote", send);

/** Sends exactly what was last quoted for these four; answers the transaction's hash. */
export const walletSend = (plugin: EthPlugin, account: string, send: SendArgs) => plugin.callAs(account, "wallet_send", send);

/** A ticket for the vault's own page: to show the phrase of the wallet shown, or to bring one in. */
export const walletTicket = (plugin: EthPlugin, account: string, kind: number) => plugin.callAs(account, "wallet_ticket", { kind });

/** The node asked first from now on. */
export const serversPick = (plugin: EthPlugin, account: string, address: string) => plugin.callAs(account, "servers_pick", { address });

/** The person's own node, as they typed it; empty: none. */
export const serversOwn = (plugin: EthPlugin, account: string, address: string) => plugin.callAs(account, "servers_own", { address });

/** Whether the next node is asked when one does not answer. */
export const serversNext = (plugin: EthPlugin, account: string, on: boolean) => plugin.callAs(account, "servers_next", { on });

// ---- a deposit the person brings over themselves ----

/** What moving `units` of the coin `token` in from the wallet's address `from` would send, and cost, now. Nothing is signed. */
export const moveInQuote = (plugin: EthPlugin, account: string, from: string, token: number, units: bigint) => plugin.callAs(account, "movein_quote", { from, token, units: u64Arg(units) });

/** Sends exactly what was last reviewed for these three, once: the vault signs each transaction. Answers the deposit's transaction hash. */
export const moveInSend = (plugin: EthPlugin, account: string, from: string, token: number, units: bigint) => plugin.callAs(account, "movein_send", { from, token, units: u64Arg(units) });

/** Follows a deposit sent from any wallet, by its Ethereum transaction's hash as the person typed it, and reads it. */
export const depositAdd = (plugin: EthPlugin, account: string, hash: string) => plugin.callAs(account, "deposit_add", { hash });

/** READS THE DEPOSITS THE PERSON FOLLOWS, ONCE. Called when the person opens the screen, comes back to it, or asks: never because time passed. */
export const depositRead = (plugin: EthPlugin, account: string) => plugin.callAs(account, "deposit_read", {});

/** PUBLISHES THE PROOF THAT IS READY for the deposit `hash`: the press "Bring it over". Answers the ids of the transactions applied. */
export const depositBring = (plugin: EthPlugin, account: string, hash: string) => plugin.callAs(account, "deposit_bring", { hash });

/** Takes a deposit off the list. */
export const depositForget = (plugin: EthPlugin, account: string, hash: string) => plugin.callAs(account, "deposit_forget", { hash });

/** The beacon node asked first from now on. */
export const beaconsPick = (plugin: EthPlugin, account: string, address: string) => plugin.callAs(account, "beacons_pick", { address });

/** The person's own beacon node, as they typed it; empty: none. */
export const beaconsOwn = (plugin: EthPlugin, account: string, address: string) => plugin.callAs(account, "beacons_own", { address });

/** Whether the next beacon node is asked when one does not answer. */
export const beaconsNext = (plugin: EthPlugin, account: string, on: boolean) => plugin.callAs(account, "beacons_next", { on });

/** Why a call was not done, in the words it was refused with. */
export const refusalOf = (error: unknown): string => (error as Error | null)?.message || String(error);
