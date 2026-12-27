import { isServiceMethod, serviceArgs, serviceResult } from "./service-wire";
import { list, record, utf8 } from "../../../../../../external/psio/js/src/types";
// The HOST of client plugins in a browser: what rust/clpsi/src/driver.rs is
// in a terminal. One `ClientHost` is ONE USER on one network: one broker
// (`supervisor.wasm`), one start of each app's `/client/client-plugin.wasm`, one
// event socket. Another account is another host; nothing is carried over.
//
// It has no policy of its own. Every message between a page, a plugin and
// another plugin goes through the broker, which decides. What is here is
// what the broker tells the host to do for a plugin (`hostCalls`):
//
//   query            the plugin's own service, over HTTP, as the user
//   subscribe        the same query on the event socket: its answer at a
//                    block, then that service's events from the next block
//   submit           a transaction, handed to whoever holds the user's key
//                    (`deps.submit`): the host never sees a key. Before
//                    that, THE CHECK (consent.ts) on its packed bytes.
//   load_fuel        the broker asks for the fuel app's plugin (and the
//                    wallet's, which it calls) before a transaction
//   table_*          the plugin's persistent tables (tables.ts)
//   sleep, present, dismiss, ask
//   background, background_ask, wake_at   sending with no press, for an
//                    app the person switched on (../../../BACKGROUND-SEND.md)
//
// and carrying what comes out for a page (`outside`) to the pages of that
// app. It runs wherever its `deps` can be given: in the supervisor's frame,
// in a SharedWorker, under a test. It touches no `window`, no storage and no
// credential except the token it is given to send to the node.
//
// RULES
//   - A page reaches its own app's plugin and no other: a channel is made
//     for an app, and the broker is called as that app's view.
//   - The token goes to the node (the socket's first message, a query's
//     header) and nowhere else; no page and no plugin is given it.
//   - Nothing is shown from a transaction's trial run: `submit` answers when
//     the transaction was applied, and state changes only by what the node
//     says of a block (a query's answer at a block, a block's events).
//   - Nothing here blocks: a plugin never waits inside a call, the host
//     never makes a synchronous request.
import { ownAnswers } from "./answers";
import { type Beside, CALL_BYTES_MAX, isBeside } from "./beside";
import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { Broker, type HostCall, type Outcome } from "./broker";
import { type ConsentStores, type Evidence, FUEL_APP, WALLET_APP, checkSubmit, readAutoFill } from "./consent";
import { readVerifiers } from "./verifiers";
import { PQL, door } from "./door";
import type { Compiled, Pql } from "./pql";
import { type EventSocket, type EventSocketDeps, PREPARED_MS, type SocketState, createEventSocket, failure } from "./events";
import { type KeyNeeded, MAY_ONLY_READ, keyNeededOf, wasSent } from "./failure";
import { refusedQuery } from "./refused-query";
import { FLOOR_STATED_MS } from "./floor-record";
import { DOCK_APP } from "./origin";
import { SHELL_APP } from "./shell";
import { REREAD_EVERY_MS, askAgain, blockNumber, judge, wanted } from "./floor";
import type { TableStore } from "./tables";
import { isTableMethod, tableRequest, tableWire } from "./table-wire";
import { isSharedTable, sharedTables } from "./device-policy";
import { AUTO_FILL_KEY, AUTO_FILL_TABLE } from "./transaction";
import { ALLOWING_MEANS, NOT_ALLOWED, type OutsideRequest, type OutsideResponse, allowanceText, requestFault } from "./outside";
import type { OutsideStore } from "./outside-store";
import { NEEDS_FUEL, REASON_MAX, TIMER_MAX_MS, WAKE_LATEST_S, WORDS_MAX, leftThisBrowser, notInBackground, notTold, switchOff, wordsFault } from "./background";
import type { BackgroundStore } from "./background-store";
import { keysRefusal } from "./acting";
import { type AppKeyRequest, type AppKeySaid, appKeyAnswer, appKeyRequest, ownKeysOf } from "./app-keys";
import { isVaultKeyMethod, vaultKeyAnswer, vaultKeyRequest } from "./vault-keys";
import { AskBounds, KEY_DIRECTORY, KEY_HELD, firstContactOf, keyAskAnswer, keyAskNames, keyAskRequest } from "./key-ask";
import { type PublishKind, Publications, balanceQuery, billingOf, billingQuery, fuelOf } from "./publications";
import type { SubscribedStore } from "./subscribed";
import { startWithRoom } from "./room";
import { SITE_FILTERS, pluginMayHaveChanged } from "./site-changed";
import { compilePlugin, startPlugin } from "./wasm-module";

// What a page is told. (The same shapes as common-lib's client-plugin.ts.)
export type HostStatus = "starting" | "live" | "stale" | "not live";
export type HostState = { status: HostStatus; reason: string; user: string; service: string; session: number };
export type HostErrorCode =
    | "bad-arguments"
    | "no-method"
    | "timeout"
    | "session-ended"
    | "another-account"
    | "unavailable"
    /** The call had to be signed and this device could not sign as the account (its vault is locked, or keeps no key the network takes): nothing was sent. `keyNeededWords`. */
    | "key-needed";
/**
 * WHAT A PAGE IS ANSWERED where its call had to be signed and the vault would not sign for the account on this device
 * (gofractally/psibase#2905): the host's own sentence, with the code `key-needed`, whatever the plugin made of the
 * refusal. It says that nothing was sent and that it can be done again. No `needs-user:` is in it.
 */
export const keyNeededWords = (account: string) => `Not sent. Use your passkey for ${account} on this device, then do it again.`;
export type Payload =
    | { kind: "peer-control"; event: object }
    | { kind: "device-sync"; user: string; phase: import("./device-link").DeviceStatus["phase"]; peers: number }
    | { kind: "state"; state: HostState }
    /** `beside`: the result's byte values, as BYTES, for a call that was made with its own beside it. */
    | { kind: "reply"; id: number; ok: true; json: string; beside?: Beside; packed?: Uint8Array }
    | {
          kind: "reply";
          id: number;
          ok: false;
          source: "plugin" | "host";
          code?: HostErrorCode;
          message: string;
          /**
           * The call ended in another app's `needs-user` (WHO-NAVIGATES.md): `app` is that app, by the broker's
           * stamp; `hop` an opaque token of this host's for this page and this request. The page shows the
           * message and one button, and the button asks to `proceed` with the token. Not sent to the dock (there
           * the request is shown and the call held).
           */
          needsUser?: { app: string; hop: string };
      }
    /**
     * WHERE A TOP-LEVEL PAGE GOES NEXT, at the host's word: to `app`'s own site at `path`. Sent after the page's own
     * `proceed` (to the owning app's approval page), and to the owning app's page when its plugin said the request
     * is decided and where the asker wanted the person back (`dismiss_to`). The frame makes the address from the
     * app's name; no origin and no whole address is ever a plugin's or a page's word.
     */
    | { kind: "go"; app: string; path: string }
    /** One answer of the page's live query `id` (`live`): `answer` is BYTES, as the plugin evaluated them. */
    | { kind: "live"; id: number; block: number; pending: boolean; followed: boolean; answer: Uint8Array }
    /** The page's live query `id` is over. `message`: why, in words; none: its plugin ended it. */
    | { kind: "live-end"; id: number; message?: string }
    /** `block`: the block this page view has been shown something of when the event is passed on (its floor, ./floor.ts): who reads BECAUSE of the event reads at it or after. */
    | { kind: "event"; session: number; name: string; json: string; packed?: Uint8Array; block?: number }
    /** The app's plugin asks for its view on `route`, for the request `request`. */
    | { kind: "present"; session: number; route: string; request: string; asker: string; origin: string }
    /**
     * THE APP OF THIS CHANNEL WAS UPDATED ON THE NETWORK (gofractally/psibase#2705): the node told, in `block`, that
     * the app's site changed, and the client plugin this host runs for it was fetched before. THE HOST'S WORD, sent
     * on the channels of that app and no other (no app is named: a page knows its own; no plugin can send it). It
     * says that the SITE changed, not that the plugin did: nothing is restarted for it, and the page goes on being
     * answered as before. Said once, until the app's plugin file has been asked for again (a page of the app
     * connects: `ClientHost.fresh`).
     */
    | { kind: "app-updated"; session: number; block: number }
    /**
     * TO THE DOCK ONLY, on the channel of the app whose page asked (gofractally/psibase#2444): the plugin of
     * `app` needs the person's decision on its own request `request`, and the call that asked is held for it.
     * The dock shows `app`'s own approval page over the asking app's, and draws no question itself. `app` is
     * the broker's stamp; `request` is that plugin's id for its own record, in the form of an id.
     */
    | { kind: "dock-present"; session: number; app: string; request: string }
    /**
     * TO THE DOCK ONLY, on the channel of the app whose page made the transaction: the account's keys that were due
     * to be published with it WERE NOT, and `why` (./publications.ts `WAITS`, or `vault-` and the vault's word);
     * `why` "": they ride now, after that was said. Said once for a reason; due again with the next transaction.
     */
    | { kind: "dock-unpublished"; session: number; why: string }
    /** TO THE DOCK ONLY: that request is decided (the plugin said so); the page shown for it is taken away. */
    | { kind: "dock-dismiss"; session: number; app: string; request: string }
    /**
     * TO THE DOCK ONLY, on the channel of the page whose call it was (gofractally/psibase#2905): THIS DEVICE COULD NOT
     * SIGN FOR THE ACCOUNT. `why` "locked": its vault is locked here; "no-key": the vault keeps no key the network
     * takes for it. Said AFTER that page's call was answered (`key-needed`, `keyNeededWords`), once for each such
     * call, and never for a transaction sent in the background. `enter`: the request of the vault's frame for its own
     * page, where the browser keeps the vault apart under these pages, as it came and in the form of one. No account
     * is named: it is the dock's own. The dock leads the person to their passkey (Home `key-round.ts`).
     * `why` "": A TRANSACTION OF THE ACCOUNT WAS SIGNED on this device for a page the dock carries. Said for EVERY
     * transaction the person made in such a page that this device signed (applied, or sent and then refused by the
     * network), on that page's channel. This host keeps no count of it: a host is shared by tabs, and "once" is the
     * dock's to hold, in each tab.
     */
    | { kind: "dock-key-needed"; session: number; why: "locked" | "no-key" | ""; enter?: string }
    /**
     * TO THE DOCK ONLY, on the channel of the page whose call asks (../../../BACKGROUND-SEND.md): `app`'s plugin
     * asks whether it may send its own transactions in the background, the person was never asked, and the call
     * waits. The dock draws the question and answers with `background-answer` and this `ask` (the host's own
     * number). `app` is the broker's stamp; `reason` is the app's words: plain text, at most `REASON_MAX`
     * characters, to be shown as text.
     */
    | { kind: "dock-background-ask"; session: number; ask: number; app: string; reason: string }
    /** TO THE DOCK ONLY: that question is over without the dock's answer (the call it was asked in ended): it is taken away, and an answer to it is not taken. */
    | { kind: "dock-background-over"; session: number; ask: number }
    /**
     * TO THE DOCK ONLY (../../../BACKGROUND-SEND.md, "Every background transaction is told"): `app` SENT A TRANSACTION
     * IN THE BACKGROUND, and the network's answer is known. Said ONCE for each one this host signed and sent, on the
     * channel of the page it was signed through (that page gone since: on another channel the dock's top page has to
     * this host). `at`: when the answer was known, ms since 1970, by this host's clock. `applied`: the network applied
     * it; false: the network refused it, or no answer will come. `fuel`: what the network's answer says it was billed,
     * a whole number of the fuel token's smallest unit in digits; "": the answer does not say (it never does yet:
     * nothing is estimated). `words`: what the app's plugin said it was, as it gave them to `submit_under` (plain
     * text, at most `WORDS_MAX` characters): THE APP'S OWN, to be shown as the app's and as text. `app` is the
     * broker's stamp. The frame posts it to the dock's top page and to no other window (background-dock.ts `hearsActed`).
     */
    | { kind: "dock-background-acted"; session: number; app: string; at: number; fuel: string; applied: boolean; words: string }
    /** The frame's own answers (frame.ts): who the app is entered as and the accounts connected to it, read now. */
    | { kind: "session"; id: number; user: string | null; accounts: string[] }
    | { kind: "session"; id: number; unavailable: true }
    /** The frame's own answer (frame.ts, accounts-of.ts): the accounts the page's app has been entered as in this browser. */
    | { kind: "accounts"; id: number; accounts: string[] }
    /** The frame's own answer (frame.ts, sign-out.ts): whether the page's app was logged out here. */
    | { kind: "sign-out"; id: number; done: boolean }
    /** The frame's own answer (frame.ts, ../asked-list.ts): whether the page's switch was noted for the switching page. */
    | { kind: "switch-intent"; id: number; noted: boolean }
    /** (The frame's own answers: the vault sealed or opened the app's data, ./seal.ts; the account's preferences, ./user-preferences.ts.) */
    | { kind: "intro-ticket"; id: number; ok: true; ticket: string; socket: string }
    | { kind: "intro-ticket"; id: number; ok: false; code: "another-account" | "refused" | "unavailable"; message: string }
    /** The frame's own answer to the dock's `key-rows` (./publish-roots.ts `keyRowsAsked`): the account's own published keys, an app each. */
    | { kind: "key-rows"; id: number; ok: true; rows: { app: string; kind: number; other?: true }[] }
    | { kind: "key-rows"; id: number; ok: false; code: "another-account" | "refused" | "unavailable"; message: string }
    /** The frame's own answer to the dock's `roles-wrap` and `roles-send` (./roles-wire.ts): a send in a role, unwound by the dock. */
    | { kind: "roles"; id: number; ok: true; value: unknown }
    // (`code`: WHY a stack is not confirmed, where the request was `roles-use`: "unread" or "refused". ./acting.ts `stackVerdict`)
    | { kind: "roles"; id: number; ok: false; code?: "unread" | "refused"; message: string }
    | { kind: "seal"; id: number; ok: true; data: string | Uint8Array }
    | { kind: "seal"; id: number; ok: false; code: "locked" | "another-account" | "refused" | "unavailable"; message: string }
    /** The frame's answer to `signed` (./signed-reader.ts): the person's log of what this browser sent, for an app they gave leave. */
    | ({ kind: "signed"; id: number } & import("./signed-reader").SignedAnswer)
    // (The request waits on a question the dock is putting to the person: ./signed-ask.ts.)
    | { kind: "signed"; id: number; asking: true }
    | import("./signed-ask").DockSignedAsk
    | import("./signed-ask").DockSignedOver
    | { kind: "user-preferences"; id: number; ok: true; preferences: Record<string, unknown> }
    | { kind: "user-preferences"; id: number; ok: false }
    | { kind: "session-changed" }
    /** The network's name as of `block` (0: the node did not say which). */
    | { kind: "network-name"; id: number; ok: true; name: string; block: number }
    | { kind: "network-name"; id: number; ok: false; message: string }
    /**
     * THE HOST ASKS THE PAGE (see FILES in `hostCall`): sent only on a channel of the network's terminal page,
     * which answers with a `host-answer` of the same `id`. `method` is the host's own word for what it asks
     * and `json` its arguments; nothing in either is a plugin's text except a chooser's title.
     */
    | { kind: "host-ask"; id: number; method: string; json: string }
    /**
     * For the network's terminal page only (./shell.ts): the channel's app's terminal view file and its client
     * plugin's packed schema; or why there is none.
     */
    | { kind: "view-module"; id: number; ok: true; wasm: Uint8Array; schema: Uint8Array }
    | { kind: "view-module"; id: number; ok: false; message: string }
    /** For the terminal page's own channel: which of the apps it named have a terminal view. */
    | { kind: "views"; id: number; apps: string[] };

/**
 * The names of the host's OWN events to a page begin with this. A plugin's
 * event of such a name is not passed on (`process`): what a page hears
 * under one is the host's word.
 */
export const HOST_EVENT = "host:";
/**
 * The event a page of an app is told (`plugin.on(REQUEST_WAITING, ...)`)
 * when that app's plugin recorded a request made for ANOTHER app's page:
 * the user is in that other app and will be sent here by it; nothing waits
 * on this page. A HINT: a page may say that a request waits ("a request
 * from shop is waiting") and must NOT navigate on it.
 */
export const REQUEST_WAITING = "host:request-waiting";
const waitingEvent = record("RequestWaiting", { route: utf8, request: utf8, asker: utf8, origin: utf8 });
/** What `REQUEST_WAITING` carries: the asked plugin's own route and id, and who asked as the broker stamped it. Nothing of the asker's own words. */
export type RequestWaiting = {
    route: string;
    request: string;
    /** The plugin that sent the request to this app's plugin (the broker's record). */
    asker: string;
    /** The app whose page started the chain of requests (the broker's stamp). */
    origin: string;
};

/** One page (or anything that stands for one) of `app`. */
/**
 * `shell`: set only by the frame of the network's terminal page (./shell.ts): the channel is the view of `app`
 * because that page said so, and the page's own origin is `shell`'s.
 */
/**
 * `shell`: the page is one of the network's own that names the app (./shell.ts): the terminal page (`cli`) or the
 * dock (`home`). `terminal`: a channel of THE TERMINAL PAGE RUNNING IN THE DOCK: the dock named the app for it,
 * and it is held to the terminal page's narrower rule (`isTerminal`).
 */
/**
 * `page`: the channel is A PAGE OF `app` THE PERSON HAS OPEN, by the word of the frame that made it (frame.ts): the
 * app's page at its own address, or a page of the app that the dock carries. Not the dock's own channel to an app's
 * plugin (`dock/<app>`: no page of the app is behind it) and not the terminal page's. Absent: not known to be one.
 * Only a background transaction and a wake ask it (`appPage`).
 */
export type Channel = { app: string; shell?: string; terminal?: boolean; page?: boolean; packed?: true; send(payload: Payload): void };
/** Whether `channel` is the terminal page's, at its own address or in the dock: what only the terminal page is served, it is served. */
export const isTerminal = (channel: { shell?: string; terminal?: boolean }) => channel.shell === SHELL_APP || (channel.shell === DOCK_APP && channel.terminal === true);
/** Whether `channel` is an APP'S PAGE in the dock (not the terminal page there): another app's view is shown for its requests. */
const isDocked = (channel: { shell?: string; terminal?: boolean }) => channel.shell === DOCK_APP && channel.terminal !== true;

/**
 * An answer's bytes with the block the node says they are as of (`block` 0: it did not say; `id` "" where only the number is known).
 * `waited`: the node parked the request for this many milliseconds before it answered (`Psibase-Waited`); absent: it did not.
 */
export type Stamped = { body: Uint8Array; block: number; id?: string; waited?: number };
/**
 * What became of a transaction that was applied: its id (the key store does
 * not say it: "") and the block it is IN, which is the node's own word
 * (`block` of the push's reply, which waits for that block to be published)
 * or is not said (0): a block is never guessed.
 */
export type Submitted = {
    id: string;
    block?: number;
    /**
     * The block the session reads from afterwards: `block` (0 where the
     * node named none).
     */
    floor?: number;
    /**
     * What EVERY action of the pushed transaction answered in that block, in the transaction's order, as the node's
     * reply to the push said it (./answers.ts); absent: it did not say. For this host only: a plugin is handed the
     * entries of its own actions and nothing of the rest (`ownAnswers`).
     */
    answers?: Uint8Array[];
};
/**
 * How often the node's HEAD is asked for before a transaction is sent, while it is below the block of the
 * session's last one, and how long apart: about 10 s in all (`reachedFloor`). A READ is not held so: what
 * an answer below the floor is, and how often it is asked for again, is floor.ts.
 */
export const ASK_AGAIN = { times: 34, ms: 300 };

export type TxAction = { service: string; method: string; /** packed arguments */ data: Uint8Array };
export type SubmitRequest = {
    actions: TxAction[];
    /** The user is asked first (the broker's decision). */
    confirm: boolean;
    /** The plugin that submits, and the app whose view started it (the broker's word). */
    app: string;
    origin: string;
    /** The service whose own plugin built the actions and said its standing permission covers them (the broker's word); none: not under one. */
    under: string | undefined;
    /** The services whose own plugins said the user allowed their actions (the broker's word); none: absent. */
    joined?: { service: string; how: string }[];
    /** How many leading actions the broker obtained from the fuel app's plugin (the broker's word). */
    fuel: number;
    /**
     * The evidence the plugin's `submit_with` carries (the broker's
     * `Submit.evidence`), in its order; absent: none. The plugin's bytes:
     * nothing here reads a claim or a proof.
     */
    evidence?: Evidence[];
    /**
     * NO PAGE ASKED FOR THIS TRANSACTION: `app`'s own plugin sent it of its own accord by `submit_under`, and
     * `words` is what it said it is sent under (the host's word, `inBackground`; consent.ts BACKGROUND). Then
     * `channel` is a page of the app THAT THE DOCK CARRIES and that is attached now: the page it is signed through,
     * and the channel the dock is told on when the network has answered. Absent: a page asked.
     */
    background?: { words: string };
    /**
     * The page whose call this transaction answers, as THE HOST knows it
     * (not the broker): the one channel of `origin`'s app with a call open.
     * Whoever signs, signs for this page and for no other.
     */
    channel: Channel;
};

/**
 * What the node said of an app's client plugin file that was asked for again: it is the SAME as the one of the
 * content id; the app has NONE; or the file, which is another. `block`: the block the answer is of, where the node
 * said (0: it did not; it says none with "the same").
 */
export type PluginAgain = { file: "same" | "none" | Response; block: number };

export type HostDeps = {
    /** "": nobody is signed in; plugins then answer what is public. */
    user: string;
    /**
     * WHILE A ROLE IS IN USE (./acting.ts): the account the plugins and the pages are TOLD they run as (the broker's
     * user, the state's). Everything this host does for them (the token of a query, the check of a transaction, the
     * keys, the standing permissions) stays `user`'s. Absent: `user`.
     */
    told?: string;
    /** The chain's id, hex. */
    chain: string;
    /** The user's token as it is now (it is replaced when the node refuses it). */
    token(): string | undefined;
    /** Numbers this host among those a page may have talked to. */
    session: number;
    /** `supervisor.wasm`, compiled. Asked for when the first plugin is (or before), so that both are on their way at once. */
    broker(): Promise<WebAssembly.Module>;
    /** The app's `/client/client-plugin.wasm`; nothing if it has none. */
    loadPlugin(app: string): Promise<WebAssembly.Module | Response | undefined>;
    /**
     * Has the pages of this host make room for a Wasm memory (./room.ts): resolves when each has, or is gone. Asked
     * when a start was refused for want of one. Absent: the host runs in the page itself, and nobody is asked.
     */
    makeRoom?(): Promise<void>;
    /**
     * THE SAME FILE ASKED FOR AGAIN, by a host that knows what the node gave last (`ClientHost.fresh`). `tag`: the
     * content id that came with the file its plugin runs from (its `ETag`), sent as `If-None-Match`: the node then
     * answers "the same" without the file; undefined (the node said the app has none): asked plainly. `atLeast`: as
     * for `query`. Rejects, with a failure's text, where the node could not be asked or would not say.
     */
    pluginAgain(app: string, tag: string | undefined, atLeast: number): Promise<PluginAgain>;
    /** The app's `/cli/cli.wasm`, as the user (as its plugin is fetched); nothing if its site has none. Only asked for the terminal page. */
    loadView?(app: string): Promise<Uint8Array | undefined>;
    /**
     * POSTs `body` to the app's query endpoint as the user: the answer's bytes. Rejects with a failure's text.
     * `atLeast` (here and below): the block the answer should be of or later, sent as `Psibase-At-Least-Block`
     * (floor.ts); 0 or absent: nothing is asked for. A request to wait, never a condition.
     */
    query(app: string, contentType: string, body: Uint8Array, atLeast?: number): Promise<Uint8Array>;
    /**
     * The same as the user, with the block the node says the answer is as
     * of (`Psibase-Block`, `Psibase-Block-Id`): what a plugin's `read` and
     * `read_at` are answered from. A refusal of the sign-in is told as for
     * `query`.
     */
    read(app: string, contentType: string, body: Uint8Array, atLeast?: number): Promise<Stamped>;
    /** The host's OWN question, stamped the same way; a refusal of it does not put the user's sign-in in doubt. */
    stamped(app: string, contentType: string, body: Uint8Array, atLeast?: number): Promise<Stamped>;
    /**
     * The host's compiler of GraphQL text for services that take pql (pql.ts), for a subscription: the
     * reads above go through it already. Without it a subscription's text goes to `/graphql` as it is.
     */
    pql?: Pick<Pql, "compile" | "forget" | "resetNames" | "displayAccounts"> & Partial<Pick<Pql, "accountNames" | "accountOf">>;
    /**
     * The block the node's head is at now: the stamp of the cheapest answer there is. 0: it could not be learned.
     * `chain` is told the chain's id as that answer says it, where it says one.
     */
    headStamp(chain?: (id: string) => void): Promise<number>;
    /**
     * WHICH CODE CHECKS A KEY, for a plugin's `key_checkers`: the body of `GET /common/checkers` as the node gave
     * it, unread. Asked of the node at every call, as nobody, and kept nowhere. Rejects with a failure's text for
     * every answer that is not the list as bytes, and where the node was not reached. None: this host has no
     * such call, and a plugin that asks is answered "no such method".
     */
    keyCheckers?(): Promise<Uint8Array>;
    /**
     * Signs and pushes; resolves when APPLIED, with the block it was applied in where the node said. Rejects with a
     * failure's text; and WITH `sent: true` ON THE ERROR where the signed transaction left for the node before it
     * failed (supervisor.ts `hostSubmit`; background.ts `leftThisBrowser`).
     */
    submit(request: SubmitRequest): Promise<Submitted>;
    socket: Omit<EventSocketDeps, "token" | "setTimeout" | "now">;
    tables: TableStore;
    shared?: { listen(callback: ClientHost["sharedChanged"]): void; close(): void };
    /** The user's list of outside hosts (outside-store.ts). */
    outsideStore: OutsideStore;
    /**
     * The user's switches "Background transactions" (background-store.ts). None: this host has no such
     * setting: nothing is sent in the background, and a plugin that asks is answered "no such method".
     */
    backgroundStore?: BackgroundStore;
    /**
     * Has a request to a host outside the network made (outside.ts), through
     * the `/host.html` frame of `channel`: the page that asked. `via`: the
     * app whose plugin asks. Only called for a host on the user's list (the
     * page that makes the request reads the list again). Rejects with a
     * failure's text.
     */
    outside(request: OutsideRequest, channel: Channel, via: string): Promise<OutsideResponse>;
    /**
     * Has the vault's frame use the user's key in an app (app-keys.ts). None: this host has no vault to ask. With a
     * `channel`: through the frame that has that page and no other (the one that will sign what the page sends).
     */
    appKeys?(request: AppKeyRequest, channel?: Channel): Promise<AppKeySaid>;
    /** Whether an app's plugin subscribed the last time it ran here (subscribed.ts). */
    subscribed: SubscribedStore;
    /**
     * Who the key store has `app` entered as, as far as this context can
     * know; undefined: it cannot (a worker: only a document reads the key
     * store, and the frame that signs checks it there).
     */
    enteredAs?(app: string): Promise<string | undefined>;
    now(): number;
    setTimeout(run: () => void, ms: number): unknown;
    clearTimeout(handle: unknown): void;
    log(line: string): void;
};

/** How a failure begins when the node refused the user's token (deps.ts: `failure("not-signed-in", ...)`). */
const REFUSED_SIGN_IN = "not-signed-in: ";
/**
 * How long a page whose plugin's file was refused for the token stays "starting" before it is told so,
 * if the token was neither renewed nor the session ended by then: a little more than the frames are
 * given to state a token (remote.ts, TOKEN_WAIT_MS 3000).
 */
export const TOKEN_ASKED_MS = 4000;
/** The service that keeps the network's name, and its query for it. */
const BRANDING = "branding";
const NETWORK_NAME_QUERY = "{ networkName }";
const HEAD = "application/x-psibase-head";
/** How a module says it has no such method (rust/psibase_client_plugin/src/lib.rs `UNKNOWN_METHOD`). */
export const UNKNOWN_METHOD = "no such method: ";

/** An account's number as the broker writes 64 bits in a host call's arguments: its digits in a string (or a number that fits). Undefined: neither. */
const accountNumberOf = (value: unknown): bigint | undefined => {
    if (typeof value === "number") return Number.isSafeInteger(value) && value >= 0 ? BigInt(value) : undefined;
    if (typeof value !== "string" || !/^(0|[1-9][0-9]{0,19})$/.test(value)) return undefined;
    const number = BigInt(value);
    return number < 1n << 64n ? number : undefined;
};
/** The most bytes one `read_file` gives (psibase_client_plugin::host::MAX_READ). */
export const MAX_READ = 4 << 20;
/** `psibase_client_plugin::stamp::Stamped` as the broker reads it: the bytes in hex, the block if the node said one. */
const stampedResult = (answer: Stamped) => ({ body: answer.body, block: answer.block > 0 ? { number: answer.block, id: answer.id ?? "" } : null });
const GRAPHQL = "application/graphql";

export const toHex = (bytes: Uint8Array) => {
    let out = "";
    for (const b of bytes) out += (b < 16 ? "0" : "") + b.toString(16);
    return out;
};
export const fromHex = (hex: string) => {
    const out = new Uint8Array(hex.length >> 1);
    for (let i = 0; i < out.length; ++i) out[i] = parseInt(hex.substr(i * 2, 2), 16);
    return out;
};

/**
 * Whether `name` can be an app: a psibase account name (the broker's
 * `valid_app`, rust/psibase_broker/src/broker.rs, which is at least as
 * strict as the chain's rule): a letter first, then letters, digits and
 * single hyphens, not ending with a hyphen, 24 at most. Above all it has no "/":
 * a module's address is its app's name, or that with "/view", and nothing
 * else may read as either. A name beginning "x-" is a node-local service
 * (one operator's node, not the chain): no client plugin is loaded from one.
 */
export const validApp = (name: string) => appNamePattern.test(name) && !name.startsWith("x-");

/**
 * The page a transaction is signed for: the one whose OWN call, still open,
 * is at the root of the chain the broker says the transaction belongs to
 * (`root`: the number the host itself got when that page's call entered the
 * broker). Or why there is none (a sentence): no page's call is at its root
 * (a plugin acting of its own accord, from an event or a timer), that call
 * is no longer open, or its page is not of the app the broker names as the
 * origin. The host knows which page made which call without the broker.
 */
/** The `block` of an event a page is sent: the page view's floor as it is then; none where it has none. */
export const eventBlock = (floor: number | undefined): { block?: number } => (blockNumber(floor) ? { block: floor as number } : {});

export const pageThatAsked = (open: ReadonlyMap<number, { channel: Channel; reads?: true }>, root: number, origin: string): Channel | string => {
    if (!root) return `no page asked for this transaction`;
    const asked = open.get(root);
    if (!asked) return `the call this transaction answers is no longer open`;
    // THE CALL AT THE ROOT ONLY READS (`Open.reads`): nobody asked for anything to be done. Said HERE, the one place
    // every path that acts for the page that asked comes through (a transaction on every branch of the check; an
    // outside host; the app's own keys; an answer made with the person's key; the file chooser).
    if (asked.reads) return MAY_ONLY_READ;
    if (asked.channel.app !== origin) return `a page of ${asked.channel.app} asked, and the transaction is said to start at ${origin}`;
    return asked.channel;
};

type Sub = {
    call: number;
    app: string;
    answered: number | undefined;
    head: boolean;
    told: number;
    /** When its query was answered (the host's clock). */
    at?: number;
    /** What its plugin asked for, as the plugin made the request (`sameAs`): how the same query asked again is known. */
    request: SubscriptionKey;
    /** The query as this host compiled it for a service that takes pql (pql.ts): how its answer is read. */
    compiled?: Compiled;
    /** Messages queued behind a directory lookup on this subscription. */
    pending?: Promise<void>;
    waiting?: number;
};

/** A subscription that lasted this long after its answer was of use to its plugin (`letGo`). */
export const KEPT_MS = 1000;
/**
 * HOW MANY subscriptions in a row an app's plugin may let go of as soon as each was answered, each for another query,
 * before the app's next ones are held WHATEVER they ask (`letGo`): the eighth holds them. A page that opens asks part
 * by part, and each part replaces the subscription before it; a plugin that changes its query in every turn would
 * otherwise ask the node in every turn. One that was kept (`KEPT_MS`) ends the row.
 */
export const SHORT_ROW = 8;
/**
 * A plugin's request to subscribe, AS THE PLUGIN MADE IT: its content type and its body, compared exactly. Two
 * requests of an app are the same query when these are equal. (What this host makes of a request, the query compiled
 * for a service that takes pql, is known only after it was decided whether the request is held, and follows from
 * the text and the service's schema: it tells no more apart.)
 */
type SubscriptionKey = {content_type:string; body:Uint8Array};
export const sameAs = (request: SubscriptionKey): SubscriptionKey => request;
// There are at most SHORT_ROW entries. Avoid stringifying or hashing the
// query. Its packed body is an immutable subarray of the received message.
const includesSubscription = (list: SubscriptionKey[], key: SubscriptionKey) =>
    list.some(q=>q.content_type===key.content_type && q.body.length===key.body.length && q.body.every((v,i)=>v===key.body[i]));
/**
 * WHY a page is told "not live" while a subscription of its app's is held (`saysHeld`), in the words a page puts
 * after its own ("What is shown is not being kept current: ...").
 */
export const HELD_REASON = "updates are on hold until your next action here";
/** Whether a subscription was answered and has been kept since for `KEPT_MS`. */
export const keptLong = (sub: { head: boolean; at?: number }, now: number): boolean => !sub.head && sub.at !== undefined && now - sub.at >= KEPT_MS;

/**
 * Whether a subscriber is sent an update of `block` that carries `events`
 * events, given the last block it was told of (`sub.told`, which this
 * moves on). A BLOCK IS ANNOUNCED ONCE: the socket says a block twice where
 * it holds something for the subscription (its events when the transaction
 * is applied, then the head's notice when the block is published), and a
 * plugin says "as of block N" for each update it gets. Events are always
 * delivered; an update that carries none is sent only for a block above
 * the last one told.
 */
export const tellsOf = (sub: { told: number }, block: number, events: number): boolean => {
    if (events === 0 && block <= sub.told) return false;
    if (block > sub.told) sub.told = block;
    return true;
};
/**
 * `live`: the request is a live query (`ClientHost.live`): it is answered more than once, and is open until its end or the page's stop.
 * `reads`: THE CALL ONLY READS (../../../DOCK-APPS.md, section 14). The dock's page asks an app's plugin for itself on a
 * channel of its own (`dock/<app>`), which this host takes as that app's own view calling its plugin; a plugin that
 * is merely asked for a figure would so have its own service's actions signed as the person, use their key, reach an
 * outside host or put a page before them, with no press of theirs. Which calls only read is THE FRAME's word, where
 * the channel is known (frame.ts `onlyReads`: on the dock's own channel every live query, and every call the dock
 * does not say a press is behind); it is kept here with the open call, for as long as the call is open, and every
 * host call a plugin makes in the chain that call began is held to it:
 *   - NOTHING IS SIGNED, on any branch of the check (own, standing, joined, the app's folder): `pageThatAsked`, which
 *     `submit` asks before anything else. (A transaction no call is at the root of is not in such a chain: the
 *     background rule is its own, and needs a page of the app that the dock carries.)
 *   - NO KEY OF THE PERSON'S IS USED: `app_decap`, `app_sign`, `app_publish` (`refusedForRead`), `vault_*` and
 *     `key_answer` (`pageThatAsked`).
 *   - NO OUTSIDE HOST IS REACHED: `outside` (`pageThatAsked`).
 *   - NOBODY IS SHOWN OR ASKED ANYTHING: `present`, `ask`, `background_ask` (`refusedForRead`); the file chooser
 *     (`pageThatAsked`).
 * Each is refused in the host's own words (./failure.ts `MAY_ONLY_READ`), before anything is read or anybody told.
 * WHAT SUCH A CALL STILL DOES: read (`query`, `read`, `subscribe`), call other plugins, keep its tables, tell events,
 * read public keys (`app_pub`, `app_xpub`), and what `key_ask`, `key_answer_open`, `dismiss`, `dismiss_to`,
 * `wake_at` do, which sign nothing and tell nobody.
 */
type Open = { channel: Channel; id: number; live?: true; reads?: true; packed?: true };

// Only an own-page channel may use the direct binary ABI. A background
// callback is entered by the host itself and never selected by page bytes.
const peerMethods = new Set(["peer_pending", "peer_next", "peer_receive", "peer_delivered", "peer_chunk"]);
const ownPage = (channel: Channel) => channel.page === true && !isTerminal(channel);
// A view into a broker buffer must never expose unrelated bytes to an app.
const pageBytes = (bytes: Uint8Array) =>
    bytes.buffer instanceof ArrayBuffer && bytes.byteLength === bytes.buffer.byteLength ? bytes : new Uint8Array(bytes);

/** The most live queries one page may have open. */
export const MAX_LIVE_PER_PAGE = 64;
/** An app's client plugin file being asked for again (`ClientHost.fresh`): the block the answer must be of at least, the pages whose connect waits for it, and when it is over. */
type Check = { need: number; pages: Set<Channel>; done: Promise<void> };
/** What a page whose app's plugin was replaced by a newer one is told, and every call of it is refused with. */
export const reloadWords = (app: string) => `${app} was updated on the network: reload this page`;

export class ClientHost {
    private broker: Broker | undefined;
    private starting: Promise<void> | undefined;
    /** The user's keys that are to be published with a transaction they make (./publications.ts). Made when first needed. */
    private pendingKeys?: Publications<Channel>;
    /** How often the vault is asked for an ask's sake (./key-ask.ts). */
    private readonly askBounds = new AskBounds(() => this.deps.now());
    private publications(): Publications<Channel> {
        const { deps, ownDoor } = this;
        return (this.pendingKeys ??= new Publications<Channel>({
            user: deps.user,
            ...(ownDoor ? { appKeys: (request, page) => ownDoor(request, page) } : {}),
            // (The host's own floor, or the block asked for where that is later: a client reads its own writes.)
            query: async (service, text, atLeast) => new TextDecoder().decode(await deps.query(service, GRAPHQL, new TextEncoder().encode(text), Math.max(this.anyFloor(), atLeast ?? 0))),
            tables: deps.tables,
            now: () => deps.now(),
            fuel: async () => {
                const ask = async (text: string) => new TextDecoder().decode(await deps.query(FUEL_APP, GRAPHQL, new TextEncoder().encode(text), this.anyFloor()));
                const billing = await ask(billingQuery);
                // (The balance is the account's own to read: asked only where the network bills.)
                return fuelOf(billing, billingOf(billing) === true ? await ask(balanceQuery(deps.user)).catch(() => undefined) : undefined);
            },
            other: (app) => deps.log(`key-roots holds a key for ${app || "the account"} that this device's passkey does not make`),
            // THE DOCK IS TOLD, on the page's own channel; a page that is not in the dock has nobody to tell (false:
            // it is said again with the next transaction).
            waits: (why, _app, page) => {
                if (!page || !isDocked(page) || !this.channels.has(page)) return false;
                page.send({ kind: "dock-unpublished", session: deps.session, why });
                return true;
            },
            log: (line) => deps.log(line),
        }));
    }
    private plugins = new Map<string, Promise<boolean>>();
    /**
     * WHAT THE NODE ANSWERED when each app's client plugin file was last asked for (gofractally/psibase#2705).
     * `runs`: a plugin was started from it; false: the node said the app has none. `tag`: the content id that came
     * with the file (its `ETag`); none: it came with none, and such a file is never asked for again (there is
     * nothing to ask with). `asOf`: the block that answer is known to be of (0: not known). An app whose file is
     * on its way has no entry.
     */
    private files = new Map<string, { runs: boolean; tag: string | undefined; asOf: number }>();
    /** The block of the last change of its site that the node told, for each app this host asked for (`siteChanged`). */
    private changed = new Map<string, number>();
    /**
     * FROM WHICH BLOCK ON THIS HOST HEARS OF CHANGED SITES (`heard`): what the node tells of a later block reaches
     * it. Undefined: it hears of none now (it has no event connection, or that has not spoken yet; a guest's host
     * never hears).
     */
    private heardFrom: number | undefined;
    /** The services that tell of changed sites and are heard now (events.ts `heard`). */
    private heardOf = new Set<string>();
    /** The apps whose file is being asked for again (`fresh`); for a page, the one of its own app that its connect waits for; and everything its connect waits for. */
    private checks = new Map<string, Check>();
    private checked = new Map<Channel, Check>();
    private waits = new Map<Channel, Promise<void>>();
    /**
     * THE PAGES THAT ARE NOT ANSWERED BY THEIR APP'S PLUGIN ANY MORE, each with the words it was told and its calls
     * are refused with: a page that was open when its app's plugin was replaced by a newer one (it was built for
     * the one before, and is to be loaded again), and a page that connected when the app's new plugin did not
     * start. Until the page goes.
     */
    private apart = new Map<Channel, string>();
    private channels = new Set<Channel>();
    /** A page's open calls, by the broker's request number. */
    private open = new Map<number, Open>();
    /**
     * THE CALLS UNDER WAY: the broker's request number of every call of a page that a plugin was given and has not
     * answered yet. A page that goes is told nothing more (`detach` takes its calls out of `open`), but ITS CALL IS
     * NOT STOPPED: the plugin goes on with it, and it stays here until the plugin answers. (Not the live queries:
     * those are stopped when their page goes.) See `settled`.
     */
    private underWay = new Set<number>();
    /** How many writes to the plugins' tables (`table_apply`) the store has been given and has not said are kept. */
    private keeping = 0;
    private whenSettled: (() => void)[] = [];
    /** A page's live queries: its own number for each → the broker's request number (undefined: it is being opened). */
    private lives = new Map<Channel, Map<number, number | undefined>>();
    /** THE DOCK: `<app>\n<request>` of a request whose approval page the dock was told to show → the channel of the page that asked. */
    private shown = new Map<string, Channel>();
    /**
     * ON A PAGE OF ITS OWN: the request at the root of a chain → the app whose plugin asked for its view and that
     * plugin's id for its own record, noted when the broker told of the `present` that was not shown.
     */
    private refused = new Map<number, { app: string; request: string }>();
    /**
     * THIS DEVICE COULD NOT SIGN FOR THE ACCOUNT (gofractally/psibase#2905): the page's call at the root of a chain →
     * what the vault's refusal said (./failure.ts `KeyNeeded`). Noted when the signing step refused the call's
     * transaction (`submit`), taken when that call is answered (`carryOut`): the page is answered `key-needed` in the
     * host's own sentence, and AFTER that the dock is told on that page's channel (`sayKeyNeeded`). Let go with the
     * call wherever a call is let go. Nothing of the transaction is in it, and nothing is sent again from it.
     */
    private keyRefused = new Map<number, KeyNeeded>();
    /** A hop offered to a page: its token → the page, where it leads, and until when. */
    private hops = new Map<string, { channel: Channel; app: string; request: string; until: number }>();
    private subs = new Map<number, Sub>();
    private nextSub = 0;
    private socket: EventSocket | undefined;
    private socketState: SocketState | undefined;
    /**
     * Whether the event socket has said what came of a connection (the node subscribed it, or it was lost) since
     * this host began. Until it has, its FIRST connection is not asked for yet, or under way (`socketWord`).
     */
    private socketSpoke = false;
    private head = 0;
    /** The time of `head`, seconds since 1970; none while there is no head. */
    private headTime: number | null = null;
    /** The event socket's connection was lost since it last spoke (see `events`, the state handler). */
    private wasLost = false;
    private timer: unknown;
    private timerAt = 0;
    private ended = false;
    /** The apps whose list of verify services is being read for the broker now (the host call `verifiers`). */
    private listing = new Set<string>();
    /** The apps whose plugin has subscribed to its service in this host. */
    private subscribers = new Set<string>();
    /**
     * Subscriptions that came to nothing, by app: how many in a row (`count`), when the last one did, and (`passed`)
     * whether a moment of the app's has come since, after the wait (`passOn`). Until one has, subscriptions of the
     * app's are HELD (`due`): ALL of them, or, where `same` is there, ONLY THOSE THAT ASK ONE OF THESE REQUESTS AGAIN
     * (each a request the plugin let go of as soon as it was answered: `letGo`, `sameAs`). `short`: how many of the
     * row were answered and let go of at once (`SHORT_ROW`).
     */
    private failedSubs = new Map<string, { count: number; at: number; passed?: true; short: number; same?: SubscriptionKey[] }>();
    /**
     * THE SUBSCRIPTIONS THAT ARE HELD (`due`): a plugin's `subscribe` call that is open and was not passed on → its
     * app, and what passes it on. One is here until a moment of its app passes it on (`passOn`), its plugin lets go
     * of it (`cancelled`), the instance that made it is over (`instanceOver`), or the host ends: an app holds at most
     * what its plugin has open, and nothing is scheduled.
     */
    private held = new Map<number, { app: string; pass: () => void }>();
    /**
     * THE SUBSCRIPTIONS THAT WERE HELD, ARE PASSED ON AND ARE NOT ANSWERED YET (the call → its app): from the moment
     * that passed one on (`passOn`) until the host answers its call, with the node's answer or with a failure
     * (`answer`), its plugin lets go of it, or the instance that made it is over (`instanceOver`). Nothing of the app
     * is followed until then: `saysHeld`.
     */
    private passedOn = new Map<number, string>();
    /** The apps whose pages were last told that a subscription of theirs is held (`saysHeld`). */
    private saidHeld = new Set<string>();
    /** How deep in `process` this host is: what `saysHeld` tells is told when the turn is over, once. */
    private depth = 0;
    /** The network's name and the block it is as of: asked once, and again after the socket is made again. */
    private network: Promise<{ name: string; block: number }> | undefined;
    /** (Without the vault's door: it is `ownDoor`, and a plugin's call has it from `keysFor` alone.) */
    private deps: Omit<HostDeps, "appKeys">;
    /**
     * THE VAULT'S DOOR, for THIS HOST'S OWN uses and no plugin's call: the keys that ride the user's transaction
     * (./publications.ts) and the check of what is signed (`stores`). They are the PERSON's, in a role too.
     */
    private readonly ownDoor: HostDeps["appKeys"];

    constructor(deps: HostDeps) {
        const { appKeys, ...rest } = deps;
        this.deps = rest;
        this.ownDoor = appKeys;
        deps.shared?.listen(this.sharedChanged.bind(this));
    }

    /**
     * THE VAULT'S DOOR FOR A PLUGIN'S HOST CALL, the only way one has it. `kind`: what the call is classified as
     * (./acting.ts `keysRefusal`): "status", or "uses the person's secrets", which is every call that does not say
     * otherwise. WHILE THIS HOST'S PLUGINS ARE TOLD A ROLE (`deps.told`) the vault is still the person's, so every
     * kind but "status" is refused here, in the one sentence, before anything is read or the vault is asked: the
     * call is answered, and undefined comes back. So does a host without a vault ("no such method").
     * A CALL ADDED LATER cannot reach the vault but through here (`deps` has no door), and is refused in a role
     * unless it is shown to use nothing of the person's secrets and says "status".
     */
    private keysFor(call: HostCall, kind: "status" | "uses the person's secrets" = "uses the person's secrets"): NonNullable<HostDeps["appKeys"]> | undefined {
        const door = this.ownDoor;
        if (!door) return void this.fail(call.id, `${UNKNOWN_METHOD}${call.method}`);
        return this.refusedInRole(call, kind) ? undefined : door;
    }

    /**
     * THE RULE ITSELF, for a plugin's call (./acting.ts `keysRefusal`): true, and the call is answered with the one
     * sentence, where this host's plugins are told a role and the call's kind is not "status". `keysFor` asks it; a
     * call that uses the person's keys WITHOUT taking the door (`app_publish`: the key is queued and rides their next
     * transaction; `app_seal`, `app_open`) asks it by itself, first.
     */
    private refusedInRole(call: HostCall, kind: "status" | "uses the person's secrets" = "uses the person's secrets"): boolean {
        const refused = keysRefusal(kind, this.deps.told === undefined ? undefined : { as: this.deps.told });
        if (refused === undefined) return false;
        this.fail(call.id, failure("host", `${call.method}: ${refused}`));
        return true;
    }

    /**
     * THE CALL AT THE ROOT OF THIS CHAIN ONLY READS (`Open.reads`): true, and the plugin's call is answered the
     * refusal (a notification is answered nothing, and dropped). Asked FIRST by every host call that would use the
     * person's key, show a page or put a question WITHOUT a page having to be at the root (so that `pageThatAsked`,
     * which says the same, is not on its way): `app_decap`, `app_sign`, `app_publish`, `present`, `ask`,
     * `background_ask`. Whose chain a host call belongs to is the broker's stamp (`root`), never a plugin's word.
     */
    private refusedForRead(call: HostCall): boolean {
        if (!this.open.get(call.root)?.reads) return false;
        if (!call.notification) this.fail(call.id, failure("host", `${call.method}: ${MAY_ONLY_READ}`));
        return true;
    }

    // ----------------------------------------------------------- pages

    /**
     * A PERSON'S MOMENT, as far as this host sees one, and THE APP IT IS OF (`app`: the app of the page's channel,
     * which every one of these knows): a page connected (`attach`: a navigation; `page`), a page called its app's
     * plugin (`call`: an action) or opened a live query on it (`live`: a view was built, or its "Try again"
     * pressed), or a page's window came to the front (`pageFront`: the frame's word). A plugin's own call
     * (`hostCall`) is none, whatever it asks. What waits for one, with no timer in its place:
     *   - THE APP'S SUBSCRIPTIONS THAT ARE HELD since one of its came to nothing (`passOn`): a moment of THAT app,
     *     not sooner than the wait, passes them on. A moment of another app's page does nothing for them; but see
     *     `momentFor`, for an app that has no channel here.
     *   - THE EVENT SOCKET, for every app together: where the node said it has no place for this host (1013), it
     *     is asked its queries again THEN (events.ts `moment`), and no timer asks them (the socket's one timer
     *     there makes a bare probe, which asks no query until the node keeps it): at once for a page that connected,
     *     which has nothing to show yet; for the others, which would only ask again what was asked, not within the
     *     socket's floor.
     * This host cannot see a press: a page that calls of its own accord is taken for one, and the wait and the
     * floor bound what that can cause.
     */
    private moment(app: string, page = false) {
        for (const one of this.momentFor(app)) this.passOn(one);
        this.socket?.moment(page);
    }

    /**
     * THE APPS A MOMENT OF `app`'s PAGE IS ONE FOR: `app`, and EVERY APP THAT HAS NO CHANNEL OF ITS OWN IN THIS HOST
     * (no page of it, and not the dock's channel to its plugin) and has something waiting for a moment.
     *
     * Such an app's plugin runs here because ANOTHER app's plugin addressed it (`load_plugin`: the names another
     * app's plugin asks it for, the balances an exchange reads): a person uses it through the pages of the apps
     * that do, and no moment is ever its own. Held for its own, its subscription was never asked for again after it
     * failed once, and what it gives was stale for as long as the host lived. WHICH app's plugin addressed it the
     * host cannot see: the broker routes a plugin's call to another inside itself, and tells the host only of host
     * calls, of what goes to a page, and of its log (`Outcome`); the addressed plugin is seen only when it makes a
     * host call of its own in that chain, and one that answers from what it holds makes none. So a moment of ANY
     * page here is taken for it, and its own wait bounds that as ever. An app that HAS a channel here is passed on
     * by a moment on a channel of its own and by no other.
     */
    private momentFor(app: string): string[] {
        const waiting = new Set([...this.failedSubs.keys(), ...Array.from(this.held.values(), (held) => held.app)]);
        waiting.delete(app);
        for (const channel of this.channels) waiting.delete(channel.app);
        return [app, ...waiting];
    }

    /**
     * THE WINDOW OF THE PAGE `channel` CAME TO THE FRONT (the frame saw its document become visible: frame.ts). A
     * person looks at it again: a moment, held under the socket's floor like a call, for what the page shows was
     * asked before. Only for a page that is attached here.
     */
    pageFront(channel: Channel) {
        if (this.channels.has(channel)) this.moment(channel.app);
    }

    /** A page of `channel.app` is there: its plugin is started if it is not, and its file asked for again first if it may be another by now (`fresh`). */
    attach(channel: Channel) {
        this.channels.add(channel);
        this.moment(channel.app, true);
        // A new page view has no floor: it takes the node's head from its first answer (floor.ts).
        if (!this.floors.has(channel)) this.floors.set(channel, 0);
        this.fresh(channel);
        this.serve(channel);
    }

    /** How often each attached page has been served: what an earlier serving of a page finds out is not told after a later one began. */
    private served = new Map<Channel, number>();
    /** The attached pages last told that their app's plugin could not be started: told anew when a later start of it succeeds. */
    private unstarted = new Set<Channel>();

    /** Starts the plugin of an attached page's app, if it is not started, and tells the page what came of it. */
    private serve(channel: Channel) {
        const turn = (this.served.get(channel) ?? 0) + 1;
        this.served.set(channel, turn);
        const mine = () => this.channels.has(channel) && this.served.get(channel) === turn;
        this.unstarted.delete(channel);
        channel.send({ kind: "state", state: this.stateFor(channel.app, false) });
        void this.pluginFor(channel).then((there) => {
            if (!mine()) return;
            // (The app's new plugin did not start: the page is not answered by the one before, and is told why.)
            const apart = this.apart.get(channel);
            if (apart !== undefined) return channel.send({ kind: "state", state: { ...this.stateFor(channel.app, false), status: "stale", reason: apart } });
            if (!there)
                return channel.send({
                    kind: "state",
                    state: { ...this.stateFor(channel.app, false), status: "stale", reason: `${channel.app} has no client plugin` },
                });
            this.unstarted.delete(channel);
            this.broker!.listen(channel.app);
            channel.send({ kind: "state", state: this.stateTo(channel) });
        }, (e) => {
            if (mine()) this.unstarted.add(channel);
            // The plugin could not be started (its file could not be had, or it
            // was refused: not a client plugin, or of a contract this host does
            // not run). The page is told why; the next page that asks tries again.
            const reason = String((e as Error)?.message ?? e);
            const tell = () => {
                if (mine()) channel.send({ kind: "state", state: { ...this.stateFor(channel.app, false), status: "stale", reason } });
            };
            // THE NODE REFUSED THE TOKEN the file was asked for with (deps.ts `loadPlugin`, which has
            // asked the frames for the token again): that is not yet something to tell a page. What
            // follows is one of two things, and each tells the page itself: a frame states a token
            // the node takes (`renewed`: the page is served again, and is "starting" until then, as
            // it is now), or none does and the session is over (remote.ts: every page is told to
            // sign in again). Only if neither has happened by then is the page told of this refusal
            // (the frames were asked a moment ago and are not asked again so soon).
            if (reason.startsWith(REFUSED_SIGN_IN)) this.deps.setTimeout(tell, TOKEN_ASKED_MS);
            else tell();
        });
    }

    detach(channel: Channel) {
        this.channels.delete(channel);
        this.served.delete(channel);
        this.unstarted.delete(channel);
        this.floors.delete(channel);
        this.apart.delete(channel);
        this.checked.get(channel)?.pages.delete(channel);
        this.checked.delete(channel);
        this.waits.delete(channel);
        // THE PAGE'S LIVE QUERIES ARE STOPPED AT THEIR PLUGIN: nobody is there to be answered.
        const lives = this.lives.get(channel);
        this.lives.delete(channel);
        for (const request of lives?.values() ?? [])
            if (request !== undefined) {
                this.open.delete(request);
                if (this.broker && !this.ended) this.process(this.broker.cancel(channel.app, request, this.deps.now()));
            }
        for (const [request, open] of this.open)
            if (open.channel === channel) {
                this.open.delete(request);
                this.refused.delete(request);
                this.keyRefused.delete(request);
            }
        for (const [token, hop] of this.hops) if (hop.channel === channel) this.hops.delete(token);
        // What the dock was showing for this page's requests is nobody's to decide any more.
        for (const [key, asked] of this.shown)
            if (asked === channel) {
                const [app, request] = key.split("\n");
                this.undecided(channel, app, request);
            }
        // What the page held of the user's files went with it, and what it was being asked is not answered.
        for (const [handle, grant] of this.grants) if (grant.channel === channel) this.grants.delete(handle);
        for (const [n, asked] of this.asking)
            if (asked.channel === channel) {
                this.asking.delete(n);
                asked.reject(new Error(failure("host", "the page that holds the file is gone")));
            }
        // What waited for this page's calls in a question to the person is over; and an app's wake ends with its last page.
        this.asksOver();
        if (!this.appPage(channel.app)) this.wakeOver(channel.app, `the last page of ${channel.app} closed`);
    }

    /**
     * THE DOCK SAYS the page it showed for `app`'s `request` was closed with nothing decided. Taken only from
     * the channel that request was shown on: the call that waited is answered with the plugin's own refusal.
     */
    undecided(channel: Channel, app: string, request: string) {
        const key = `${app}\n${request}`;
        if (this.shown.get(key) !== channel) return;
        this.shown.delete(key);
        const outcome = this.broker?.presentationUndecided(app, request, this.deps.now());
        if (outcome) this.process(outcome);
    }

    /** A hop for `channel`'s page to `need.app`'s approval page: its token, good once, for five minutes. */
    private offer(channel: Channel, need: { app: string; request: string }): string | undefined {
        // (Not for the dock, where the request is shown; nor for the terminal page, which has its own way.)
        if (channel.shell !== undefined) return undefined;
        const now = this.deps.now();
        for (const [token, hop] of this.hops) if (hop.until < now || hop.channel === channel) this.hops.delete(token);
        const bytes = new Uint8Array(16);
        crypto.getRandomValues(bytes);
        const token = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
        this.hops.set(token, { channel, ...need, until: now + 5 * 60_000 });
        return token;
    }

    /**
     * THE PERSON PRESSED: the page asks to go where its refusal pointed. Only the page the hop was offered to,
     * once, in time. It is told the owning app's approval page: that app (the broker's stamp), a fixed path, the
     * request's id (that app's plugin's own) and the account this host runs as. Nothing of it is the page's.
     */
    proceed(channel: Channel, token: string) {
        const hop = this.hops.get(token);
        if (!hop || hop.channel !== channel) return;
        this.hops.delete(token);
        if (hop.until < this.deps.now() || !this.channels.has(channel)) return;
        channel.send({ kind: "go", app: hop.app, path: `/approve.html?${new URLSearchParams({ request: hop.request, user: this.deps.user })}` });
    }

    /** Return only the schema installed by this channel's running plugin.
     * Keep the host's copy intact when the reply buffer transfers to the page.
     */
    schema(channel: Channel, id: number) {
        const fail = (message: string) =>
            channel.send({ kind: "reply", id, ok: false, source: "host", code: "unavailable", message });
        if (!ownPage(channel) || !this.channels.has(channel)) return fail("Expected an attached app page");
        channel.packed = true;
        void this.pluginFor(channel).then((there) => {
            if (this.ended || !this.channels.has(channel)) return;
            const apart = this.apart.get(channel);
            if (apart !== undefined) return fail(apart);
            const schema = there && this.schemas.get(channel.app);
            if (!schema) return fail("No running client plugin schema");
            channel.send({ kind: "reply", id, ok: true, json: "", packed: schema.slice() });
        }, (error) => fail(String(error)));
    }

    /** A page calls its own plugin. Binary PSSZ carries every argument
     * in one packet. Legacy calls may still have separate byte values.
     * The frame's read-only restriction travels with either kind of call.
     */
    call(channel: Channel, id: number, method: string, args: string | Uint8Array, beside?: Beside, reads?: true) {
        if (peerMethods.has(method) || method === "shared_changed" ||
            (typeof args !== "string" && (
                !ownPage(channel) || !this.channels.has(channel) || beside !== undefined ||
                !(args instanceof Uint8Array) || !(args.buffer instanceof ArrayBuffer) || args.byteLength > CALL_BYTES_MAX
            ))) {
            return channel.send({ kind: "reply", id, ok: false, source: "host", code: "bad-arguments", message: "expected page arguments" });
        }
        this.invoke(channel, id, method, args, beside, reads);
    }

    peerCall(app: string, method: string, args: Uint8Array): Promise<Uint8Array> {
        return new Promise((resolve, reject) => {
            if (
                !validApp(app) ||
                this.ended ||
                !this.deps.user ||
                !(args instanceof Uint8Array) ||
                args.length > 2097152 ||
                !peerMethods.has(method)
            )
                return reject(Error("Invalid background operation"));
            const timer = setTimeout(() => reject(Error("Background operation timed out")), 15000);
            const channel: Channel = {
                app,
                send: (payload) => {
                    if (payload.kind !== "reply") return;
                    clearTimeout(timer);
                    if (payload.ok && payload.packed) return resolve(payload.packed);
                    if (!payload.ok && payload.code === "no-method" && method === "peer_pending") return resolve(list(utf8).encodeChecked([]));
                    reject(Error(payload.ok ? "Missing peer response" : payload.message));
                },
            };
            this.invoke(channel, 0, method, args, undefined, true, "peer");
        });
    }

    private invoke(channel: Channel, id: number, method: string, args: string | Uint8Array, beside?: Beside, reads?: true, internal?: "peer" | "shared") {
        const fail = (code: HostErrorCode, message: string) =>
            channel.send({ kind: "reply", id, ok: false, source: "host", code, message });
        if (beside !== undefined && !isBeside(beside)) return fail("bad-arguments", `the byte values of a call are bytes, at most ${CALL_BYTES_MAX} of them together (8 MiB)`);
        this.moment(channel.app);
        void this.pluginFor(channel)
            .then(
                (there) => {
                    if (this.ended) return fail("session-ended", "the session ended");
                    // NOT ANSWERED BY A PLUGIN THE PAGE WAS NOT BUILT FOR: refused, in the words the page was told.
                    const apart = this.apart.get(channel);
                    if (apart !== undefined) return fail("unavailable", apart);
                    if (!there) return fail("unavailable", `${channel.app} has no client plugin`);
                    // THROUGH THE DOCK another app's view can be shown over the one that asked, with nobody
                    // navigating: a request made on a dock's channel is carried so (`Broker::show_others_for`).
                    const broker = this.broker!;
                    const now = this.deps.now();
                    const packed = typeof args !== "string" && !internal;
                    if (packed && !this.channels.has(channel)) return;
                    const outcome =
                        typeof args !== "string"
                            ? internal === "shared"
                                ? broker.sharedChanged(channel.app, args, now)
                                : internal === "peer"
                                  ? broker.peerCall(channel.app, method, args, now)
                                  : broker.pageCall(channel.app, method, args, now, isDocked(channel))
                            : beside
                              ? broker.callBeside(channel.app, method, args, beside, isDocked(channel), now)
                              : isDocked(channel)
                                ? broker.callShown(channel.app, method, args, now)
                                : broker.call(channel.app, method, args, now);
                    if (outcome.error !== null) {
                        const none = /no method|has no method|unknown method/i.test(outcome.error);
                        fail(none ? "no-method" : "bad-arguments", outcome.error);
                    } else {
                        this.open.set(outcome.request, { channel, id, ...(reads === true ? { reads } : {}), ...(packed ? { packed: true as const } : {}) });
                        this.underWay.add(outcome.request);
                    }
                    this.process(outcome);
                },
                (e) => fail("unavailable", String((e as Error)?.message ?? e)),
            )
            .catch((e) => fail("unavailable", String(e)));
    }

    /**
     * Resolves once NO CALL OF A PAGE IS UNDER WAY at a plugin (at once if none is; and when the host ends). For
     * whoever ends a host nobody is on any more (remote.ts `lastGone`): what a plugin was in the middle of (keeping
     * what it was told in its tables, a read it follows a write with) is finished first. Nothing is waited for in
     * time here: the one who asks sets the bound.
     */
    settled(): Promise<void> {
        if (this.ended || (this.underWay.size === 0 && this.keeping === 0)) return Promise.resolve();
        return new Promise((resolve) => this.whenSettled.push(resolve));
    }
    /** The plugin answered the call `request` (or the host is over: no number): told to whoever waits for the last. */
    private callOver(request?: number) {
        if (request === undefined) this.underWay.clear();
        else if (!this.underWay.delete(request)) return;
        this.tellSettled();
    }
    /** A write to a plugin's tables, counted until the store says it is kept (or could not be). */
    private kept<T>(write: Promise<T>): Promise<T> {
        this.keeping += 1;
        const over = () => {
            this.keeping -= 1;
            this.tellSettled();
        };
        write.then(over, over);
        return write;
    }
    private tellSettled() {
        if (!this.ended && (this.underWay.size > 0 || this.keeping > 0)) return;
        const told = this.whenSettled;
        this.whenSettled = [];
        told.forEach((resolve) => resolve());
    }

    /**
     * A page opens a LIVE QUERY on its own app's plugin (`channel.app`: the frame's word, from the page's origin; a
     * page names no app). `query` is bytes and is passed as they are. Every answer is a `live` with `id`, until a
     * `live-end` with it. The rule of who may ask is the call's: the broker is asked as the app's own view. At most
     * `MAX_LIVE_PER_PAGE` are open for a page; a number of the page's that is open is not opened again.
     * `reads`: THE QUERY ONLY READS, by the frame's word (`Open.reads`): kept for as long as it is open.
     */
    live(channel: Channel, id: number, query: Uint8Array, reads?: true) {
        const end = (message: string) => channel.send({ kind: "live-end", id, message });
        let mine = this.lives.get(channel);
        if (mine?.has(id)) return;
        if (!this.channels.has(channel)) return end("the page is not attached");
        if ((mine?.size ?? 0) >= MAX_LIVE_PER_PAGE) return end(`too many live queries are open on this page (${MAX_LIVE_PER_PAGE}): stop one first`);
        if (!mine) this.lives.set(channel, (mine = new Map()));
        mine.set(id, undefined);
        this.moment(channel.app);
        /** Whether the page still wants it: not stopped, and not gone, while its plugin was started. */
        const wanted = () => this.lives.get(channel) === mine && mine!.has(id) && mine!.get(id) === undefined;
        const fail = (message: string) => {
            if (!wanted()) return;
            mine!.delete(id);
            end(message);
        };
        void this.pluginFor(channel).then(
            (there) => {
                if (!wanted()) return;
                if (this.ended) return fail("the session ended");
                const apart = this.apart.get(channel);
                if (apart !== undefined) return fail(apart);
                if (!there) return fail(`${channel.app} has no client plugin`);
                const outcome = this.broker!.live(channel.app, query, this.deps.now());
                if (outcome.error !== null) fail(outcome.error);
                else {
                    mine!.set(id, outcome.request);
                    this.open.set(outcome.request, { channel, id, live: true, ...(reads === true ? { reads } : {}) });
                }
                this.process(outcome);
            },
            (e) => fail(String((e as Error)?.message ?? e)),
        );
    }

    /** The page lets go of its live query `id`: it is told nothing more of it, and the plugin that serves it is told. */
    liveStop(channel: Channel, id: number) {
        const mine = this.lives.get(channel);
        if (!mine?.has(id)) return;
        const request = mine.get(id);
        mine.delete(id);
        if (request === undefined) return;
        this.open.delete(request);
        if (this.broker && !this.ended) this.process(this.broker.cancel(channel.app, request, this.deps.now()));
    }

    /**
     * The network's name, for a page's own chrome. THE HOST'S OWN QUERY, not
     * a plugin's: one stamped query of the branding service as the host's
     * user (a guest's token is taken too), kept in memory with its block.
     * It is asked again after the event socket is made again (the node may
     * be another, or the name may have changed while nothing was heard); a
     * query that failed is not kept. Nothing polls.
     */
    networkName(channel: Channel, id: number) {
        const asked = (this.network ??= this.deps
            .stamped(BRANDING, GRAPHQL, new TextEncoder().encode(NETWORK_NAME_QUERY), this.floorOf([channel]))
            .then(({ body, block }) => {
                this.raise([channel], block);
                const name = JSON.parse(new TextDecoder().decode(body))?.data?.networkName;
                if (typeof name !== "string") throw new Error("the branding service did not answer a name");
                return { name, block };
            }));
        asked.then(
            ({ name, block }) => channel.send({ kind: "network-name", id, ok: true, name, block }),
            (e) => {
                if (this.network === asked) this.network = undefined;
                channel.send({ kind: "network-name", id, ok: false, message: String((e as Error)?.message ?? e) });
            },
        );
    }

    /**
     * The token was replaced: the socket is made again as who the new token
     * says. Every subscription ends as `lost` and its plugin asks again.
     */
    renewed() {
        // (Not a loss: the socket tells "connecting", so a page is "starting" until the new connection speaks. events.ts.)
        this.socket?.reconnect("the sign-in was renewed");
        // A page whose app's plugin could not be had while the node refused the old token (deps.ts,
        // `loadPlugin`: that load failed, and a failed load is forgotten) is served again now, with
        // the new one: it does not stay "stale" until somebody loads the page again. An app that HAS
        // no plugin (the node said "not there") is not asked about again.
        for (const channel of this.channels) if (!this.plugins.has(channel.app)) this.serve(channel);
    }

    /** The host is over (another account): what was open is answered so. */
    end() {
        this.ended = true;
        this.deps.shared?.close();
        this.socket?.stop();
        // (The subscriptions that are held are dropped: no moment passes one on after this.)
        this.held.clear();
        this.passedOn.clear();
        this.saidHeld.clear();
        this.deps.clearTimeout(this.timer);
        for (const { channel, id, live } of this.open.values())
            channel.send(live ? { kind: "live-end", id, message: "the session ended" } : { kind: "reply", id, ok: false, source: "host", code: "session-ended", message: "the session ended" });
        this.open.clear();
        this.callOver();
        for (const wake of this.wakes.values()) this.deps.clearTimeout(wake.timer);
        this.wakes.clear();
        this.asks.clear();
        this.lives.clear();
        this.channels.clear();
        this.served.clear();
        this.floors.clear();
        this.apart.clear();
        this.checked.clear();
        this.checks.clear();
        this.waits.clear();
    }

    // --------------------------------------------------------- plugins

    /**
     * The host's own start: the broker, once. A START THAT FAILED IS NOT KEPT (gofractally/psibase#3153): whoever
     * was waiting for it gets that one failure, and the next ask starts anew. Kept, it answered every later ask of
     * the host's life with the words of the first failure, whatever had changed since: a person's "Try again" could
     * start nothing, and only loading the tab again helped. Nothing starts it by the clock: an ask does.
     */
    private start(): Promise<void> {
        if (this.starting) return this.starting;
        const starting = this.deps
            .broker()
            .then((module) =>
                this.withRoom("the host's own start", () =>
                    Broker.start(module, this.deps.told ?? this.deps.user, this.deps.chain, (line) => this.deps.log(`[broker] ${line}`)),
                ),
            )
            .then((broker) => {
                this.broker = broker;
                // A signed-in user's fuel is kept up by the resource app's plugin, asked by the broker itself.
                if (this.deps.user) broker.setFuelApp(FUEL_APP);
                // Which verify services an app's plugin may name in evidence is this host's to say, from
                // the chain (`verifiers` below). Nobody signed in: no transaction, so nothing is listed.
                if (this.deps.user) broker.listsVerifiers();
                // A plugin is started for an app when a page of it is open, AND when another plugin
                // addresses it (`load_plugin` below): one app's plugin calls another's whether or
                // not the user has that app's page open.
                broker.loadsPlugins();
            });
        this.starting = starting;
        starting.catch(() => {
            if (this.starting === starting) this.starting = undefined;
        });
        return starting;
    }

    /**
     * One start of a Wasm module (the broker's, a plugin's), with room made for it where the engine refused it for
     * want of a memory (./room.ts): the pages are asked, and the start is tried again, a bounded number of times.
     */
    private withRoom<T>(what: string, start: () => Promise<T>): Promise<T> {
        const makeRoom = this.deps.makeRoom;
        return startWithRoom(
            start,
            makeRoom &&
                (() => {
                    this.deps.log(`${what} was refused for want of a Wasm memory: the pages are asked to make room`);
                    return makeRoom();
                }),
        );
    }

    // Refresh derived views only in plugins already running. Replication
    // itself never loads an app. This synthetic read has no UI or signing authority.
    async sharedChanged(app: string, tables: string[], keys: ReadonlyMap<string, Uint8Array[]>) {
        if (this.ended || !(await this.plugins.get(app)) || this.ended) return;
        for (const table of tables) {
            if (!isSharedTable(app, table) && !(Object.hasOwn(sharedTables, app) && sharedTables[app].includes(table))) continue;
            const changed = keys.get(table) ?? [];
            for (let offset = 0; offset < changed.length; offset += 64) {
                await new Promise<void>((done) => {
                    const channel: Channel = { app, send: () => done() };
                    this.invoke(channel, 0, "shared_changed", tableWire.changed.encode({ table, keys: changed.slice(offset, offset + 64) }), undefined, true, "shared");
                });
            }
        }
    }

    /** Starts `app`'s client plugin once. False: the app has none. */
    plugin(app: string): Promise<boolean> {
        // Before anything is fetched for a name: it must be an account's.
        if (!validApp(app)) return Promise.resolve(false);
        let started = this.plugins.get(app);
        if (!started) {
            started = (async () => {
                // What a plugin needs before it can answer is asked for AT ONCE, not one after the
                // other: its file, the broker (deps.ts), and the connection its subscription will
                // travel on. That last one only for a signed-in user (a guest is told of blocks
                // only, when a plugin asks) and only for an app whose plugin subscribed the last
                // time it ran here: no connection is opened for a plugin that will not use it.
                const habit = this.deps.user ? this.deps.subscribed.get(app).catch(() => false) : Promise.resolve(false);
                void habit.then((subscribed) => {
                    if (subscribed && !this.ended) this.events().prepare();
                });
                // (The block the node's answer is of: its stamp on the file; without one, the block the node had been seen at when it was asked.)
                const seen = this.seen;
                const [source] = await Promise.all([this.deps.loadPlugin(app), this.start()]);
                if (!source) {
                    this.files.set(app, { runs: false, tag: undefined, asOf: seen });
                    return false;
                }
                await this.run(app, source, source instanceof WebAssembly.Module ? seen : blockNumber(Number(source.headers.get("Psibase-Block") ?? 0)) || seen);
                // A plugin that subscribed last time and has not by now no longer does: forgotten.
                void habit.then((subscribed) => {
                    if (subscribed)
                        this.deps.setTimeout(() => {
                            if (!this.ended && !this.subscribers.has(app)) void this.deps.subscribed.set(app, false);
                        }, PREPARED_MS);
                });
                return true;
            })();
            this.plugins.set(app, started);
            // A load that failed is tried again by the next page that asks.
            started.catch(() => this.plugins.delete(app));
            // A page of the app that was told its plugin could not be started (an earlier start failed; this one was
            // asked for by a call or a live query of a page: "try again") is told what came of this start: it is
            // not left "stale" with the old reason when the plugin now runs.
            void started.then(
                () => {
                    for (const channel of [...this.unstarted]) if (channel.app === app && this.channels.has(channel)) this.serve(channel);
                },
                () => undefined,
            );
        }
        return started;
    }

    /**
     * STARTS `source` AS `app`'S CLIENT PLUGIN, in the place of the instance that runs if one does. The broker ends
     * that one as it adds this (what it was to answer fails as `instance-ended`, what it had asked is forgotten)
     * and tells this host nothing of what the ended instance had asked of it: that is dropped here (`instanceOver`).
     * THROWS, WITH NOTHING CHANGED, where the file is no client plugin, is of a contract this host does not run, or
     * has a schema the broker cannot read: what ran still runs. A start the engine refused for want of a Wasm memory
     * is tried again once the pages have made room (`withRoom`), for a first start and for a replacement alike.
     */
    private async run(app: string, source: WebAssembly.Module | Response, asOf: number) {
        const tag = source instanceof WebAssembly.Module ? undefined : source.headers.get("ETag") || undefined;
        const module = source instanceof WebAssembly.Module ? source : await compilePlugin(app, source);
        const running = await this.withRoom(`the start of ${app}'s plugin`, () => startPlugin(app, module, (line) => this.deps.log(`[${app}] ${line}`), this.deps.now));
        const schema = running.schema();
        const outcome = this.broker!.addPlugin(app, running, this.deps.now());
        if (outcome.error != null) throw new Error(outcome.error);
        const before = this.files.get(app);
        if (before?.runs) this.instanceOver(app);
        this.schemas.set(app, schema);
        this.files.set(app, { runs: true, tag, asOf });
        if (before) {
            // (Not the first answer for this app: whoever asks from here on is answered by this one.)
            this.plugins.set(app, Promise.resolve(true));
            this.leftBehind(app);
        }
        // (After the pages of before were set apart: what the new instance says at its start is not theirs.)
        this.process(outcome);
    }

    // --------------------------- a plugin that was upgraded on the network

    /** The block an answer about `app`'s file must be of, at least, for everything the node told (or could not tell this host) to be in it. */
    private need(app: string): number {
        return Math.max(this.heardFrom ?? 0, this.changed.get(app) ?? 0);
    }

    /**
     * WHETHER THE NODE MAY GIVE ANOTHER FILE for `app`'s client plugin than it gave this host last
     * (gofractally/psibase#2705). It may where the node TOLD that the app's site changed in a block after the one
     * its answer is known to be of. And WHAT THIS HOST COULD NOT HEAR IT DOES NOT ASSUME: it may while the host
     * hears of no changed site at all (no event connection: a user's host has one once a plugin of it subscribed,
     * a guest's never hears), and for an answer of a block before the one the host hears from. Not for an app whose
     * file is on its way (it is being asked for now), and not for a file that came with no content id.
     */
    private mayHaveChanged(app: string): boolean {
        const file = this.files.get(app);
        if (!file || (file.runs && file.tag === undefined)) return false;
        return this.heardFrom === undefined || file.asOf < this.need(app);
    }

    /**
     * A PAGE CONNECTS: THIS IS THE ONLY MOMENT A PLUGIN IS REPLACED. Never in the middle of a page's use of it
     * because an event came, and never on a clock. Where the node may give another file than this host has
     * (`mayHaveChanged`), the file is asked for again, conditionally, and the page is answered by nothing until the
     * node has said (`pluginFor`):
     *   - for THE PAGE'S OWN APP;
     *   - for every app whose plugin runs here WITH NO PAGE OF ITS OWN (no attached channel is its app's): one that
     *     another app's plugin addressed (`load_plugin`), the fuel app's, the wallet's. It has no page that could
     *     connect, so any page's connect is its moment: a person with only the exchange open has the wallet's new
     *     plugin after loading the exchange again. A plugin that HAS a page is left to that page's connect.
     * TWO PAGES THAT CONNECT AT ONCE ASK ONCE: the answer on its way is the second page's too, unless the node told
     * of a later change after it was asked for.
     */
    private fresh(channel: Channel) {
        if (this.ended) return;
        const waits: Promise<void>[] = [];
        if (this.mayHaveChanged(channel.app)) {
            const own = this.check(channel.app);
            own.pages.add(channel);
            this.checked.set(channel, own);
            waits.push(own.done);
        }
        for (const app of this.files.keys())
            if (app !== channel.app && this.mayHaveChanged(app) && !this.hasPage(app)) waits.push(this.check(app).done);
        if (waits.length === 0) return;
        const all = Promise.all(waits).then(() => undefined);
        this.waits.set(channel, all);
        void all.then(() => {
            if (this.waits.get(channel) === all) this.waits.delete(channel);
        });
    }

    /** Whether an attached channel is `app`'s: a page of it, its view in the terminal, or the dock's own channel to its plugin. */
    private hasPage(app: string): boolean {
        for (const channel of this.channels) if (channel.app === app) return true;
        return false;
    }

    /** `app`'s file is asked for again: the asking that is under way, if what it asked for covers what is needed now; otherwise one more, after it. */
    private check(app: string): Check {
        const need = this.need(app);
        const under = this.checks.get(app);
        if (under && under.need >= need) return under;
        const mine: Check = { need, pages: new Set(), done: Promise.resolve() };
        mine.done = (under?.done ?? Promise.resolve())
            .then(() => this.askAgain(app, mine))
            // THE NODE COULD NOT BE ASKED: nothing is known, so nothing changes. What runs keeps running, and the next page that connects asks.
            .catch((e) => this.deps.log(`${app}: its client plugin could not be asked for again: ${String((e as Error)?.message ?? e)}`))
            .then(() => {
                if (this.checks.get(app) === mine) this.checks.delete(app);
                for (const page of mine.pages) if (this.checked.get(page) === mine) this.checked.delete(page);
            });
        this.checks.set(app, mine);
        return mine;
    }

    /** `channel`'s app's plugin, for the page: after everything its connect waits for (`fresh`), where it waits. */
    private pluginFor(channel: Channel): Promise<boolean> {
        const wait = this.waits.get(channel);
        return wait ? wait.then(() => this.plugin(channel.app)) : this.plugin(channel.app);
    }

    /**
     * ASKS THE NODE FOR `app`'S CLIENT PLUGIN FILE AGAIN, for the pages that connected (`check.pages`), and does
     * what its answer says:
     *   - THE SAME FILE (or still none): nothing is restarted and nothing a plugin holds is touched; what is known
     *     is only of a later block now.
     *   - ANOTHER FILE: it is started in the place of the one that runs (`run`). The pages that connected are
     *     answered by it; every other page of the app is told to load again and is refused from then on
     *     (`leftBehind`). If it does NOT START, the one that runs keeps running for the pages it has, and the pages
     *     that connected are told why and are answered by neither.
     *   - NONE where one runs: `gone`.
     *   - THE NODE COULD NOT BE ASKED: nothing is known, so nothing changes, and the next page that connects asks.
     * An answer that is not known to be of the block that was needed (the node did not get there in the time it
     * waits; a "same" comes without a stamp, and counts as of the block the node had been SEEN at when it was
     * asked) settles nothing for later: the next page that connects asks again.
     */
    private async askAgain(app: string, check: Check): Promise<void> {
        const file = this.files.get(app);
        // (An answer asked for before this one settled it, or the host is over.)
        if (this.ended || !file || !this.mayHaveChanged(app)) return;
        const seen = this.seen;
        const again = await this.deps.pluginAgain(app, file.runs ? file.tag : undefined, this.need(app));
        if (this.ended || this.files.get(app) !== file) return;
        const stamp = blockNumber(again.block);
        this.saw(stamp);
        const asOf = stamp || seen;
        // The app's site was asked about again: its terminal view is asked for again too, by whoever asks next.
        this.viewFiles.delete(app);
        if (again.file === "same" || (again.file === "none" && !file.runs)) return void (file.asOf = Math.max(file.asOf, asOf));
        if (again.file === "none") return this.gone(app, asOf);
        try {
            await this.run(app, again.file, asOf);
        } catch (e) {
            const why = String((e as Error)?.message ?? e);
            this.deps.log(`${app}: its client plugin on the network is another, and it does not start: ${why}`);
            for (const page of check.pages) this.apart.set(page, `${app} was updated on the network, and its new client plugin does not start: ${why}`);
        }
    }

    /**
     * THE PAGES OF `app` THAT WERE OPEN BEFORE ITS PLUGIN WAS REPLACED (every one but those whose connect waited for
     * the answer): each was built for the plugin before. It is told so, once, in a state that says to load the page
     * again, and from then on its calls and live queries are refused in those words (`apart`): it is NOT answered by
     * a plugin it was not built for. Only what comes from the app's own site: its pages, and its view in the
     * network's terminal. THE DOCK'S OWN CHANNEL to an app's plugin is the dock's code, which an app's upgrade does
     * not replace and loading the dock again would not change: it goes on with the plugin that runs.
     */
    private leftBehind(app: string) {
        const words = reloadWords(app);
        for (const channel of this.channels) {
            if (channel.app !== app || this.checked.has(channel) || this.apart.has(channel)) continue;
            if (channel.page !== true && !isTerminal(channel)) continue;
            this.apart.set(channel, words);
            channel.send({ kind: "state", state: { ...this.stateFor(app, false), status: "stale", reason: words } });
        }
    }

    /**
     * THE APP HAS NO CLIENT PLUGIN ANY MORE: the node said "not there" for the file a plugin runs from. From here on
     * it is as for an app that never had one (`plugin` answers false: a page is told so, and its calls are refused);
     * the pages that were open are told to load again; what they had open at the plugin is answered; and what this
     * host held for the instance is dropped. THE MODULE ITSELF STAYS IN THE BROKER, which ends an instance only by
     * starting another (rust/psibase_broker): this host asks it nothing more and gives it nothing more (`hostCall`).
     */
    private gone(app: string, asOf: number) {
        this.deps.log(`${app} has no client plugin on the network any more: the one that ran is asked nothing more`);
        this.instanceOver(app);
        this.schemas.delete(app);
        this.files.set(app, { runs: false, tag: undefined, asOf });
        this.plugins.set(app, Promise.resolve(false));
        this.leftBehind(app);
        const words = `${app} has no client plugin`;
        for (const [request, open] of [...this.open]) {
            if (open.channel.app !== app) continue;
            this.open.delete(request);
            this.refused.delete(request);
            this.keyRefused.delete(request);
            if (open.live) {
                this.lives.get(open.channel)?.delete(open.id);
                open.channel.send({ kind: "live-end", id: open.id, message: words });
                this.process(this.broker!.cancel(app, request, this.deps.now()));
            } else {
                open.channel.send({ kind: "reply", id: open.id, ok: false, source: "host", code: "unavailable", message: words });
                this.callOver(request);
            }
        }
    }

    /**
     * What this host held FOR THE INSTANCE of `app`'s plugin that is over: its subscriptions (the node is told; the
     * instance is not, it is gone), ITS SUBSCRIPTIONS THAT WERE HELD (`held`: each is a call of the instance that is
     * gone, and with the count dropped below the app's next moment would pass it on: the node asked for what nobody
     * hears), and the counts of its reads and subscriptions that failed (what the one before could not read is no
     * reason to make its successor wait).
     *
     * AND WHAT WAS SAID OF THEM (`saysHeld`) IS OVER WITH IT:
     *   - ITS SUBSCRIPTIONS THAT WERE PASSED ON AND ARE NOT ANSWERED (`passedOn`: a page that connects is a moment of
     *     the app, so the connect that brings the new plugin may have passed one on a moment before). Its
     *     subscription is dropped above, so no answer ever comes for the call: left there, the app counted as on
     *     hold for as long as the host lived, and every page of it was told "not live" with nothing held.
     *   - THAT ITS PAGES WERE TOLD SO (`saidHeld`). Nobody is owed the "live" that ends it: the pages that were told
     *     are set apart (`leftBehind`, which follows this wherever it is called) or are being connected, and those
     *     are told what holds when they are served (`serve`). Left there, the next turn of the host told the app's
     *     pages "live": a second time to the page that connected, and to a page of an app that has no plugin (`gone`).
     */
    private instanceOver(app: string) {
        for (const [number, sub] of [...this.subs]) {
            if (sub.app !== app) continue;
            this.subs.delete(number);
            if (!sub.head) this.socket?.unsubscribe(number);
        }
        for (const [id, held] of [...this.held]) if (held.app === app) this.held.delete(id);
        for (const [id, whose] of [...this.passedOn]) if (whose === app) this.passedOn.delete(id);
        this.saidHeld.delete(app);
        this.failedSubs.delete(app);
        this.failedReads.delete(app);
    }

    /**
     * THE NODE TOLD OF A CHANGED SITE (site-changed.ts). FOR AN APP THIS HOST HAS NOT ASKED FOR, NOTHING: the event
     * is read and one name is looked up (every host that listens is told of every such change on the network, and
     * anybody can cause one by writing to their own site). For an app it runs, nothing is fetched and nothing is
     * restarted either: the block is noted, so that the app's file is asked for again when a page of the app next
     * connects (`fresh`), and the pages of the app that are open are told, ONCE, that the app was updated: not for
     * a file that is of this block already, and not again while the file is still of before a change they were
     * told of.
     */
    private siteChanged(block: number, body: Uint8Array) {
        const app = pluginMayHaveChanged(body);
        if (app === undefined || !this.plugins.has(app)) return;
        const before = this.changed.get(app) ?? 0;
        if (block <= before) return;
        this.changed.set(app, block);
        const file = this.files.get(app);
        if (!file || file.asOf >= block || file.asOf < before) return;
        for (const channel of this.channels)
            if (channel.app === app && !this.apart.has(channel)) channel.send({ kind: "app-updated", session: this.deps.session, block });
    }

    // ------------------------------------------------- what comes out

    /**
     * WHAT THE EVENT SOCKET'S STATE IS TO A PAGE whose plugin runs.
     *   - No socket yet (no plugin follows anything), or its FIRST connection under way: "live". The plugin runs,
     *     and nothing it follows is behind, for nothing was followed before. The first connection is not a
     *     connection made AGAIN, so it is no "starting": a page that was told "live" when its plugin started is told
     *     nothing until something comes of it, and then only what is new to it ("not live", "stale"; the node's
     *     word that the socket is subscribed is "live", which it was told).
     *   - A LATER connection under way (after a drop, or for a new token): "starting", until it is subscribed.
     *   - Otherwise the socket's own word.
     */
    private socketWord(): Pick<HostState, "status" | "reason"> {
        const s = this.socketState;
        if (!s || s.status === "live" || (s.status === "connecting" && !this.socketSpoke)) return { status: "live", reason: "" };
        if (s.status === "connecting") return { status: "starting", reason: "" };
        return { status: s.status, reason: s.reason };
    }

    private stateFor(app: string, loaded: boolean): HostState {
        const base = { user: this.deps.told ?? this.deps.user, service: app, session: this.deps.session };
        if (!loaded) return { ...base, status: "starting", reason: "" };
        return { ...base, ...this.socketWord() };
    }

    /**
     * WHAT A CHANNEL WHOSE APP'S PLUGIN RUNS IS TOLD: the socket's word; and A PAGE of an app of which a subscription
     * is held, where the socket's word is "live", that what it shows is NOT LIVE (`saysHeld`).
     */
    private stateTo(channel: Channel): HostState {
        const state = this.stateFor(channel.app, true);
        return state.status === "live" && channel.page === true && this.quiet().has(channel.app) ? { ...state, status: "not live", reason: HELD_REASON } : state;
    }

    /** The apps of which a subscription is held, or was held and is not answered yet (`saysHeld`). None for a guest. */
    private quiet(): Set<string> {
        return new Set(this.deps.user ? [...Array.from(this.held.values(), (held) => held.app), ...this.passedOn.values()] : []);
    }

    /**
     * A HELD SUBSCRIPTION IS SAID, NOT KEPT SILENT. While a subscription of an app's is held (`due`) nothing of the
     * app is followed: what its plugin holds is as of its last answer, and nobody asks for more until a person's
     * moment. The plugin is told nothing new (its call stays open), so a page that shows what its plugin says went
     * on saying that it is live (seen on a node, 2026-12-21: an exchange's page, for a minute, while nothing was
     * asked for it). So THE HOST SAYS IT, in the state it tells the app's PAGES: "not live", with `HELD_REASON`,
     * from the hold until the subscription is passed on AND ANSWERED (`passedOn`: until its answer nothing is
     * followed yet; one the node refuses again is held again, and nothing new is said); then "live" again.
     *   - A page is told when that CHANGED for its app, once: this is called wherever it may have, and tells at the
     *     end of the host's turn (`depth`), so a subscription let go of and another held in one turn say nothing.
     *   - ONLY PAGES (`Channel.page`), not the dock's own channel to an app's plugin: the dock takes "not live"
     *     there for a host that lost the network (it ends that channel's live queries and shows what it had, without
     *     the reason and the "Try again" of a query that failed). A held subscription is not that.
     *   - NOT A PAGE THAT WAS SET APART (`apart`: told to load again, or that its app's new plugin does not start):
     *     it is not answered by the plugin whose subscription this is, and a state told to it after its "stale"
     *     would read as if it were served again.
     *   - NOT A GUEST'S: nothing of a service is followed for a guest at all, and its plugin was told so
     *     (`not-signed-in`).
     *   - While the socket's own word is not "live", that word is what a page was told and is told (`stateTo`).
     * No timer is set for it: it is said when it happens, at a hold, a moment, an answer or a let-go.
     */
    private saysHeld() {
        if (this.depth > 0 || (this.held.size === 0 && this.passedOn.size === 0 && this.saidHeld.size === 0)) return;
        const quiet = this.quiet();
        for (const app of new Set([...quiet, ...this.saidHeld])) {
            if (quiet.has(app) === this.saidHeld.has(app)) continue;
            if (quiet.has(app)) this.saidHeld.add(app);
            else this.saidHeld.delete(app);
            if (this.socketWord().status !== "live") continue;
            for (const channel of this.channels)
                if (channel.app === app && channel.page === true && this.plugins.has(app) && !this.apart.has(channel))
                    channel.send({ kind: "state", state: this.stateTo(channel) });
        }
    }

    /** An outcome of the broker's is carried out (`carryOut`); what the turn changed for pages is told when it is over (`saysHeld`). */
    private process(outcome: Outcome) {
        ++this.depth;
        try {
            this.carryOut(outcome);
        } finally {
            --this.depth;
        }
        this.saysHeld();
    }

    private carryOut(outcome: Outcome) {
        for (const line of outcome.log) this.deps.log(`[broker] ${line}`);
        // BEFORE THIS OUTCOME'S REPLIES ARE ANSWERED: which requests ended because another app's plugin asked for
        // its view and was not shown. The broker hands out that plugin's `present` (a notification) and the asking
        // call's `needs-user` refusal IN THE SAME OUTCOME, the host call after the reply; the reply is what offers
        // the page the hop to that app's approval page, so what it needs is noted first. Nothing else of a host
        // call is done out of its turn: each is still carried out below, after the replies, as before.
        for (const call of outcome.hostCalls) this.noteRefused(call);
        const answered: number[] = [];
        for (const message of outcome.outside) {
            const app = message.to.split("/")[0];
            if (message.inReplyTo !== null) {
                const asked = this.open.get(message.inReplyTo);
                // (A call is answered once: whatever the plugin says to it first, it is under way no more. Said when
                // this outcome has been carried out, below: its host calls are part of the answer.)
                if (!asked?.live && this.underWay.has(message.inReplyTo)) answered.push(message.inReplyTo);
                if (!asked) continue;
                if (asked.live) {
                    // A LIVE QUERY'S ANSWER: the request stays open for the next. Its bytes go on as they came.
                    if (message.method === "next" && message.live) {
                        asked.channel.send({ kind: "live", id: asked.id, block: message.live.block, pending: message.live.pending, followed: message.live.followed, answer: message.live.answer });
                        continue;
                    }
                    // Its end: the plugin's own ("ok"), or why, in words.
                    this.open.delete(message.inReplyTo);
                    this.lives.get(asked.channel)?.delete(asked.id);
                    let why: string | undefined;
                    if (message.method !== "ok") {
                        try {
                            why = String(JSON.parse(message.json));
                        } catch {
                            why = message.json;
                        }
                    }
                    asked.channel.send({ kind: "live-end", id: asked.id, ...(why === undefined ? {} : { message: why }) });
                    continue;
                }
                this.open.delete(message.inReplyTo);
                // THIS DEVICE COULD NOT SIGN FOR THE ACCOUNT in this call (`keyRefused`, noted where the signing step
                // refused its transaction; gofractally/psibase#2905). THE DOCK IS TOLD AFTER THE PAGE IS ANSWERED,
                // whatever the answer is (`told`): nobody is moved from under a call that still waits.
                const key = this.keyRefused.get(message.inReplyTo);
                this.keyRefused.delete(message.inReplyTo);
                const told = () => {
                    if (key) this.sayKeyNeeded(asked.channel, key);
                };
                if (message.method === "next") {
                    // A CALL IS ANSWERED ONCE. What answers more than once is opened as a live query; the plugin
                    // that began to answer this one so is told that nobody waits.
                    this.refused.delete(message.inReplyTo);
                    asked.channel.send({ kind: "reply", id: asked.id, ok: false, source: "host", message: `${app}'s plugin answers this more than once: a page opens it as a live query` });
                    told();
                    if (this.broker && !this.ended) this.process(this.broker.cancel(app, message.inReplyTo, this.deps.now()));
                    continue;
                }
                if (message.method === "error" && key) {
                    // THE HOST'S OWN ANSWER, whatever the plugin made of the refusal: one sentence that says nothing
                    // was sent and that it can be done again, with the code `key-needed`. The supervisor's text for
                    // its plugins (`needs-user: ...`) does not reach the person, and no hop is offered: there is no
                    // approval page to go to.
                    this.refused.delete(message.inReplyTo);
                    asked.channel.send({ kind: "reply", id: asked.id, ok: false, source: "host", code: "key-needed", message: keyNeededWords(this.deps.user) });
                    told();
                } else if (message.method === "error") {
                    let text: string;
                    try {
                        text = message.packed ? utf8.decode(message.packed)
                            : asked.packed ? "Missing packed error"
                            : message.json ? String(JSON.parse(message.json)) : "plugin refresh failed";
                    } catch {
                        text = asked.packed ? "Invalid packed error" : message.json;
                    }
                    const timeout = text === "timeout" || text.startsWith("unknown-outcome");
                    // ANOTHER APP'S `needs-user` ended this call, and this host saw that app's plugin ask for its
                    // view on this very chain: the page is offered the hop to that app's approval page. Whose page
                    // and which request are the broker's stamp and that plugin's own id, noted then; nothing is
                    // read out of the message.
                    const need = this.refused.get(message.inReplyTo);
                    this.refused.delete(message.inReplyTo);
                    const hop = need && text.startsWith(`needs-user: ${need.app} ${need.request}: `) ? this.offer(asked.channel, need) : undefined;
                    asked.channel.send({
                        kind: "reply",
                        id: asked.id,
                        ok: false,
                        source: "plugin",
                        ...(timeout ? { code: "timeout" as const } : {}),
                        message: text,
                        ...(hop ? { needsUser: { app: need!.app, hop } } : {}),
                    });
                } else {
                    this.refused.delete(message.inReplyTo);
                    if (message.packed) {
                        asked.channel.send({ kind: "reply", id: asked.id, ok: true, json: "", packed: pageBytes(message.packed) });
                        told();
                        continue;
                    }
                    if (asked.packed) {
                        asked.channel.send({ kind: "reply", id: asked.id, ok: false, source: "host", code: "unavailable", message: "Missing packed reply" });
                        told();
                        continue;
                    }
                    const body = this.deps.pql?.displayAccounts(app, message.json, this.floorOf([asked.channel])) ?? message.json;
                    // (The result's byte values, where the call was made with its own beside it, go with the JSON.)
                    const beside = message.beside ? { beside: message.beside } : {};
                    // (A plugin that answers its page as done after the signing step refused is not overruled; the dock is told all the same, after the answer.)
                    const send = (json: string) => {
                        asked.channel.send({ kind: "reply", id: asked.id, ok: true, json, ...beside });
                        told();
                    };
                    if (typeof body === "string") send(body);
                    else {
                        const epoch = this.epoch;
                        const unavailable = () => {
                            asked.channel.send({
                                kind: "reply", id: asked.id, ok: false, source: "host", code: "unavailable",
                                message: "Could not verify the account names in this result. Check your activity before retrying.",
                            });
                            told();
                        };
                        void body.then((json) => {
                            if (this.channels.has(asked.channel)) {
                                if (epoch === this.epoch) send(json);
                                else unavailable();
                            }
                        }, () => {
                            if (this.channels.has(asked.channel)) unavailable();
                        });
                    }
                }
            } else if (message.method.startsWith(HOST_EVENT)) {
                // A name of the HOST's own events (`REQUEST_WAITING`): not a plugin's to emit.
                this.deps.log(`${app}: its plugin emitted ${JSON.stringify(message.method.slice(0, 40))}, a name of the host's own events: not passed on`);
            } else {
                // (A page set apart is not this instance's, and is sent nothing of it: `apart`. Asked again when the
                // names are there, since a page may be set apart while they are looked up.)
                const eligible = [...this.channels].filter((channel) => channel.app === app && !this.apart.has(channel));
                const pages = eligible.filter((channel) => !channel.packed);
                if (message.packed) {
                    const packed = pageBytes(message.packed);
                    for (const page of eligible) {
                        if (page.packed && ownPage(page))
                            page.send({ kind: "event", session: this.deps.session, name: message.method, json: "", packed, ...eventBlock(this.floors.get(page)) });
                    }
                }
                if (!pages.length) continue;
                let legacy = message.json;
                if (message.packed) {
                    try {
                        legacy = this.broker!.eventJson(app, message.method, message.packed);
                    } catch {
                        this.deps.log(app + ": cannot display event to legacy clients");
                        continue;
                    }
                }
                const body = this.deps.pql?.displayAccounts(app, legacy, this.floorOf(pages)) ?? legacy;
                const epoch = this.epoch;
                const send = (json: string) => {
                    if (epoch !== this.epoch) return;
                    for (const page of pages)
                        if (this.channels.has(page) && !this.apart.has(page))
                            page.send({ kind: "event", session: this.deps.session, name: message.method, json, ...eventBlock(this.floors.get(page)) });
                };
                if (typeof body === "string") send(body);
                else void body.then(send, () => this.deps.log(app + ": event withheld because an account name could not be verified"));
            }
        }
        // (A question to the person is up while a call it was asked in is open: `backgroundAsk`.)
        if (this.asks.size > 0) this.asksOver();
        for (const call of outcome.hostCalls) this.hostCall(call);
        if (outcome.nextDeadline) this.wake(outcome.nextDeadline);
        for (const request of answered) this.callOver(request);
    }

    private wake(at: number) {
        if (this.timer !== undefined && this.timerAt <= at) return;
        this.deps.clearTimeout(this.timer);
        this.timerAt = at;
        this.timer = this.deps.setTimeout(
            () => {
                this.timer = undefined;
                if (!this.ended) this.process(this.broker!.tick(this.deps.now()));
            },
            Math.max(0, at - this.deps.now()) + 1,
        );
    }

    // A plugin that asks again the moment it is answered (it should pause
    // first: `sleep`) would keep this context busy for ever, answer after
    // answer, with no turn for anything else. Past a burst of answers
    // without a turn in between, each further one waits for a turn.
    private burst = 0;
    private burstReset: unknown;
    private readonly serviceCalls = new Map<number,string>();
    private answer(id: number, method: "ok" | "next" | "error", body: string | Uint8Array) {
        const service = this.serviceCalls.has(id);
        if (method !== "next") this.serviceCalls.delete(id);
        const give = () => {
            if (this.ended) return;
            // (A subscription that was held and passed on is answered now, or failed: `saysHeld`, when this turn is over.)
            this.passedOn.delete(id);
            this.process(typeof body === "string"
                ? this.broker!.hostReply(id, method, body, this.deps.now())
                : service ? this.broker!.serviceReply(id, method === "error", body, this.deps.now())
                : this.broker!.tableReply(id, method === "error", body, this.deps.now()));
        };
        if (this.burstReset === undefined)
            this.burstReset = this.deps.setTimeout(() => {
                this.burstReset = undefined;
                this.burst = 0;
            }, 0);
        if (++this.burst > 200) this.deps.setTimeout(give, 50);
        else give();
    }
    private reply(id: number, method: "ok" | "next", value: unknown) {
        const kind=this.serviceCalls.get(id);
        if (kind) {
            let body:Uint8Array;
            try { body=serviceResult(kind,value); }
            catch { return this.fail(id,"Invalid packed service reply"); }
            this.answer(id,method,body);
            return;
        }
        this.answer(id, method, JSON.stringify(value));
    }
    private fail(id: number, text: string) {
        this.answer(id, "error", this.serviceCalls.has(id) ? utf8.encode(text) : JSON.stringify(text));
    }

    // ---------------------------------------------- the host's services

    /**
     * ANOTHER APP'S PLUGIN asked for its view on a chain this host will not show it for (a `present` that is a
     * notification, for a request of another app's page): noted by the request at the root, for the hop the
     * refusal then offers (`process`, `offer`). The app is the broker's stamp; the request is that plugin's own id
     * for its record, taken only in the form of one. Nothing is noted for a request that is no longer open.
     */
    private noteRefused(call: HostCall) {
        if (call.method !== "present" || !call.notification || call.origin === call.app || !this.open.has(call.root)) return;
        let request: unknown;
        try {
            request = (JSON.parse(call.json) as { request?: unknown } | null)?.request;
        } catch {
            return;
        }
        if (typeof request === "string" && /^[A-Za-z0-9_-]{1,64}$/.test(request)) this.refused.set(call.root, { app: call.app, request });
    }

    /**
     * THE DOCK IS TOLD THAT THIS DEVICE COULD NOT SIGN FOR THE ACCOUNT (gofractally/psibase#2905), on the channel of
     * the page whose call it was and on no other; `carryOut` calls this AFTER that page was answered. Only a page the
     * dock carries has a dock to tell (`isDocked`: a page at its own address is led by nobody, and the terminal
     * page's channel is not one the dock leads for), and only while that page is still there. No account is named:
     * it can only be the dock's own. The dock leads the person to their passkey; this host does nothing more, and
     * sends nothing again.
     */
    private sayKeyNeeded(page: Channel, key: KeyNeeded) {
        if (!isDocked(page) || !this.channels.has(page)) return;
        page.send({ kind: "dock-key-needed", session: this.deps.session, why: key.why, ...(key.enter === undefined ? {} : { enter: key.enter }) });
    }

    /**
     * THE DOCK IS TOLD THAT THIS DEVICE SIGNED A TRANSACTION OF THE ACCOUNT (`why` ""), on the channel of the page
     * the person made it in: FOR EVERY SUCH TRANSACTION. NOTHING IS KEPT OF HAVING SAID IT: this host is shared by
     * tabs, and a count spent by one tab's transaction would leave another tab's dock unheard for good. The dock lets
     * its "once" go by it and by nothing else, and is the same however often it hears it. Never for a transaction
     * sent in the background (the caller's to hold), nor for a page the dock does not lead for.
     */
    private saySigned(page: Channel) {
        if (!isDocked(page) || !this.channels.has(page)) return;
        page.send({ kind: "dock-key-needed", session: this.deps.session, why: "" });
    }

    private hostCall(call: HostCall) {
        const id = call.id;
        if ((globalThis as any).HOST_TRACE) this.deps.log(`host call ${id} ${call.app} ${call.method} ${call.json.slice(0, 200)}`);
        // A STREAM ITS ASKER LET GO OF (the broker's own word, a notification about the call `id`). It has no
        // arguments, and the broker says of a body it has no shape for that it is unreadable: so it is taken
        // here, before the arguments are looked at. (Looked at after them it was never heard: a subscription a
        // plugin dropped stayed open on the node's socket, and nothing counted it: `letGo`.)
        if (call.method === "cancelled") {
            this.serviceCalls.delete(id);
            // (One that is HELD was not asked for, and now never is: `due`. One that was passed on and is not answered
            // is waited for no more. What that changes for the app's pages is told when this turn is over: `saysHeld`.)
            this.held.delete(id);
            this.passedOn.delete(id);
            for (const [sub, entry] of this.subs)
                if (entry.call === id) {
                    this.subs.delete(sub);
                    if (!entry.head) this.socket?.unsubscribe(sub);
                    this.letGo(entry);
                }
            return;
        }
        // A MODULE WHOSE APP HAS NO CLIENT PLUGIN ANY MORE (`gone`; the broker cannot end it): it is given nothing here.
        const gone = call.from !== "host" && this.files.get(call.app)?.runs === false;
        const serviceRequest = isServiceMethod(call.method);
        if(serviceRequest && !call.notification) this.serviceCalls.set(id,call.method);
        if (isTableMethod(call.method)) {
            const fail = (text: string) => {
                if (!call.notification) this.answer(id, "error", tableWire.error.encode(text));
            };
            if (gone) return fail(failure("host", `${call.app} has no client plugin on the network any more`));
            return void tableRequest(this.deps.tables, call.app, call.method, call.table, (write) => this.kept(write)).then(
                (body) => { if (!call.notification) this.answer(id, "ok", body); },
                (error) => fail(String(error?.message ?? error)),
            );
        }
        if (gone) return call.notification || this.fail(id, failure("host", `${call.app} has no client plugin on the network any more`));
        // WHICH CODE CHECKS A KEY (`keyCheckers`) HAS NO ARGUMENTS, AND NOTHING OF THE CALL'S BODY IS READ: so it is
        // answered here, before the arguments are looked at. A body the broker has no shape for, or one that cannot
        // be read at all, changes neither what is asked of the node nor what is answered.
        if (call.method === "key_checkers") return this.keyCheckers(call);
        let args: any;
        try {
            args = serviceRequest ? serviceArgs(call.method,call.packed) : JSON.parse(call.json);
        } catch {
            return call.notification || this.fail(id, failure("host", `${call.method}: unreadable arguments`));
        }
        if (args?.unreadable !== undefined) return call.notification || this.fail(id, failure("host", String(args.unreadable)));
        const settle = (work: Promise<unknown>) =>
            work.then(
                (value) => this.reply(id, "ok", value),
                (e) => this.fail(id, String((e as Error)?.message ?? e)),
            );
        switch (call.method) {
            // A plugin's reads of its own service. EVERY ONE is of the block of
            // this session's own last applied transaction or later (the
            // floor: a client reads its own writes), and says its block.
            // (the floor of the page views it is for: `readFor`, floor.ts.)
            case "query":
                return void settle(this.readFor(call, args.request, 0).then((answer) => answer.body));
            case "read":
                return void settle(this.readFor(call, args.request, 0).then(stampedResult));
            case "read_at":
                // Of block `at_least` or later: an event of that block, or the plugin's own write in it.
                return void settle(this.readFor(call, args.request, blockNumber(Number(args.at_least))).then(stampedResult));
            case "subscribe":
                return this.subscribe(call, args.request);
            case "submit": {
                // WHICH PAGE asked is established here: the broker says which
                // of the calls the host started this transaction answers
                // (`root`), and the host knows which page made that call.
                // A transaction no page's open call accounts for (one a
                // plugin starts from an event or a timer) is refused,
                // unless it is one that is SENT IN THE BACKGROUND.
                const asked = pageThatAsked(this.open, call.root, call.origin);
                // NO PAGE'S CALL IS AT ITS ROOT AT ALL (`root` 0; not a call that has closed since): IN THE BACKGROUND
                // (`inBackground`, ../../../BACKGROUND-SEND.md), signed through a page of the app that is attached
                // now, or refused with which condition failed. A transaction with a page behind it is as it was.
                const background = typeof asked === "string" && !call.root ? this.inBackground(call, args) : undefined;
                if (typeof background === "string") return this.fail(id, notInBackground(background));
                const channel = background ? background.page : asked;
                if (typeof channel === "string") return this.fail(id, failure("host", channel));
                // Each action body is the authenticated service's PSSZ arguments.
                const actions = args.actions as { service:string; method:string; data:Uint8Array }[];
                // HOW MANY ACTIONS THE BROKER HANDED OVER, before this host adds its own (the publication suffix, below).
                // The host adds AFTER them and nowhere else, so place i of the broker's list is place i of the transaction
                // that is pushed: the places the broker names (`Submit.own`) need no shifting (./answers.ts `ownAnswers`).
                const handed = actions.length;
                // The evidence, if the plugin's `submit_with` carries any: the broker's record again, in its order.
                let evidence: Evidence[] | undefined;
                if (args.evidence !== undefined && args.evidence !== null) {
                    const bytes = (b: unknown) =>
                        b instanceof Uint8Array ? b : undefined;
                    // Who attached each piece (`Submit.evidence_by`, the broker's word): as long as the evidence.
                    const by: unknown[] | undefined = Array.isArray(args.evidence_by) ? args.evidence_by : undefined;
                    const read =
                        Array.isArray(args.evidence) && (args.evidence.length === 0 || by?.length === args.evidence.length)
                            ? (args.evidence as { verify_service: unknown; claim: unknown; proof: unknown }[]).map((piece, i) => ({
                                  verifyService: piece?.verify_service,
                                  claim: bytes(piece?.claim),
                                  proof: bytes(piece?.proof),
                                  by: by![i],
                              }))
                            : undefined;
                    // What cannot be read is refused here, not signed without it.
                    if (!read || read.some((piece) => typeof piece.verifyService !== "string" || typeof piece.by !== "string" || !piece.claim || !piece.proof))
                        return this.fail(id, failure("host", "evidence: the broker's evidence cannot be read"));
                    if (read.length > 0) evidence = read as Evidence[];
                }
                const request: SubmitRequest = {
                    actions,
                    confirm: call.confirm,
                    app: call.app,
                    origin: call.origin,
                    under: call.under ?? undefined,
                    ...(Array.isArray(call.joined) && call.joined.length > 0 ? { joined: call.joined.map((j) => ({ service: j?.service, how: j?.how })) } : {}),
                    fuel: call.fuel ?? 0,
                    ...(evidence ? { evidence } : {}),
                    ...(background ? { background: { words: background.words } } : {}),
                    channel,
                };
                // THE USER'S KEYS THAT WAIT TO BE PUBLISHED ride this transaction (./publications.ts): added HERE,
                // after what the plugins built and before the first check, so that every check and the last
                // comparison see one list. Nothing is added from the terminal page, to what is to be confirmed,
                // for `key-roots`' own page, or where the vault or the directory did not answer: the user's
                // transaction then goes exactly as it was. And NOT WHILE THE PLUGINS ARE TOLD A ROLE (`deps.told`):
                // that transaction is wrapped and sent as the role, and the keys are the person's; they wait for
                // the person's next own transaction.
                const publications = this.publications();
                let added: Awaited<ReturnType<Publications<Channel>["suffix"]>> = { actions: [], account: false, carrier: "" };
                /** Whether the transaction passed this host's own check and was handed on to be signed and pushed. */
                let handedOn = false;
                // THE CHECK, on the bytes: consent.ts. It is made again by
                // the frame that signs and by the key store's side.
                return void settle(
                    // The floor holds for a WRITE as for a read: not sent while the node's head is below it.
                    // (IN THE BACKGROUND: THE SWITCH FIRST, read now; nothing is asked of the node for an app that is not
                    // switched on. And nothing is published with it: a key rides what the person is doing.)
                    (background ? this.switchedOn(channel).then(() => this.reachedFloor()) : this.reachedFloor())
                        .then(() => publications.suffix(channel.app, actions.length, !background && !isTerminal(channel) && !call.confirm && this.deps.told === undefined, channel, (call.fuel ?? 0) > 0))
                        .then((suffix) => {
                            added = suffix;
                            actions.push(...suffix.actions.map((a) => ({ ...a, data: Uint8Array.from(a.data) })));
                        })
                        .then(() => {
                            const checked = checkSubmit({ ...request, opener: call.app, ...(channel.terminal ? { terminal: true } : {}) }, channel.app, this.deps.user, this.stores(channel), channel.shell);
                            // (What the check refuses of a background transaction is told as every refusal of one is.)
                            return background
                                ? checked.catch((e) => {
                                      throw new Error(notInBackground(String((e as Error)?.message ?? e)));
                                  })
                                : checked;
                        })
                        .then(() => {
                            handedOn = true;
                            const sent = this.deps.submit(request);
                            // IN THE BACKGROUND: THE PERSON IS TOLD, ONCE, when the network's answer is known (`toldOf`).
                            return background ? this.toldOf(sent, channel, call.app, background.words) : sent;
                        })
                        .then(
                            (applied) => {
                                // (Nothing is read for it: the read before the next append finds what the rows hold.)
                                publications.applied(added);
                                // (The person's own transaction was signed here: the dock is told, each time. `saySigned`.)
                                if (!background) this.saySigned(channel);
                                return applied;
                            },
                            async (e) => {
                                // THE VAULT WOULD NOT SIGN FOR THE ACCOUNT ON THIS DEVICE (the failure's MARK, never
                                // its text: ./failure.ts `keyNeededOf`): noted for the page's call at the root, which
                                // is answered `key-needed` when its plugin ends it, and then the dock is told
                                // (`carryOut`). Nothing of the transaction is kept: it was handed on once, and is
                                // sent by nobody again. A TRANSACTION SENT IN THE BACKGROUND has no page's call at
                                // its root (`call.root` is 0, and no call is open under that number): nothing is
                                // noted, and nobody is told or led for what nobody pressed for.
                                const key = keyNeededOf(e);
                                const root = key ? this.open.get(call.root) : undefined;
                                if (key && root && !root.live) this.keyRefused.set(call.root, key);
                                // (Signed and sent, and then refused by the network: it WAS signed here.)
                                else if (!background && wasSent(e)) this.saySigned(channel);
                                // IT DID NOT APPLY: what it carried stays pending, and nothing is sent a second time.
                                // Where THE CHAIN refused it, it is not added again for a day (the user's retry goes
                                // without it); a refusal before anything was pushed (the check's, the vault's) marks
                                // nothing.
                                await publications.failed(added, handedOn ? String((e as Error)?.message ?? e) : failure("host", "not sent"));
                                throw e;
                            },
                        )
                        .then(({ id, block, floor, answers }) => {
                            // The session's floor: nothing is read below the block of its own last applied transaction.
                            // THIS BLOCK IS OF A FIRST PUSH, ALWAYS: the node names a LATER block when a transaction
                            // already applied is pushed again (gofractally/psibase#2368, item 2), and a receipt's
                            // block must not be taken from such a reply. The browser host has no path that sends a
                            // transaction twice: it re-sends no refusal, and the key store's side refuses a second
                            // push for one request (supervisor.ts, hostSubmit's guard: "one transaction is sent for
                            // a client plugin's request, not two"). Whoever adds a re-send must keep the block of
                            // the first reply that named one.
                            const whole = (n: unknown) => (Number.isSafeInteger(n) && (n as number) > 0 ? (n as number) : 0);
                            const number = whole(block);
                            const from = number || whole(floor);
                            if (from > this.floor) this.floor = from;
                            // The floor of every page view open now, and of one opened in the next moments (`pushed`).
                            this.pushedIn(from);
                            // (A reply that names no block gave its own stamp: the node's head was there.)
                            if (!number) this.saw(from);
                            // WHAT THE SUBMITTING PLUGIN'S OWN ACTIONS ANSWERED (`Applied.answers`): the entries at the places
                            // the BROKER says that plugin added (`Submit.own`), in the order it added them. Every
                            // one of them or none: a broker that does not say, a reply that did not, a list that is
                            // not the pushed transaction's, a place outside what the broker handed. Nothing of an action
                            // another app's plugin added, nor of one this host or the broker added, is in it.
                            const own = ownAnswers(answers, args.own, handed, actions.length);
                            // `Applied { id, block, answers }`: the block is published; its number is what `submit` hands on (the reply's block id is not carried here).
                            // `answers` is LEFT OUT where none are handed (the broker reads a member that is not there as none):
                            // the answer to a broker that does not say `own` is what it was before the member existed.
                            return { id, block: number ? { number, id: "" } : null, ...(own ? { answers: own } : {}) };
                        }),
                );
            }
            // A REQUEST TO A HOST OUTSIDE THE NETWORK (gofractally/psibase#2456; ../../../OUTSIDE-HOSTS.md).
            // THE RULE, as every host keeps it:
            //   - only inside a call a PAGE started (`pageThatAsked`: that page's call, still open, at the
            //     root). A subscription's update, a timer and an event have no page at their root: refused;
            //   - the host must be on the USER's list for (the page's app, the app whose plugin asks, the
            //     host), exactly as written. The plugin's app is the broker's word (`call.app`), the page's
            //     app is the host's own knowledge of who made the call at the root;
            //   - not on the list: refused, with a kind of its own that says the three. This host has no
            //     surface of its own to ask on, and never asks through a page; the list is the user's
            //     screen's to fill. (clpsi asks in its terminal and remembers.)
            // The request itself is outside.ts: no credential and no header of this network, no redirect
            // followed, a capped answer, a time. It is made by `/outside.html`, a child of the asking page's
            // `/host.html` frame and the one page whose policy allows it (../outside-frame.ts), which reads
            // the list again itself.
            case "outside": {
                if (call.notification) return;
                const page = pageThatAsked(this.open, call.root, call.origin);
                if (typeof page === "string") return this.fail(id, failure("host", `an outside host is contacted only for what a page asked: ${page}`));
                if (!this.deps.user) return this.fail(id, failure("not-signed-in", "sign in first"));
                const asked = (args.request ?? {}) as { method?: unknown; path?: unknown; content_type?: unknown; body?: unknown };
                const bytes = typeof asked.body === "string" ? fromHex(asked.body) : Array.isArray(asked.body) ? Uint8Array.from(asked.body as number[]) : new Uint8Array();
                const request: OutsideRequest = {
                    host: String(args.host ?? ""),
                    method: String(asked.method ?? ""),
                    path: String(asked.path ?? ""),
                    contentType: String(asked.content_type ?? ""),
                    body: bytes,
                };
                const fault = requestFault(request);
                if (fault) return this.fail(id, failure("host", fault));
                const { chain, user, outsideStore } = this.deps;
                return void settle(
                    outsideStore.has(chain, user, page.app, call.app, request.host).then((allowed) => {
                        if (!allowed)
                            throw new Error(
                                failure(NOT_ALLOWED, `${allowanceText(page.app, call.app, request.host, "may not contact")}: it is not on your list of outside hosts. ${ALLOWING_MEANS}`),
                            );
                        // (The page may have gone while the list was read: nobody is asking any more.)
                        if (!this.channels.has(page)) throw new Error(failure("host", "the page that asked for this is gone"));
                        return this.deps.outside(request, page, call.app).then((answer) => ({ status: answer.status, content_type: answer.contentType, body: toHex(answer.body) }));
                    }),
                );
            }
            // THE USER'S KEY IN THE ASKING PLUGIN'S APP, used by the vault (app-keys.ts). The app is the broker's
            // word for whose plugin asks and the account is this host's user: neither is an argument. No page
            // need be at the root (a subscription's update opens what arrived), and the person is asked nothing.
            // THE USER'S ONE KEY IN THE ASKING PLUGIN'S APP, to be published with their next transaction there
            // (./publications.ts). The broker decided who may ask (the app's own plugin, in a chain that is the
            // app's own) and that the kind is one of the two: the app is its word, never an argument.
            case "app_publish": {
                if (call.notification) return;
                // (FOR A CALL THAT ONLY READS: refused. The key would ride the person's next transaction in the app.)
                if (this.refusedForRead(call)) return;
                // (IN A ROLE: refused. It would write the PERSON's key in the app beside what the role sends.)
                if (this.refusedInRole(call)) return;
                if (args.kind !== 1 && args.kind !== 2) return this.fail(id, failure("host", "app_publish: a published key is plain (1) or extended (2)"));
                return void settle(this.publications().asked(call.app, args.kind as PublishKind));
            }
            case "app_decap":
            case "app_sign":
            case "app_pub":
            case "app_xpub": {
                if (call.notification) return;
                // (FOR A CALL THAT ONLY READS the person's key opens nothing and signs nothing; the public keys are said as ever.)
                if ((call.method === "app_decap" || call.method === "app_sign") && this.refusedForRead(call)) return;
                const door = this.keysFor(call);
                if (!door) return;
                if (!this.deps.user) return this.fail(id, failure("not-signed-in", "sign in first"));
                const request = appKeyRequest(call.method, call.app, args);
                if (typeof request === "string") return this.fail(id, failure("host", `${call.method}: ${request}`));
                return void settle(door(request).then((said) => appKeyAnswer(request, said)));
            }
            // THE ASKING PLUGIN'S APP'S OWN SUB-SEED KEYS (./vault-keys.ts): a wallet's extended public keys and its
            // signatures. The app is the broker's word and the account is this host's user, as above. ONE RULE MORE
            // THAN ABOVE: only the app's own PLUGIN (not a view), and only inside a call a PAGE OF THAT SAME APP
            // began and that is still open (`pageThatAsked`, as for `outside` and the file chooser), while the plugin
            // serves THAT PAGE'S OWN REQUEST to it (the broker's `own`: who sent the request the plugin is serving,
            // by the broker's record). Such a key can hold value outside this network: nothing is signed with it
            // because another app's page called this app's plugin (the chain's origin is then the other app),
            // because another module's request to the plugin is what it serves, or because a message or a timer
            // woke it.
            // The person is asked nothing here: what they agreed to is the app's own page's to show (its review
            // screen), as it was through `host:vault`.
            case "vault_status":
            case "vault_xpub":
            case "vault_sign":
            case "vault_names":
            case "vault_ticket": {
                if (call.notification || !isVaultKeyMethod(call.method)) return;
                // (IN A ROLE, ./acting.ts: only the status is answered, the state and nothing else; the rest is refused.)
                const door = this.keysFor(call, call.method === "vault_status" ? "status" : undefined);
                if (!door) return;
                const page = pageThatAsked(this.open, call.root, call.origin);
                // (THE CALL AT THE ROOT ONLY READS: said as that, for the status too.)
                if (page === MAY_ONLY_READ) return this.fail(id, failure("host", `${call.method}: ${page}`));
                if (call.from !== call.app || call.own !== true || typeof page === "string" || page.app !== call.app)
                    return this.fail(id, failure("host", `${call.method}: an app's keys are used only by its own plugin, for what its own page asked`));
                if (!this.deps.user) return this.fail(id, failure("not-signed-in", "sign in first"));
                const request = vaultKeyRequest(call.method, call.app, args);
                if (typeof request === "string") return this.fail(id, failure("host", `${call.method}: ${request}`));
                return void settle(door(request, page).then((said) => vaultKeyAnswer(request, said)));
            }
            // THE ASK (./key-ask.ts): the key directory's plugin has the user's vault make an ask, answer one, or
            // open an answer. The broker let only that plugin through; checked again here. The other account's
            // published key is read from the chain HERE, the ask's random bytes are made HERE, and an answer is
            // made only inside a call a page of the app began, never for an app under the person's Remove hold,
            // and no oftener than `AskBounds` allows.
            case "key_ask":
            case "key_answer":
            case "key_answer_open": {
                if (call.notification) return;
                const door = this.keysFor(call);
                if (!door) return;
                if (call.app !== KEY_DIRECTORY) return this.fail(id, failure("host", `${call.method}: only the key directory's plugin asks this`));
                if (!this.deps.user) return this.fail(id, failure("not-signed-in", "sign in first"));
                const method = call.method;
                const names = keyAskNames(method, args);
                if (typeof names === "string") return this.fail(id, failure("host", `${method}: ${names}`));
                if (names.other === this.deps.user) return this.fail(id, failure("host", `${method}: nobody asks themselves`));
                if (method === "key_answer") {
                    const page = pageThatAsked(this.open, call.root, call.origin);
                    if (page === MAY_ONLY_READ) return this.fail(id, failure("host", `${method}: ${page}`));
                    if (typeof page === "string" || page.app !== names.app)
                        return this.fail(id, failure("host", `${method}: an answer is made when the person does something in a page of ${names.app}, not when a message arrives`));
                }
                const refuse = (kind: string, why: string) => new Error(failure(kind, `${method}: ${why}`));
                return void settle(
                    (async () => {
                        const given: Parameters<typeof keyAskRequest>[2] = {};
                        if (method === "key_answer") {
                            const kind = await this.publications().answerKind(names.app);
                            if (kind === "held") throw refuse(KEY_HELD, `you removed your key in ${names.app}: it is told to nobody until you publish it again`);
                            if (kind === "untold") throw refuse("host", `this device does not know which kind of key ${names.app} publishes (the app has not said since it started), or whether you removed it: no answer is made`);
                            given.kind = kind;
                        } else {
                            const read = (text: string) => this.deps.query(KEY_DIRECTORY, GRAPHQL, new TextEncoder().encode(text), this.anyFloor()).then((body) => new TextDecoder().decode(body));
                            given.firstContact = await firstContactOf(read, names.other);
                            if (given.firstContact === undefined) throw refuse("host", `${names.other} has published no key`);
                            if (method === "key_ask") given.nonce = toHex(crypto.getRandomValues(new Uint8Array(16)));
                        }
                        const request = keyAskRequest(method, args, given);
                        if (typeof request === "string") throw refuse("host", request);
                        const before = this.askBounds.said(request);
                        if (before !== undefined) return before;
                        if (!this.askBounds.allow(request, names.other)) throw refuse("host", "asked too often: later");
                        const answer = keyAskAnswer(request, await door(request));
                        this.askBounds.keep(request, answer);
                        return answer;
                    })(),
                );
            }
            case "verifiers": {
                // The broker asks which verify services an app's plugin may name in evidence; a
                // transaction waits for the answer. It is read from the chain, with nothing of the
                // plugin's in it (verifiers.ts); unreadable is said as that, and what waited is refused.
                // WHOSE LIST: the app the BROKER stamped on the call (`call.app`), never a name in the
                // call's arguments. The broker's own call is a notification from "host" for the app
                // that needs its list. A PLUGIN can send a host call of this name too (the broker hands
                // on what it does not keep for itself): it is then stamped with the plugin's own app,
                // so all it obtains is a new read of ITS OWN app's list, which is the chain's word
                // whoever asked; as a request it is refused (the answer is the broker's, not a plugin's);
                // and while a read for an app is under way another is not started (`listing`).
                if (!call.notification) return this.fail(id, failure("host", "verifiers: the host's list of verify services is not a plugin's to ask for"));
                const app = call.app;
                if (this.listing.has(app)) return;
                this.listing.add(app);
                return void this.verifiers(app).then((list) => {
                    this.listing.delete(app);
                    if (list === undefined) this.deps.log(`${app}: which verify services are its own could not be read: evidence is refused`);
                    if (!this.ended) this.process(this.broker!.setVerifiers(app, list, this.deps.now()));
                });
            }
            case "load_fuel": {
                // The fuel app's plugin and the wallet's, which it calls for the transfer.
                const add = Promise.all([FUEL_APP, WALLET_APP].map((app) => this.plugin(app))).then(
                    (there) => there.every(Boolean),
                    () => false,
                );
                return void add.then((added) => {
                    if (!added) this.deps.log("fuel is not kept up: the resource app's client plugin could not be loaded");
                    if (!this.ended) this.process(this.broker!.fuelLoaded(added, this.deps.now()));
                });
            }
            case "load_plugin": {
                // A plugin ADDRESSED an app whose plugin is not started (no page of that app is
                // open): the broker keeps the call and asks for the plugin; it is started here as
                // for a page of the app (`plugin`: the same file of the app's own site, the same
                // check of the name, once), and the broker is told. What waited is then ROUTED BY
                // THE BROKER, which alone says to the callee who calls (`from`, `origin`): nothing
                // here reads or carries the call.
                // WHOSE PLUGIN: the app the BROKER stamped (`call.app`), in its own notification
                // (`from` "host"), never a name in the arguments. A PLUGIN can send a host call of
                // this name too (the broker hands on what it does not keep): it is stamped with
                // that plugin's own module and app, and is refused here, so no plugin has the host
                // fetch for a name by asking the host.
                // NO PAGE IS GIVEN ANYTHING BY THIS: a plugin started so has no channel (a page
                // still reaches its own app's plugin and no other), and it is not listened to
                // (`listen` is `serve`'s, for an attached page), so its events go nowhere.
                if (!call.notification || call.from !== "host") return call.notification || this.fail(id, failure("host", "load_plugin: only the broker asks for a plugin"));
                const app = call.app;
                return void this.plugin(app).then(
                    (there) => there,
                    (e) => {
                        this.deps.log(`${app}: its client plugin could not be loaded for a plugin that called it: ${String((e as Error)?.message ?? e)}`);
                        return false;
                    },
                ).then((added) => {
                    if (!this.ended) this.process(this.broker!.pluginLoaded(app, added, this.deps.now()));
                });
            }
            // SENDING IN THE BACKGROUND (../../../BACKGROUND-SEND.md): whether the person's switch is on for the asking
            // module's app, the app's one question to the person, and one wake at a time.
            case "background": {
                if (call.notification) return;
                const { chain, user, told, backgroundStore } = this.deps;
                if (!backgroundStore) return this.fail(id, `${UNKNOWN_METHOD}${call.method}`);
                // (Nobody signed in, or a role in use: nothing is sent in the background, so it is not on.)
                if (!user || told !== undefined) return this.reply(id, "ok", false);
                return void settle(backgroundStore.get(chain, user, call.app).then((row) => row?.on === true));
            }
            case "background_ask":
                // (A QUESTION RAISED INSIDE A CALL THAT ONLY READS: refused before anybody is asked.)
                return call.notification || this.refusedForRead(call) ? undefined : this.backgroundAsk(call, args);
            case "wake_at":
                return call.notification ? undefined : this.wakeAt(call, args);
            // WHAT ACCOUNTS ARE CALLED (`psibase_client_plugin::host::account_names`, `account_of`; the rule is stated
            // there and in shared-ui/lib/account-resolver.ts). Read from Accounts as the user, at the floor of the
            // pages the plugin's read is for, as every read is. WHOSE PART OF THE NAMES: the app the BROKER stamped
            // on the call (`call.app`), never a word of the plugin's; what another app's asking brought is not used
            // (pql.ts, `namesOf`). A number is a string of digits on its way here and back (64 bits do not fit a
            // JSON number). A host made without them answers "no such method", as for any service it lacks.
            case "account_names": {
                const names = this.deps.pql?.accountNames;
                if (!names || call.notification) return call.notification || this.fail(id, `${UNKNOWN_METHOD}${call.method}`);
                const numbers = Array.isArray(args.numbers) ? (args.numbers as unknown[]).map(accountNumberOf) : [undefined];
                if (numbers.some((number) => number === undefined)) return this.fail(id, failure("host", "account_names: unreadable arguments"));
                return void settle(names(call.app, numbers as bigint[], this.floorOf(this.pagesFor(call.app, call.root))));
            }
            case "account_of": {
                const of = this.deps.pql?.accountOf;
                if (!of || call.notification) return call.notification || this.fail(id, `${UNKNOWN_METHOD}${call.method}`);
                if (typeof args.spelling !== "string") return this.fail(id, failure("host", "account_of: unreadable arguments"));
                return void settle(
                    of(call.app, args.spelling, this.floorOf(this.pagesFor(call.app, call.root))).then((number) =>
                        number === undefined ? null : number.toString(),
                    ),
                );
            }
            // (`key_checkers`, WHICH CODE CHECKS A KEY, is answered above, before the arguments are read: `keyCheckers`.)
            case "sleep":
                return void this.deps.setTimeout(() => this.reply(id, "ok", null), Math.min(60_000, Number(args.ms) || 0));
            case "present": {
                // INSIDE A CALL THAT ONLY READS (`Open.reads`) NOBODY IS SHOWN ANYTHING AND NOBODY IS TOLD: no page
                // is put on top, no page of the app is told to show its request or that one waits, and no way to
                // the approval page is offered. The plugin's `present` fails, and its `needs-user` is the answer
                // of whoever asked. (Its own record of the request is its own.)
                if (this.refusedForRead(call)) return;
                // WHOSE CHAIN: the broker's stamps on the call itself, never a word of the
                // plugin's. `call.app` is the app whose plugin asks for its view; `call.origin`
                // is the app whose PAGE made the call at the root of this chain of requests.
                const pages = [...this.channels].filter((c) => c.app === call.app && !this.apart.has(c));
                // THE DOCK: the page that asked (the request at the root of this chain) is an app's page in
                // the dock, and the broker handed this out to be SHOWN (not a notification: only a request
                // made on a dock's channel is). The dock is told, on that page's own channel, whose approval
                // page to put on top; the caller stays held until that app's plugin says the decision is made
                // (`dismiss`), or the dock says the person closed it (`undecided`).
                // ONLY A PAGE HAS ANOTHER PAGE PUT OVER IT (`Channel.page`): the dock's own channel to an app's plugin
                // (`dock/<app>`) is no page, the dock's carrier shows nothing for it, and a `present` answered "ok"
                // there would hold the caller for a decision nobody is shown. There it is refused below, at once.
                const asked = call.origin !== call.app && !call.notification ? this.open.get(call.root)?.channel : undefined;
                if (asked && isDocked(asked) && asked.page === true && this.channels.has(asked)) {
                    const request = String(args.request);
                    if (!/^[A-Za-z0-9_-]{1,64}$/.test(request)) return this.fail(id, failure("host", "the request to show has no id a page can be asked for"));
                    this.shown.set(`${call.app}\n${request}`, asked);
                    asked.send({ kind: "dock-present", session: this.deps.session, app: call.app, request });
                    return this.reply(id, "ok", null);
                }
                if (call.origin !== call.app) {
                    // (Noted for the page that asked, when its call ends in this plugin's `needs-user`: `noteRefused`,
                    // which `process` runs before it answers the same outcome's replies. Here too, for a `present`
                    // that comes in an outcome of its own, ahead of the refusal.)
                    this.noteRefused(call);
                    // ANOTHER APP'S PAGE STARTED THIS, and the user is looking at that page:
                    // NOT PRESENTED, always, whether or not a page of the asked app is open.
                    // The plugin's `present` fails, its `needs-user` with the request's id is
                    // the asking page's answer at once, and that page sends the user to the
                    // asked app's own page. Nothing waits on a tab nobody is looking at.
                    // (This tree's broker never hands such a call out to be answered, by any
                    // answer: it is a notification, `Broker::set_presents_own_only`. An older
                    // broker's is answered here in the same sense.)
                    // Open pages of the asked app are TOLD that a request waits: A HINT, and
                    // the HOST's: where the app's own plugin said to show it (`route`), its id,
                    // and who asked AS THE BROKER STAMPED IT; no text, title or address of the
                    // asker's. It is an EVENT a page may show, under a name no plugin can emit
                    // (`process` drops a plugin's event of a `host:` name), and NOT `present`:
                    // a page that navigated on it would let another app steer the user's view.
                    const hint: RequestWaiting = { route: String(args.route), request: String(args.request), asker: String(args.asker), origin: call.origin };
                    for (const channel of pages) {
                        const data = channel.packed ? { json: "", packed: waitingEvent.encodeChecked(hint) } : { json: JSON.stringify(hint) };
                        channel.send({ kind: "event", session: this.deps.session, name: REQUEST_WAITING, ...data });
                    }
                    return (
                        call.notification ||
                        this.fail(id, failure("host", `${call.app}'s page is not brought to the front from a page of ${call.origin}: the request waits in ${call.app}`))
                    );
                }
                // THE APP'S OWN PAGE started it: a real presentation. Only the app's own view
                // can show its request: it is told, if a page of the app is open.
                for (const channel of pages)
                    channel.send({
                        kind: "present",
                        session: this.deps.session,
                        route: args.route,
                        request: args.request,
                        asker: args.asker,
                        origin: args.origin,
                    });
                if (call.notification) return;
                return pages.length
                    ? this.reply(id, "ok", null)
                    : this.fail(id, failure("host", `no page of ${args.app} is open to decide this`));
            }
            case "dismiss_to": {
                // WHERE THE PERSON GOES BACK TO, said by the owning app's plugin from its own record. Taken only
                // on a chain that app's OWN page started; the page is told only if it is a page of its own (in the
                // dock nobody navigates: the dock took the page down at `dismiss`). An app's name and a path, and
                // nothing else: the frame makes the address.
                const page = this.open.get(call.root)?.channel;
                const asker: unknown = args.asker;
                const back: unknown = args.back;
                // eslint-disable-next-line no-control-regex
                const isPath = typeof back === "string" && back.length <= 2000 && back.startsWith("/") && !back.startsWith("//") && !back.includes("\\") && !/[\u0000-\u001f\u007f]/.test(back);
                if (call.origin !== call.app)
                    return (
                        call.notification || this.fail(id, failure("host", "where to go back to is said on a request the app's own page made"))
                    );
                if (typeof asker !== "string" || !appNamePattern.test(asker) || !isPath)
                    return call.notification || this.fail(id, failure("host", "where to go back to is an app's name and a path on its site"));
                if (page && page.app === call.app && page.shell === undefined && this.channels.has(page)) page.send({ kind: "go", app: asker, path: back as string });
                return call.notification || this.reply(id, "ok", null);
            }
            case "dismiss": {
                // (The dock: the page it put on top for this request comes down.)
                const key = `${call.app}\n${String(args.request)}`;
                const asked = this.shown.get(key);
                if (asked) {
                    this.shown.delete(key);
                    asked.send({ kind: "dock-dismiss", session: this.deps.session, app: call.app, request: String(args.request) });
                }
                return call.notification || this.reply(id, "ok", null);
            }
            // FILES: THE USER'S OWN FILES (psibase_client_plugin::host `pick_files`, `save_file` and the four
            // calls that read and write by a handle; clpsi's side is rust/clpsi/src/files.rs). A plugin has no
            // file system and names no path: it asks, THE CLIENT shows a chooser of its own, and the plugin is
            // given numbers. In a browser only a page can show the chooser, and only one page is the client's
            // own: the network's terminal page (./shell.ts). So these are served only for its channels; every
            // other page's plugin is answered as before ("no such method": the default below), and uses its own
            // page's file input.
            // THE RULE, as every host keeps it:
            //   - a chooser is shown only for a request the app's OWN view started (`pageThatAsked`: a call of a
            //     channel that is the view of the asking plugin's app, still open, at the root);
            //   - a handle is this host's own number (`grants`), good only for the app whose plugin was given
            //     it, while this host lasts and the page that holds the file is attached. Any other number, and
            //     another app's, is refused in the same words: a plugin cannot tell them apart.
            case "pick_files":
            case "save_file": {
                const page = pageThatAsked(this.open, call.root, call.origin);
                if (typeof page === "string" || !isTerminal(page))
                    return call.notification || this.fail(id, `${UNKNOWN_METHOD}${call.method}`);
                if (page.app !== call.app)
                    return (
                        call.notification || this.fail(id, failure("host", `${call.app} is not asked for your files from ${page.app}'s view`))
                    );
                const save = call.method === "save_file";
                const json = save
                    ? JSON.stringify({ app: call.app, name: String(args.suggested_name ?? "") })
                    : JSON.stringify({ app: call.app, title: String(args.options?.title ?? ""), multiple: args.options?.multiple === true, folders: args.options?.folders === true });
                return void this.askPage(page, call.method, json).then(
                    (answer) => {
                        // What the page chose: each becomes a handle of this host's own.
                        const chosen = (Array.isArray(answer) ? answer : []).filter((f) => f && Number.isSafeInteger(f.key) && typeof f.name === "string");
                        const picked = chosen.map((f) => {
                            const handle = ++this.lastGrant;
                            this.grants.set(handle, { app: call.app, channel: page, key: f.key });
                            return { handle, name: f.name, path: typeof f.path === "string" ? f.path : f.name, size: Number.isSafeInteger(f.size) ? f.size : 0 };
                        });
                        this.reply(id, "ok", save ? (picked[0] ?? null) : picked);
                    },
                    (e) => this.fail(id, String((e as Error)?.message ?? e)),
                );
            }
            case "file_info":
            case "read_file":
            case "write_file":
            case "finish_file": {
                const grant = this.grants.get(Number(args.handle));
                // (One sentence for a number never given and for another app's.)
                if (!grant || grant.app !== call.app || !this.channels.has(grant.channel))
                    return call.notification || this.fail(id, failure("host", "no such file was chosen"));
                const more =
                    call.method === "read_file"
                        ? { offset: Number(args.offset), length: Math.min(Number(args.length) || 0, MAX_READ) }
                        : call.method === "write_file"
                          ? { offset: Number(args.offset), bytes: typeof args.bytes === "string" ? args.bytes : toHex(Uint8Array.from(args.bytes ?? [])) }
                          : {};
                return void this.askPage(grant.channel, call.method, JSON.stringify({ key: grant.key, ...more })).then(
                    (answer) => {
                        if (call.method === "file_info") {
                            const f = answer as { name?: unknown; path?: unknown; size?: unknown };
                            return this.reply(id, "ok", { handle: Number(args.handle), name: String(f?.name ?? ""), path: String(f?.path ?? ""), size: Number(f?.size) || 0 });
                        }
                        // Bytes are hex text, as the broker reads them; the other two answer nothing.
                        this.reply(id, "ok", call.method === "read_file" ? String(answer ?? "") : null);
                    },
                    (e) => this.fail(id, String((e as Error)?.message ?? e)),
                );
            }
            case "ask":
                // (INSIDE A CALL THAT ONLY READS nobody is asked: said first and by name, so that whoever gives this
                // host its question finds the refusal already here.)
                if (this.refusedForRead(call)) return;
                // The host's own question to the user: this host has no
                // surface of its own to ask on yet, and never asks through
                // a page. Unanswered is declined.
                return this.fail(id, failure("declined", "this client cannot ask that question yet"));
            // THE APP'S OWN SEALED DATA OF THE USER (`psibase_client_plugin::host::app_seal`, `app_open`): this host
            // does not have them (a plugin is answered "no such method", below, and falls back). IN A ROLE THEY ARE
            // REFUSED IN THE WORDS FIRST, by the rule and by name, so that whoever gives this host the two calls
            // finds the refusal already here: opening uses the person's key, and a sealed box is not handed to an
            // app in a role until its format is checked to carry nothing static of the person.
            case "app_seal":
            case "app_open":
                if (call.notification || this.refusedInRole(call)) return;
                return this.fail(id, `${UNKNOWN_METHOD}${call.method}`);
            default:
                // A service this host does not have: said in the ONE form a plugin recognises
                // (`psibase_client_plugin::Error::is_unknown_method`), with no kind before it, so
                // that a plugin written for a newer host falls back instead of failing.
                return call.notification || this.fail(id, `${UNKNOWN_METHOD}${call.method}`);
        }
    }

    // ------------------------------------------ sending in the background

    /** A page of `app` that is attached now (`Channel.page`; never the terminal page): the first there is. None: no page of the app is open in this host. */
    private appPage(app: string): Channel | undefined {
        for (const channel of this.channels) if (channel.app === app && channel.page === true && !isTerminal(channel)) return channel;
        return undefined;
    }

    /**
     * A TRANSACTION NO PAGE ASKED FOR (`root` 0: its plugin acts of its own accord, from an event, a timer, a wake):
     * whether it is one that is SENT IN THE BACKGROUND (../../../BACKGROUND-SEND.md), as far as this host can say
     * before anything is read: the page it is signed through and the words it is sent under, or WHICH CONDITION
     * FAILED. On the broker's own fields of the call:
     *   - not `confirm`: a plain `submit` nobody's view asked for comes with it, and nobody is asked here;
     *   - no `joined`, no evidence;
     *   - `under` is the plugin's own app: the plugin sent it by `submit_under` and built every action itself
     *     (the broker sets it so for a `submit_under` that no view of the app asked for);
     *   - `from` and `origin` are that app too: its own plugin, on a chain of requests its own plugin started,
     *     not something another app's plugin had it do;
     *   - `fuel` is 0: the broker put no fuel prefix on it. NO FUEL IS BOUGHT IN THE BACKGROUND (consent.ts, NO FUEL
     *     IN THE BACKGROUND): where a refill would be needed the transaction is refused here, before the switch is
     *     read or anything is prepared, and the plugin is told that it needs fuel;
     *   - `permission`: the plugin's words for it, plain, at most `WORDS_MAX` characters;
     * and on what this host knows itself: no role is in use, A PAGE OF THE APP IS ATTACHED NOW (`appPage`: the
     * dock's own channel to the app's plugin is not one, nor is the terminal page), and THE PERSON CAN BE TOLD: one
     * such page is a page THE DOCK CARRIES (`dockedPage`), which is the page it is signed through and the channel
     * the dock is told on when the network has answered (`toldOf`). With the app open at its own address only, it
     * is refused (`notTold`): telling is a condition of sending.
     * What is left is THE SWITCH (`switchedOn`) and the actions themselves (the check, consent.ts BACKGROUND).
     */
    private inBackground(call: HostCall, args: any): { page: Channel; words: string } | string {
        const app = call.app;
        if (call.confirm) return `${app}'s plugin sent it with \`submit\`, which would have the person asked: in the background a plugin sends with \`submit_under\`, with words that say what it is`;
        if (Array.isArray(call.joined) && call.joined.length > 0) return "a transaction several apps' plugins built is not sent in the background";
        const carried: unknown = args?.evidence;
        if (carried !== undefined && carried !== null && (!Array.isArray(carried) || carried.length > 0)) return "a transaction with evidence is not sent in the background";
        if (call.under !== app) return `it is not ${app}'s own plugin's alone: in the background a plugin sends its own service's actions, with \`submit_under\``;
        if (call.from !== app || call.origin !== app) return `${call.origin} started this: in the background an app sends only what its own plugin started`;
        // (The broker's count of the leading actions it obtained from the fuel app's plugin: any is a refill.)
        if ((call.fuel ?? 0) !== 0) return NEEDS_FUEL;
        if (this.deps.told !== undefined) return "nothing is sent in the background while a role is in use";
        const words = wordsFault(call.permission, WORDS_MAX);
        if (words) return `the words it is sent under: ${words}`;
        if (!this.appPage(app)) return `no page of ${app} is open`;
        // THE PERSON CAN BE TOLD: it is signed through a page of the app that the dock carries, and the dock is told
        // on that page's channel when the network has answered (`acted`). A page at its own address has no dock above it.
        const page = this.dockedPage(app);
        if (!page) return notTold(app);
        return { page, words: call.permission as string };
    }

    /** A page of `app` THAT THE DOCK CARRIES and that is attached now (`Channel.page` under the dock's mark; never the terminal page there): the first there is. */
    private dockedPage(app: string): Channel | undefined {
        for (const channel of this.channels) if (channel.app === app && channel.page === true && isDocked(channel)) return channel;
        return undefined;
    }

    /**
     * A BACKGROUND TRANSACTION WAS HANDED ON TO BE SIGNED (`sent`: what becomes of it): THE PERSON IS TOLD, ONCE, WHEN
     * THE NETWORK'S ANSWER IS KNOWN (../../../BACKGROUND-SEND.md, "Every background transaction is told").
     *   - applied: told, `applied` true;
     *   - it left this browser and was not applied (background.ts `leftThisBrowser`: the network refused it, or
     *     whoever was signing it went away and no answer will come): told, `applied` false;
     *   - refused where it is signed, before anything was sent (the check made again, the session, the vault): NOT
     *     told. Nothing was done.
     * NOTHING IS WAITED FOR ON A CLOCK: `sent` settles with the node's own answer to the push (it answers when the
     * block is published, at once when the trial fails, and ends a wait it cannot keep itself), with the end of the
     * connection, or when the frame that signs is gone (remote.ts `gone`). What it settles with is passed on as it is.
     */
    private toldOf(sent: Promise<Submitted>, page: Channel, app: string, words: string): Promise<Submitted> {
        return sent.then(
            (applied) => {
                this.acted(page, app, words, true);
                return applied;
            },
            (e) => {
                if (leftThisBrowser(e)) this.acted(page, app, words, false);
                throw e;
            },
        );
    }

    /**
     * THE DOCK IS TOLD that `app` sent a transaction in the background and what the network made of it
     * (`dock-background-acted`): on the channel of the page it was signed through; that page gone since, on another
     * channel the dock's top page has to this host (a page of the app it carries first, then any other of the dock's).
     * None: the dock closed between the sending and the answer, and nobody is here to be told (said in the log).
     * `words` are the app's own, exactly as its plugin gave them; `fuel` is "": the answer to a push does not say
     * what was billed, and nothing is estimated.
     */
    private acted(page: Channel, app: string, words: string, applied: boolean) {
        const to = this.channels.has(page) ? page : this.docks(app);
        if (!to) return this.deps.log(`${app} sent a transaction in the background (${applied ? "applied" : "not applied"}), and the dock is not open to be told`);
        to.send({ kind: "dock-background-acted", session: this.deps.session, app, at: this.deps.now(), fuel: "", applied, words });
    }

    /** A channel THE DOCK'S TOP PAGE has to this host now: a page of `app` that it carries, else another channel it made as the dock (a page it carries, its channel to an app's plugin), else the dock's own page's. */
    private docks(app: string): Channel | undefined {
        const all = [...this.channels];
        return (
            this.dockedPage(app) ??
            all.find((channel) => channel.shell === DOCK_APP) ??
            all.find((channel) => channel.app === DOCK_APP && channel.shell === undefined)
        );
    }

    /**
     * THE SWITCH, read now: resolves if this host's user has "Background transactions" ON for the app of
     * `page`, and the page is still attached when that is known; rejects with the refusal.
     */
    private async switchedOn(page: Channel): Promise<void> {
        const { chain, user, backgroundStore } = this.deps;
        let on = false;
        try {
            on = !!user && !!backgroundStore && (await backgroundStore.get(chain, user, page.app))?.on === true;
        } catch {
            throw new Error(notInBackground("the switch could not be read on this device"));
        }
        if (!on) throw new Error(notInBackground(switchOff(page.app, user)));
        if (!this.channels.has(page)) throw new Error(notInBackground(`no page of ${page.app} is open`));
    }

    /** THE QUESTIONS THAT ARE UP, by app: the host's number for it, the page it was put to the dock on, the reason, and the calls that wait (each with the page's call it was made in). */
    private asks = new Map<string, { ask: number; channel: Channel; reason: string; waiting: { call: number; root: number }[] }>();
    private lastBackgroundAsk = 0;

    /**
     * THE APP ASKS THE PERSON, ONCE (`background_ask`; ../../../BACKGROUND-SEND.md). Taken only INSIDE A CALL THE
     * APP'S OWN PAGE MADE, that is still open: the broker says the plugin serves its own view directly (`own`), and
     * this host knows the page (`open`); from an event, a timer, a wake or another app's request it is refused, and
     * nobody is asked. Then, by the person's row:
     *   - ON: true. OFF (they said "Not now", or switched it off): false. NO QUESTION either way: after a no only
     *     the switch in the dock's settings turns it on;
     *   - NEVER ASKED: the dock is told, on the asking page's own channel (`dock-background-ask`), and draws the
     *     question; the call waits for `backgroundAnswered`. A page at its own address has nobody to draw it:
     *     refused, and nothing is kept.
     * The question is up while a call it was asked in is open: when the last one ends (answered, timed out, its
     * page gone) the dock is told it is over and NOTHING IS KEPT; the app asks again with the next press.
     */
    private backgroundAsk(call: HostCall, args: any) {
        const id = call.id;
        const app = call.app;
        const refuse = (why: string) => this.fail(id, failure("host", `${call.method}: ${why}`));
        const { chain, user, told, backgroundStore } = this.deps;
        if (!backgroundStore) return this.fail(id, `${UNKNOWN_METHOD}${call.method}`);
        if (told !== undefined) return refuse("nothing is sent in the background while a role is in use");
        /** The page whose own call this is asked in, while that call is open and the page attached. */
        const asking = () => {
            const page = call.own && call.from === app && call.origin === app ? this.open.get(call.root)?.channel : undefined;
            return page && page.app === app && page.page === true && this.channels.has(page) ? page : undefined;
        };
        if (!asking()) return refuse(`${app} asks this from its own open page, inside a call that page made: nobody is asked otherwise`);
        if (!user) return this.fail(id, failure("not-signed-in", "sign in first"));
        const reason: unknown = args?.reason;
        const fault = wordsFault(reason, REASON_MAX);
        if (fault) return refuse(`the reason: ${fault}`);
        void backgroundStore.get(chain, user, app).then(
            (row) => {
                if (this.ended) return;
                // ASKED BEFORE: the answer that is kept, and no question.
                if (row) return this.reply(id, "ok", row.on === true);
                const page = asking();
                if (!page) return refuse("the call this was asked in ended");
                if (!isDocked(page)) return refuse("this client has nowhere to put the question for a page at its own address: the switch is in Home's settings");
                const up = this.asks.get(app);
                if (up) return void up.waiting.push({ call: id, root: call.root });
                const ask = ++this.lastBackgroundAsk;
                this.asks.set(app, { ask, channel: page, reason: reason as string, waiting: [{ call: id, root: call.root }] });
                page.send({ kind: "dock-background-ask", session: this.deps.session, ask, app, reason: reason as string });
            },
            () => refuse("the switch could not be read on this device"),
        );
    }

    /**
     * THE DOCK'S ANSWER to `dock-background-ask` number `ask`: taken only from the channel the question was put on
     * (the frame checked that the dock's top page sent it: background-dock.ts), and only while it is up.
     * `allow`: the switch is written ON and every waiting call is answered true. `not-now`: written OFF, false.
     * `undecided` (closed with nothing pressed): NOTHING IS WRITTEN, false; the app may ask again.
     */
    backgroundAnswered(channel: Channel, ask: number, answer: "allow" | "not-now" | "undecided") {
        const found = [...this.asks].find(([, up]) => up.ask === ask && up.channel === channel);
        const { chain, user, backgroundStore } = this.deps;
        if (!found || !backgroundStore || !["allow", "not-now", "undecided"].includes(answer)) return;
        const [app, up] = found;
        this.asks.delete(app);
        const on = answer === "allow";
        const tell = (answered: (call: number) => void) => () => {
            if (!this.ended) up.waiting.forEach(({ call }) => answered(call));
        };
        const said = tell((call) => this.reply(call, "ok", on));
        if (answer === "undecided") return said();
        void backgroundStore.set(chain, user, app, on, up.reason).then(
            said,
            tell((call) => this.fail(call, failure("host", "background_ask: the answer could not be kept on this device"))),
        );
    }

    /** The calls a question waits for are looked at: one whose page's call is no longer open is refused; a question nobody waits for is over, and the dock is told. */
    private asksOver() {
        for (const [app, up] of this.asks) {
            const gone = this.channels.has(up.channel) ? up.waiting.filter(({ root }) => !this.open.has(root)) : up.waiting;
            if (gone.length === 0) continue;
            up.waiting = up.waiting.filter((w) => !gone.includes(w));
            if (up.waiting.length === 0) {
                this.asks.delete(app);
                if (this.channels.has(up.channel)) up.channel.send({ kind: "dock-background-over", session: this.deps.session, ask: up.ask });
            }
            if (!this.ended) for (const { call } of gone) this.fail(call, failure("host", "background_ask: the call this was asked in ended before the person answered"));
        }
    }

    /** THE WAKES: for an app, the one that is pending. */
    private wakes = new Map<string, { call: number; at: number; timer: unknown }>();

    /**
     * ONE WAKE (`wake_at`; ../../../BACKGROUND-SEND.md): the call is answered AT the time, never before it, by this
     * host's clock; a time that has passed, at once. ONE IS PENDING FOR AN APP in a host: a later one replaces it,
     * and the one replaced ends with a failure that says so. It is kept WHILE A PAGE OF THE APP IS OPEN: asked for
     * with none it is refused, and when the app's last page goes it ends. Nothing repeats: a plugin that wants
     * another asks for it when this one comes. (A browser's timer takes at most `TIMER_MAX_MS`, and may come
     * early or late: every time it comes the clock is read, and what is left is waited for again.)
     */
    private wakeAt(call: HostCall, args: any) {
        const app = call.app;
        const refuse = (why: string) => this.fail(call.id, failure("host", `${call.method}: ${why}`));
        if (call.from !== app) return refuse("a plugin asks for its own wake");
        // (A JSON number, as the broker gives a `u64` of the plugin's: never text.)
        const seconds: unknown = args?.unix_seconds;
        if (typeof seconds !== "number" || !Number.isSafeInteger(seconds) || seconds < 0 || seconds > WAKE_LATEST_S) return refuse("the time is whole seconds since 1970");
        if (!this.appPage(app)) return refuse(`a wake is kept while a page of ${app} is open: none is`);
        this.wakeOver(app, "replaced by a later wake");
        const wake = { call: call.id, at: seconds * 1000, timer: undefined as unknown };
        this.wakes.set(app, wake);
        const wait = () => {
            if (this.ended || this.wakes.get(app) !== wake) return;
            const left = wake.at - this.deps.now();
            if (left <= 0) {
                this.wakes.delete(app);
                return this.reply(wake.call, "ok", null);
            }
            wake.timer = this.deps.setTimeout(wait, Math.min(left, TIMER_MAX_MS));
        };
        wait();
    }

    /** The app's pending wake, if it has one, ends with `why`. */
    private wakeOver(app: string, why: string) {
        const wake = this.wakes.get(app);
        if (!wake) return;
        this.wakes.delete(app);
        this.deps.clearTimeout(wake.timer);
        if (!this.ended) this.fail(wake.call, failure("host", `wake_at: ${why}`));
    }

    /** Each started plugin's packed schema, as its `schema` export gave it. */
    private schemas = new Map<string, Uint8Array>();
    private viewFiles = new Map<string, Promise<Uint8Array | undefined>>();

    /** `app`'s terminal view file, fetched once; undefined: its site has none (or what it answers is no wasm module). */
    private viewFile(app: string): Promise<Uint8Array | undefined> {
        if (!validApp(app) || !this.deps.loadView) return Promise.resolve(undefined);
        let file = this.viewFiles.get(app);
        if (!file) {
            file = this.deps
                .loadView(app)
                .then((bytes) =>
                    bytes && bytes.length >= 8 && bytes[0] === 0 && bytes[1] === 0x61 && bytes[2] === 0x73 && bytes[3] === 0x6d
                        ? bytes
                        : undefined,
                );
            this.viewFiles.set(app, file);
            // What could not be asked is asked again the next time.
            file.catch(() => this.viewFiles.delete(app));
        }
        return file;
    }

    /**
     * FOR THE NETWORK'S TERMINAL PAGE ONLY (./shell.ts): the terminal view of the app the channel is the view
     * of, and that app's plugin's schema. Any other page is told there is none for it.
     */
    viewModule(channel: Channel, id: number) {
        const no = (message: string) => channel.send({ kind: "view-module", id, ok: false, message });
        if (!isTerminal(channel) || channel.app === SHELL_APP) return no("only the network's terminal page runs an app's terminal view");
        const app = channel.app;
        void (this.waits.get(channel) ?? Promise.resolve()).then(() => Promise.all([this.plugin(app), this.viewFile(app)])).then(
            ([there, wasm]) => {
                const apart = this.apart.get(channel);
                if (apart !== undefined) return no(apart);
                const schema = this.schemas.get(app);
                if (!wasm) return no(`${app} has no view for a terminal`);
                if (!there || !schema) return no(`${app} has no client plugin`);
                channel.send({ kind: "view-module", id, ok: true, wasm, schema });
            },
            (e) => no(String((e as Error)?.message ?? e)),
        );
    }

    /** FOR THE TERMINAL PAGE'S OWN CHANNEL: which of `apps` (at most 32 names) have a terminal view. No plugin is started to learn it. */
    views(channel: Channel, id: number, apps: string[]) {
        if (!isTerminal(channel)) return channel.send({ kind: "views", id, apps: [] });
        const asked = apps.filter((app) => typeof app === "string" && validApp(app)).slice(0, 32);
        void Promise.all(asked.map((app) => this.viewFile(app).then((file) => !!file, () => false))).then((has) =>
            channel.send({ kind: "views", id, apps: asked.filter((_, i) => has[i]) }),
        );
    }

    /** What the user chose in the terminal page's chooser, by the handle a plugin was given (see FILES). */
    private grants = new Map<number, { app: string; channel: Channel; key: number }>();
    /** Handles are this host's own numbers: one of another host means nothing here. (Below 2^53.) */
    private lastGrant = Math.floor(Math.random() * 2 ** 40) + 1;
    private asking = new Map<number, { channel: Channel; resolve(value: unknown): void; reject(e: Error): void }>();
    private lastAsk = 0;

    /** Asks the terminal page behind `channel` (a channel of its own, never another page's) and resolves with its answer. */
    private askPage(channel: Channel, method: string, json: string): Promise<unknown> {
        return new Promise((resolve, reject) => {
            if (!isTerminal(channel) || !this.channels.has(channel)) return reject(new Error(failure("host", "the page that holds the file is gone")));
            const id = ++this.lastAsk;
            this.asking.set(id, { channel, resolve, reject });
            channel.send({ kind: "host-ask", id, method, json });
        });
    }

    /** The terminal page's answer to `askPage`: taken only from the channel that was asked. */
    answered(channel: Channel, id: number, ok: boolean, json: string) {
        const asked = this.asking.get(id);
        if (!asked || asked.channel !== channel) return;
        this.asking.delete(id);
        if (!ok) return asked.reject(new Error(json.startsWith("declined") ? json : failure("host", json)));
        try {
            asked.resolve(JSON.parse(json));
        } catch {
            asked.reject(new Error(failure("host", "the page's answer cannot be read")));
        }
    }

    /** The block of this session's own last applied transaction; 0: none yet. */
    private floor = 0;

    /**
     * The user's last transaction was applied in `block`, a moment before
     * this host was told (remote.ts: a frame's hello states it from the
     * record the signing frame wrote, floor-record.ts): the host that held
     * that floor ended with its last tab, and this one takes it up. The
     * floor only rises; anything but a block number is ignored.
     */
    notBelow(block: number) {
        if (!Number.isSafeInteger(block) || block <= 0 || block > 0xffff_ffff) return;
        if (block > this.floor) this.floor = block;
        this.pushedIn(block);
    }

    // ------------------------------------------- the floor of a page view
    //
    // floor.ts says what the floor is and what an answer below it is. Here:
    // who holds it, what raises it and which requests carry it.
    //
    //   - ONE PER PAGE VIEW (`floors`, by the page's channel): made at
    //     `attach` with no block, gone at `detach`. Nothing of it is the
    //     host's own, which may outlive the page (a shared worker).
    //   - IT RISES with (1) the block of every event the host delivers to a
    //     plugin, for every page open then; (2) the block of the user's own
    //     transaction, for every page open then and, for `FLOOR_STATED_MS`,
    //     for a page opened right after and for a plugin's read that is for
    //     no page (`pushed`); (3) the stamp of every answer used for a page.
    //   - A READ IS FOR the pages of the app whose plugin reads and for the
    //     page whose call is at the root of what the plugin is serving
    //     (`pagesFor`); its floor is the highest of theirs (`floorOf`).
    //   - IT IS SENT with every query the host makes: a plugin's `query`,
    //     `read`, `read_at` (`readFor`), and the host's own (the network's
    //     name, the lists the check reads).
    //   - IT IS DROPPED (`dropFloors`) by an answer far below it, by the
    //     event socket's reset notice and by another chain id.

    /** Each attached page view's floor (0: none yet). */
    private floors = new Map<Channel, number>();
    /** The block of the user's own last transaction as READS take it, and when it was learned; lowered and dropped as a page's floor is. */
    private pushed = { block: 0, at: 0 };
    /** Counts the times every floor was dropped: a read that was asking again for the floor of before stops. */
    private epoch = 0;
    /** When the plugins were last told to read again (`REREAD_EVERY_MS`). */
    private rereadAt = -Infinity;

    /**
     * The page `channel` was sent something of `block` by another way than this host (the legacy relay of
     * a page's own service's events, in the page's frame): its floor rises as for an event of this host's.
     */
    pageSaw(channel: Channel, block: number) {
        this.raise([channel], block);
    }

    private pushedIn(block: number) {
        if (block > this.pushed.block) this.pushed = { block, at: this.deps.now() };
        this.raise(this.channels, block);
    }

    /** The page views a read by `app`'s plugin is for: the app's own pages, and the page whose call is at the root of what it serves. */
    private pagesFor(app: string, root: number): Channel[] {
        const pages = [...this.channels].filter((channel) => channel.app === app);
        const asked = root ? this.open.get(root)?.channel : undefined;
        if (asked && !pages.includes(asked)) pages.push(asked);
        return pages;
    }

    /** The floor a request for `pages` carries: the highest of theirs, and the user's own transaction of a moment ago. */
    private floorOf(pages: Iterable<Channel>): number {
        const { block, at } = this.pushed;
        let floor = block && this.deps.now() - at < FLOOR_STATED_MS ? block : 0;
        for (const page of pages) floor = Math.max(floor, this.floors.get(page) ?? 0);
        return floor;
    }

    /** The highest floor of any page view open now: what the host's own questions carry when they are for no one page. */
    private anyFloor(): number {
        return this.floorOf(this.channels);
    }

    /** Something of `block` was shown to `pages` (an event, an answer): their floors rise to it. */
    private raise(pages: Iterable<Channel>, block: number) {
        if (!blockNumber(block)) return;
        for (const page of pages) if (this.floors.has(page) && block > this.floors.get(page)!) this.floors.set(page, block);
    }

    /** The node did not get to the floor in the time it was given: the floors of `pages` come down to what it answered, so that the next read does not wait again. */
    private lower(pages: Iterable<Channel>, block: number) {
        for (const page of pages) if ((this.floors.get(page) ?? 0) > block) this.floors.set(page, block);
        if (this.pushed.block > block) this.pushed = { block: 0, at: 0 };
    }

    /**
     * The chain the pages knew is gone (an answer far below the floor, the
     * socket's reset notice, another chain id): NO floor is held any more,
     * the next answer is taken whatever its block, and (`tell`) the plugins
     * are told that what they hold is to be read again, in the one way a
     * plugin already knows: its subscription ends with the kind `reset`,
     * its state says stale, it subscribes again and the new answer replaces
     * what it held whatever its block. At most once in `REREAD_EVERY_MS`.
     */
    private dropFloors(why: string, tell: boolean) {
        this.deps.log(`the floor is dropped: ${why}`);
        this.epoch += 1;
        this.deps.pql?.resetNames();
        for (const page of this.floors.keys()) this.floors.set(page, 0);
        this.pushed = { block: 0, at: 0 };
        this.floor = 0;
        this.seen = 0;
        if (!tell || this.ended || this.deps.now() - this.rereadAt < REREAD_EVERY_MS) return;
        this.rereadAt = this.deps.now();
        for (const [number, sub] of [...this.subs]) {
            this.subs.delete(number);
            if (!sub.head) this.socket?.unsubscribe(number);
            this.fail(sub.call, failure("reset", why));
        }
    }

    /** The chain's id as the node says it now: another than this host's is another chain, and nothing held of this one is a floor for it. */
    chainIs(id: string) {
        const says = id.trim().replace(/^"|"$/g, "").toLowerCase();
        if (says && /^[0-9a-f]+$/.test(says) && says !== this.deps.chain.toLowerCase())
            this.dropFloors(`the node's chain is ${says.slice(0, 16)}, not the one this page was following`, true);
    }

    /**
     * A plugin's read of its service, for the page views it is for
     * (`pagesFor`), carrying their floor (and the plugin's own `explicit`
     * block, for `read_at`) as `Psibase-At-Least-Block`. The answer is
     * judged by floor.ts: at the floor or above (or with no stamp) it is
     * given; a little below, the plugin's call stays open (what it shows is
     * kept) while the node is asked again, a bounded number of times, and
     * then the answer is given as it is, its stamp says so, and the floors
     * come down to it; far below, every floor is dropped and it is given.
     * Whatever is given raises those pages' floors to its stamp.
     */
    // AN APP WHOSE READS KEEP FAILING IS NOT ASKED FOR AS FAST AS ITS PLUGIN ASKS. A read that could not
    // be made (the node did not answer, refused, or the query could not be made ready) fails the plugin's
    // call at once, and a plugin may ask again at once. After two failures in a row, the app's next read
    // waits before anything is sent: half a second, doubling, at most ten seconds, counted from the last
    // failure. One read that is answered ends it.
    private failedReads = new Map<string, { count: number; at: number }>();
    private readWait(app: string) {
        const failed = this.failedReads.get(app);
        if (!failed || failed.count < 2) return 0;
        return Math.max(0, Math.min(10_000, 500 * 2 ** Math.min(failed.count - 2, 5)) - (this.deps.now() - failed.at));
    }
    /** ONE OF `app`'S READS: made after the wait its failures earned, and counted (answered: the count is over; failed: one more). */
    private async counted<T>(app: string, read: () => Promise<T>): Promise<T> {
        const wait = this.readWait(app);
        if (wait > 0) await new Promise<void>((resolve) => this.deps.setTimeout(resolve, wait));
        try {
            const answer = await read();
            this.failedReads.delete(app);
            return answer;
        } catch (error) {
            this.failedReads.set(app, { count: (this.failedReads.get(app)?.count ?? 0) + 1, at: this.deps.now() });
            throw error;
        }
    }
    private readFor(call: { app: string; root: number }, request: { content_type: string; body: Uint8Array }, explicit: number): Promise<Stamped> {
        return this.counted(call.app, () => this.readNow(call, request, explicit));
    }
    /**
     * WHICH CODE CHECKS A KEY (`psibase_client_plugin::host::key_checkers`; the rule is in hosts.md, "Which code
     * checks a key"). A client plugin reads only its own service's query doors, so it cannot learn which checker
     * account holds the code a key's claim names. The host hands it the node's own list: THE BODY OF
     * `GET /common/checkers` AS THE NODE GAVE IT, as bytes (hex text, as the broker reads bytes). The plugin reads
     * the list; this host does not.
     *  - NOTHING OF THE CALL IS READ (`hostCall`): no argument chooses a host, a path or an account.
     *  - ASKED OF THE NODE AT EVERY CALL, as nobody, and kept nowhere (deps.ts): the code an account holds may be
     *    replaced at any block, so what was read for one asking answers no other.
     *  - ANY CLIENT PLUGIN MAY ASK (it is what every host answers to anybody), and it is ONE OF ITS APP'S READS
     *    (`counted`): an app whose reads keep failing waits for this one too.
     *  - Every answer that is not the list, as bytes, FAILS the call in words; no bytes ARE an answer (the empty
     *    list is the node's to say). Nothing ever stands in for a list that could not be read.
     *  - It gives a plugin nothing to WRITE with: what a claim names is checked where a transaction leaves
     *    (consent.ts), as before.
     * Said with nobody to answer (a notification), nothing is read. A host made without it: "no such method".
     */
    private keyCheckers(call: HostCall) {
        if (call.notification) return;
        const read = this.deps.keyCheckers;
        if (!read) return this.fail(call.id, `${UNKNOWN_METHOD}${call.method}`);
        void this.counted(call.app, () => read()).then(
            (bytes) => this.reply(call.id, "ok", toHex(bytes)),
            (e) => this.fail(call.id, String((e as Error)?.message ?? e)),
        );
    }
    private async readNow(call: { app: string; root: number }, request: { content_type: string; body: Uint8Array }, explicit: number): Promise<Stamped> {
        const body = request.body;
        const epoch = this.epoch;
        const pages = this.pagesFor(call.app, call.root);
        const held = this.floorOf(pages);
        let answer = await this.deps.read(call.app, request.content_type, body, Math.max(held, explicit));
        for (let asked = 0; !this.ended && this.epoch === epoch; ++asked) {
            const floor = wanted(held, explicit, answer.block);
            const verdict = judge(floor, answer.block);
            if (verdict === "use") break;
            if (verdict === "far") {
                this.dropFloors(`${call.app}: a read for block ${floor} was answered as of block ${answer.block}`, true);
                break;
            }
            const pause = askAgain(asked, answer.waited !== undefined);
            if (pause === undefined) {
                this.deps.log(`${call.app}: the node did not reach block ${floor} (it answers as of block ${answer.block}): taken as it is`);
                this.lower(pages, answer.block);
                break;
            }
            this.deps.log(`${call.app}: a read for block ${floor} was answered as of block ${answer.block}: asked again`);
            if (pause > 0) await new Promise<void>((resolve) => this.deps.setTimeout(resolve, pause));
            if (this.ended || this.epoch !== epoch) break;
            answer = await this.deps.read(call.app, request.content_type, body, floor);
        }
        this.raise(pages, answer.block);
        this.saw(answer.block);
        return answer;
    }

    /** The highest block the node has been SEEN at: a read's stamp, a subscription's answer, the head on the event socket. */
    private seen = 0;
    private saw(block: number) {
        if (Number.isSafeInteger(block) && block > this.seen) this.seen = block;
    }

    /**
     * Resolves when the node's head has been seen at or above the session's
     * floor, the block of its own last applied transaction. A receipt
     * names the block its transaction is IN while that block is still being
     * produced, and the node tries the next transaction against its last
     * HEAD: sent at once, a transaction that depends on the one before is
     * refused for a state that does not have it yet. So it is not sent
     * until the head is there. Nothing is asked when a stamp at or above the
     * floor has been seen already (a read, an event). Otherwise the head is
     * awaited a bounded number of times (`ASK_AGAIN`): while the event
     * socket is live its block events say it, with no request; without one
     * (and when the socket has said nothing for four turns) the node is
     * asked for a stamp (`deps.headStamp`: one small request of the
     * supervisor's own origin). At the bound it REJECTS, with the kind
     * `host`: the transaction was not tried, and nothing is re-sent blind.
     */
    private async reachedFloor(): Promise<void> {
        for (let asked = 0; this.floor > this.seen; ++asked) {
            if (this.ended) throw new Error(failure("host", "the session ended"));
            if (asked >= ASK_AGAIN.times)
                throw new Error(
                    failure(
                        "host",
                        `the node has not reached block ${this.floor}, in which this session's last transaction was applied (it was last seen at block ${this.seen}): this transaction was not sent`,
                    ),
                );
            if (this.head === 0 || asked >= 4) this.saw(await this.deps.headStamp().catch(() => 0));
            if (this.floor > this.seen) await new Promise<void>((resolve) => this.deps.setTimeout(resolve, ASK_AGAIN.ms));
        }
    }

    /** The verify services `app`'s plugin may name in evidence, as the chain says now; undefined: it could not be read. */
    private verifiers(app: string): Promise<string[] | undefined> {
        if (!validApp(app)) return Promise.resolve(undefined);
        return readVerifiers(app, async (service, query) =>
            new TextDecoder().decode(await this.deps.query(service, GRAPHQL, new TextEncoder().encode(query), this.anyFloor())),
        );
    }

    /** The check's stores as this host has them, for a transaction of the page `channel`. */
    private stores(channel: Channel): ConsentStores {
        const { deps, ownDoor } = this;
        return {
            // The vault's own answer, asked through the frame that has the page (it is the one that signs; a frame
            // of another page may go while it is asked). Only the user this host is for has a vault here.
            ownKeys: async (user, app) => (ownDoor && user === deps.user ? ownKeysOf((request) => ownDoor(request, channel), app) : undefined),
            verifiers: (app) => this.verifiers(app),
            // Only a document reads the key store: where this host cannot, the user it was
            // started for stands (the frame said who that is), and the frame that signs reads it.
            enteredAs: (app) => (deps.enteredAs ? deps.enteredAs(app) : Promise.resolve(deps.user)),
            // The person's switch, read again by the check: of the user this host is for, and nobody else's.
            background: async (user, app) => !!deps.backgroundStore && user === deps.user && (await deps.backgroundStore.get(deps.chain, user, app))?.on === true,
            autoFill: (user) =>
                readAutoFill(
                    user,
                    async (service, query) => new TextDecoder().decode(await deps.query(service, GRAPHQL, new TextEncoder().encode(query), this.anyFloor())),
                    // The resource app's own row in this host's tables: where its plugin reads it.
                    () => deps.tables.get(FUEL_APP, AUTO_FILL_TABLE, AUTO_FILL_KEY),
                ),
        };
    }

    // On a cache miss the first answer waits for Accounts. Events and later
    // answers on this subscription stay ordered. Never stall another app or
    // deliver to a replacement subscription if this one has ended.
    // `time`: the block's, seconds since 1970; none where the host does not know it.
    private next(number: number, sub: Sub, block: number, time: number | null, answer: Uint8Array | Promise<Uint8Array> | null, events: readonly Uint8Array[]) {
        const send = (bytes: Uint8Array | null) => {
            if (this.subs.get(number) === sub)
                this.reply(sub.call, "next", { block, answer: bytes, events, time });
        };
        if (!sub.pending && !(answer instanceof Promise)) return send(answer);
        const failed = () => {
            if (this.subs.get(number) !== sub) return;
            this.subs.delete(number);
            this.socket?.unsubscribe(number);
            this.subFailed(sub.app);
            this.fail(sub.call, failure("refused", "the account names for this subscription could not be loaded"));
        };
        // Bound the backlog if the directory stops answering.
        sub.waiting = (sub.waiting ?? 0) + 1;
        if (sub.waiting > 128) {
            if (answer instanceof Promise) void answer.catch(() => undefined);
            return failed();
        }
        const pending = Promise.all([sub.pending, answer]).then(([, bytes]) => send(bytes), failed).finally(() => {
            --sub.waiting!;
            if (sub.pending === pending) sub.pending = undefined;
        });
        sub.pending = pending;
    }

    private events(): EventSocket {
        if (this.socket) return this.socket;
        const socket = (this.socket = this.eventSocket());
        // WHAT THE HOST ITSELF LISTENS FOR is registered here, before the socket has a connection, and goes with
        // each connection's first request (events.ts `register`: one filter for a service, whoever listens to
        // it). Of changed sites a signed-in user's host is told, and no other: the node tells a guest of blocks
        // only.
        if (this.deps.user)
            for (const filter of SITE_FILTERS)
                socket.register({ ...filter, event: (block, body) => this.siteChanged(block, body), heard: (block) => this.heard(filter.service, block) });
        return socket;
    }

    /**
     * One of the services that tell of changed sites is heard from `block` on (undefined: not now). THE HOST HEARS
     * OF CHANGED SITES ONLY WHILE EVERY ONE OF THEM IS HEARD: an app's plugin is served by either store, and what
     * one of them could not tell is not assumed because the other is heard. (All that are heard on a connection
     * are heard from the same block: the node's first answer on it, or the block a fork switch names.)
     */
    private heard(service: string, block: number | undefined) {
        if (block === undefined) this.heardOf.delete(service);
        else this.heardOf.add(service);
        this.heardFrom = this.heardOf.size === SITE_FILTERS.length ? block : undefined;
    }

    private eventSocket(): EventSocket {
        return createEventSocket(
            { ...this.deps.socket, token: this.deps.token, setTimeout: this.deps.setTimeout, now: () => this.deps.now() },
            {
                state: (state) => {
                    const before = this.socketWord();
                    // The socket was lost and is being made again: the name is asked again by whoever asks next.
                    if (state.status !== "live" && this.socketState?.status === "live") this.network = undefined;
                    // The connection was LOST and speaks again: the node behind it may be another, or the
                    // chain made again. One small request says the chain's id (and the head): another id
                    // drops every floor (`chainIs`). Not asked on the first connection.
                    if (state.status === "stale" || state.status === "not live") this.wasLost = true;
                    else if (state.status === "live" && this.wasLost) {
                        this.wasLost = false;
                        void import("./signed-proofs").then((proofs) => proofs.forkNoticed(0));
                        void this.deps.headStamp((id) => this.chainIs(id)).then(
                            (block) => this.saw(block),
                            () => undefined,
                        );
                    }
                    this.socketState = state;
                    if (state.status !== "connecting") this.socketSpoke = true;
                    if (state.status !== "live") {
                        this.head = 0;
                        this.headTime = null;
                    }
                    // THE PAGES ARE TOLD WHAT CHANGED FOR THEM, and nothing twice: not the first connection being made,
                    // and not "live" when it is subscribed (`socketWord`). (Told both, a page saw "starting, live" a
                    // second time at every load, and whoever asks once at each "live" asked twice.)
                    const now = this.socketWord();
                    if (now.status === before.status && now.reason === before.reason) return;
                    for (const channel of this.channels)
                        if (this.plugins.has(channel.app) && !this.apart.has(channel))
                            channel.send({ kind: "state", state: this.stateTo(channel) });
                },
                head: (block, time) => {
                    this.head = block;
                    this.headTime = time;
                    this.saw(block);
                    // The block moved on for everybody, also for those it held nothing for.
                    for (const [number, sub] of [...this.subs]) {
                        if (keptLong(sub, this.deps.now())) this.failedSubs.delete(sub.app);
                        if (sub.answered !== undefined && block > sub.answered && tellsOf(sub, block, 0))
                            this.next(number, sub, block, time, null, []);
                    }
                },
                answer: (number, block, status, body) => {
                    const sub = this.subs.get(number);
                    if (!sub) return;
                    if (status !== 200) {
                        this.subs.delete(number);
                        this.socket?.unsubscribe(number);
                        this.subFailed(sub.app);
                        return this.fail(sub.call, refusedQuery(status, body));
                    }
                    // The answer to a query this host compiled, as the GraphQL answer the plugin asked for.
                    let answer: Uint8Array | Promise<Uint8Array> = body;
                    if (sub.compiled) {
                        let read: ReturnType<Compiled["read"]>;
                        let why = "the service has other field definitions than the query was compiled for: subscribe again";
                        try {
                            read = sub.compiled.read(body, block);
                        } catch (error) {
                            why = `the service's answer cannot be read: ${error instanceof Error ? error.message : String(error)}`;
                        }
                        if (!read) {
                            // The schema held is not the service's (it was upgraded): forgotten, and the
                            // plugin's next subscription fetches the one it publishes now.
                            this.subs.delete(number);
                            this.socket?.unsubscribe(number);
                            this.deps.pql?.forget(sub.app);
                            return this.fail(sub.call, failure("refused", why));
                        }
                        answer = read;
                    }
                    sub.answered = block;
                    sub.told = block;
                    this.saw(block);
                    // An answer used for the app's pages: they do not read below it (floor.ts, 3).
                    this.raise(this.pagesFor(sub.app, 0), block);
                    // (That it was answered does not yet say it was of use to the plugin: `letGo`.)
                    sub.at = this.deps.now();
                    // An answer says its block and not when that was: the time is known only if it is the head's block.
                    this.next(number, sub, block, block === this.head ? this.headTime : null, answer, []);
                },
                events: (number, block, time, bodies) => {
                    const sub = this.subs.get(number);
                    if (sub?.answered === undefined) return;
                    // AN EVENT OF BLOCK `block` IS DELIVERED: the floor of every page view open now rises to
                    // it BEFORE the plugin hears of it, so that the read the event causes (the plugin's, or a
                    // view's through it, in the same turn or later) asks for that block. The node sends a
                    // transaction's events when it is applied, which is before its block is the head a query
                    // is answered from: asked plainly, that read was of the block before, and nothing asked
                    // again (floor.ts, 1). A block's notice with no event of this service in it raises nothing.
                    if (bodies.length > 0) this.raise(this.channels, block);
                    // (A notice with nothing in it, of a block the subscriber was told of already, is not said again.)
                    if (!tellsOf(sub, block, bodies.length)) return;
                    this.next(number, sub, block, time, null, bodies);
                },
                // The chain switched forks: what was held of the other branch is no floor (the socket ends the subscriptions itself),
                // and what each app's file was known to be of, and what was told of its site, were of that branch.
                reset: (block) => {
                    this.dropFloors("the chain switched forks", false);
                    for (const file of this.files.values()) file.asOf = 0;
                    this.changed.clear();
                    void import("./signed-proofs").then((proofs) => proofs.forkNoticed(block));
                },
                ended: (number, reason) => {
                    const sub = this.subs.get(number);
                    if (!sub) return;
                    this.subs.delete(number);
                    this.fail(sub.call, reason);
                },
            },
        );
    }

    /**
     * THE PLUGIN LET GO OF A SUBSCRIPTION. One it lets go of as soon as it was answered (`KEPT_MS`) says ONE thing:
     * THAT QUERY's answer was not what the plugin keeps. So THE SAME QUERY, asked again by that app, is held (`due`,
     * `sameAs`) like the next subscription after one the node refused: without this a plugin that keeps its
     * subscription up asked again at once, for ever, with a request to the node and an event to its pages in each
     * turn (seen 2026-12-14: a wallet's query that its service refuses inside a GraphQL answer, status 200).
     *
     * A DIFFERENT QUERY IS NOT HELD FOR IT: it is another question, and is passed on at once. A plugin that keeps
     * ONE subscription for all it follows opens it anew, wider, each time a view asks for one more part, and lets go
     * of the one before, answered a moment ago and of use. SEEN ON A NODE, 2026-12-21, as an exchange's page opened:
     * four subscribe calls within 0.2 s (its list of markets; that and the person's orders; those and the first
     * market; those and the market the address named), each replacing the one before. The second was answered and
     * let go of at once; held for that, the third and the fourth never reached the node, and the page stood still,
     * said to be live, until the person's next action a minute later. The answer was no failure: nothing was refused.
     *
     * THE ROW HAS A BOUND, so that a plugin which changes its query in every turn does not ask the node in every
     * turn: at `SHORT_ROW` in a row (the eighth) the app's next subscriptions are held whatever they ask, like after
     * a refusal, until a moment after the wait. One that was KEPT is the end of the row and of the count. (While a
     * failure that holds every query of the app's still waits for its moment, this one changes nothing of that.)
     *
     * THE WAIT (`retryAfter`) GROWS WITH WHAT WAS HELD AND CAME TO NOTHING AGAIN: the first of a row counts, and so
     * does a query let go of that was let go of before in this row (the loop: 2 s, 4 s, ... as ever), and one after
     * a failure that held them all. A replacement by a query not yet let go of in the row does not lengthen it: so
     * the same query asked again waits 2 s whatever was replaced meanwhile, and so does the first hold at the bound.
     */
    private letGo(sub: Sub) {
        if (sub.head || sub.at === undefined) return;
        if (keptLong(sub, this.deps.now())) return void this.failedSubs.delete(sub.app);
        const before = this.failedSubs.get(sub.app);
        const short = (before?.short ?? 0) + 1;
        const all = short >= SHORT_ROW || (before !== undefined && !before.passed && before.same === undefined);
        const grows = before === undefined || before.same === undefined || includesSubscription(before.same, sub.request);
        this.failedSubs.set(sub.app, {
            count: (before?.count ?? 0) + (grows ? 1 : 0),
            at: this.deps.now(),
            short,
            ...(all ? {} : { same: [...(before?.same ?? []), sub.request] }),
        });
    }

    /**
     * A subscription of `app`'s came to nothing that its plugin did not let go of itself (the node refused it; its
     * query could not be made ready; nobody is signed in): counted, and from now EVERY subscription of the app's is
     * held (`due`), whatever it asks.
     */
    private subFailed(app: string) {
        const before = this.failedSubs.get(app);
        this.failedSubs.set(app, { count: (before?.count ?? 0) + 1, at: this.deps.now(), short: before?.short ?? 0 });
    }
    /**
     * THE WAIT of an app whose subscriptions keep coming to nothing: how long from now before a moment of the app
     * passes its subscriptions on (2 s after one, doubling, a minute at most, from the last). A BOUND on what
     * moments cause, not a timer: nothing is scheduled for it, and nothing happens when it is over.
     */
    private retryAfter(app: string) {
        const failed = this.failedSubs.get(app);
        if (!failed) return 0;
        const wait = Math.min(60_000, 1000 * 2 ** Math.min(failed.count, 6));
        return Math.max(0, wait - (this.deps.now() - failed.at));
    }

    /**
     * `call` IS A SUBSCRIPTION OF ITS APP'S, `request` what it asks (`sameAs`), and `pass` passes it on (has it asked
     * for). AT ONCE; but AFTER ONE OF THE APP'S CAME TO NOTHING IT IS HELD, until a moment of the app that comes
     * after the wait (`passOn`):
     *   - after one the node refused, one whose query could not be made ready, a guest's, and at the bound of a row
     *     of short-lived ones (`SHORT_ROW`): WHATEVER IT ASKS;
     *   - after one its plugin let go of as soon as it was answered (`letGo`): ONLY IF IT ASKS THE SAME AGAIN. A
     *     different query is another question and goes on at once (the exchange's page of 2026-12-21, at `letGo`:
     *     its plugin's wider subscription, held for the narrower one it replaced, was never asked for).
     *
     * AN APP WHOSE SUBSCRIPTION FAILED IS NOT ASKED FOR AGAIN BECAUSE TIME PASSED. A plugin that keeps its
     * subscription up subscribes again the moment one ends (or after a pause of its own). The host used to pass that
     * next one on by a timer (`retryAfter`: 2 s, doubling to a minute), so the node, or the compiler, was asked again
     * and again for as long as the page was open, whatever the refusal was: a poll (seen on a node: a wallet told
     * "permission denied", asked again 2 s, 4 s, 8 s later). So it is held instead: its call stays open, its plugin
     * is told nothing new (what its pages show from the failure stands), and no timer is set. It is passed on when a
     * person is there for the answer, and the wait is the least time between two such askings.
     *
     * HELD FROM THE FAILURE ON, whenever the next one comes: also one a plugin makes after the wait is over, on a
     * pause of its own, for the clock alone passes nothing on. THE TWO LOOPS the wait was put in for do not turn: a
     * subscription that fails before it reaches the socket (the query could not be made ready: seen 2026-12-10,
     * pql.ts `ask`, a request in every turn, as fast as the browser could turn), and one that is answered and let go
     * of at once (`letGo`). Each is failed, its plugin subscribes again at once, and that one is held: one turn.
     */
    private due(call: HostCall, request: SubscriptionKey, pass: () => void) {
        const failed = this.failedSubs.get(call.app);
        if (failed && !failed.passed && (failed.same === undefined || includesSubscription(failed.same, request))) {
            this.held.set(call.id, { app: call.app, pass });
            this.saysHeld();
        } else pass();
    }

    /**
     * A MOMENT OF `app` (`moment`). Where a subscription of the app's came to nothing and THE WAIT SINCE IS OVER, its
     * subscriptions that are held are passed on, and from here they are no longer held (the next that comes to
     * nothing holds them again): so what this moment causes is asked for too (a plugin that subscribes when its page
     * calls, or when a live query is opened on it). A MOMENT INSIDE THE WAIT does nothing, and schedules nothing: the
     * next moment after the wait does. (Nothing failed, and some are held from before one was kept: passed on.)
     */
    private passOn(app: string) {
        const failed = this.failedSubs.get(app);
        if (failed && !failed.passed) {
            if (this.retryAfter(app) > 0) return;
            failed.passed = true;
        }
        // (Those held NOW, each if it still is when its turn comes: a plugin that is answered may let go of another in the same turn.)
        // (Each is not answered yet, and nothing of the app is followed until it is: `passedOn`, `saysHeld`.)
        for (const [id, held] of [...this.held])
            if (held.app === app && this.held.delete(id)) {
                this.passedOn.set(id, app);
                held.pass();
            }
        this.saysHeld();
    }

    private subscribe(call: HostCall, request: SubscriptionKey) {
        const sub = ++this.nextSub;
        if (request.content_type === HEAD) {
            // The chain's head, which is on the socket for everybody:
            // nothing is asked of the node for it.
            this.events().start();
            this.subs.set(sub, { call: call.id, app: call.app, answered: this.head, head: true, told: this.head, request });
            return this.reply(call.id, "next", { block: this.head, answer: new Uint8Array(), events: [], time: this.headTime });
        }
        const asks = sameAs(request);
        if (!this.deps.user) {
            // The node tells a guest of blocks only, and closes the socket of one that asks a service's query. So
            // it is not sent: it is failed here, AT ONCE the first time, and that is a subscription that came to
            // nothing. So the next one of a plugin that asks again at once is HELD like any other (`due`: it does
            // not spin, and no timer is set for it), and failed in the same words when a moment passes it on.
            return this.due(call, asks, () => {
                this.subFailed(call.app);
                this.fail(call.id, failure("not-signed-in", "sign in to follow this live: the network tells a guest of blocks only"));
            });
        }
        // GraphQL text for the service's `/graphql`; a pql request, as the bytes it is, for its `/pql`
        // (door.ts). Nothing else is carried, and what is fetched (the pql schema) is not subscribed to.
        const to = request.content_type === GRAPHQL ? undefined : door(request.content_type);
        if (request.content_type !== GRAPHQL && to?.method !== "POST")
            return this.fail(call.id, failure("host", `the event socket does not carry ${request.content_type}`));
        let query: string | Uint8Array = to ? request.body : new TextDecoder().decode(request.body);
        let queryDoor = to ? { target: to.path, contentType: to.contentType ?? PQL } : undefined;
        // GraphQL text for a service that takes pql is compiled here, as for a read (pql.ts): the
        // compiled query goes to `/pql`, and its answer is read back into a GraphQL answer when it comes.
        let compiled: Compiled | undefined;
        const start = () => this.subscribeWith(call, sub, asks, query, queryDoor, compiled);
        if (!to && this.deps.pql) {
            const text = query as string;
            const pql = this.deps.pql;
            // AN APP WHOSE SUBSCRIPTION CAME TO NOTHING IS HELD HERE TOO, before anything is asked for it
            // (`due`). A subscription that fails before it reaches the socket (the query could not be
            // made ready) is failed at once, and a plugin that keeps its subscription up subscribes
            // again at once: not held, that was a loop with a request in it, as fast as the browser
            // could turn (seen 2026-12-10: pql.ts, `ask`).
            return this.due(call, asks, () => void pql.compile(call.app, text).then(
                (made) => {
                    if (this.ended) return;
                    if (made) {
                        compiled = made;
                        query = made.body;
                        const pql = door(PQL)!;
                        queryDoor = { target: pql.path, contentType: pql.contentType ?? PQL };
                    }
                    start();
                },
                (error) => {
                    this.subFailed(call.app);
                    this.fail(call.id, error instanceof Error ? error.message : String(error));
                },
            ));
        }
        start();
    }

    private subscribeWith(call: HostCall, sub: number, asks: SubscriptionKey, query: string | Uint8Array, queryDoor: { target: string; contentType: string } | undefined, compiled: Compiled | undefined) {
        // Remembered for the next time this app's plugin is started (see `plugin`).
        if (this.deps.user && !this.subscribers.has(call.app)) {
            this.subscribers.add(call.app);
            void this.deps.subscribed.set(call.app, true);
        }
        const send = () => {
            if (this.ended) return;
            this.subs.set(sub, { call: call.id, app: call.app, answered: undefined, head: false, told: 0, request: asks, ...(compiled ? { compiled } : {}) });
            if (queryDoor) this.events().subscribe(sub, call.app, query, queryDoor);
            else this.events().subscribe(sub, call.app, query as string);
        };
        // (Held, and on no timer, after a subscription of the app's came to nothing: `due`.)
        const begin = () => this.due(call, asks, send);
        // The floor holds for a subscription as for a read: its first answer is the state as of the node's
        // head, so it is not asked for while the head is below the block of the user's last transaction
        // (a host started right after one: the answer would be the state before the user's own write, and
        // a plugin that fills what it shows from it would show that). At most about a block, once; nothing
        // is waited for when the head was already seen there. At the bound it is asked for as it is.
        if (this.floor > this.seen) void this.reachedFloor().then(begin, begin);
        else begin();
    }
}
