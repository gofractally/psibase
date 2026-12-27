import { isDeviceReport, type DeviceReport } from "./device-status";
import { appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
// ONE SUPERVISOR FOR EVERY APP, held by the dock (gofractally/psibase#2444).
//
// On a page of its own an app's page makes a hidden frame of the
// supervisor's host and speaks to it; the frame reads the app from the
// origin of the window that posted. In the dock there is ONE such frame,
// the dock's, and an app's page speaks to ITS PARENT, the dock. The dock
// carries each message to the frame on a channel it opened AS THE VIEW OF
// THAT APP: the dock names the app, by the window it made for that app's
// own origin, never by anything a page said. That is the allowance the
// supervisor makes for the dock (Supervisor host/shell.ts).
//
// WHAT IS CARRIED, and nothing else:
//   page → supervisor: `open`, `call`, `close`, `network-name`. A `view` a
//     page sends is dropped. A page's channel is renamed
//     `<app>:<the window's number>:<its own name>`, so that no page can
//     name another's, and two pages of one app (its tab in the dock and its
//     approval page on top of another app) never share one.
//   supervisor → page: `state`, `reply`, `event`, `network-name`, to the
//     window the channel was opened by, at that app's origin.
//   ALSO CARRIED, both ways, for every page but the terminal page's: `seal` and `unseal` (the vault seals or opens
//     THAT APP'S data for the dock's account: Supervisor host/seal.ts). The app is the dock's word as for every
//     channel; the bytes are carried as they are and the dock keeps none. The dock says in its hello that it
//     carries them (`CARRIES`), so that a page under a dock from before does not wait for an answer.
// WHAT THE DOCK ANSWERS ITSELF: `session` and `accounts` (who the dock is
// signed in as: the one account for every app here).
// WHAT THE SUPERVISOR TELLS THE DOCK, on the channel of the page that
// asked: `dock-present` (another app's plugin needs the person's decision:
// put that app's approval page on top) and `dock-dismiss` (it is decided:
// take the page away). The dock tells it `undecided` when the person
// closed that page without deciding.
// AND OF BACKGROUND TRANSACTIONS (Supervisor BACKGROUND-SEND.md, "For Home"; `Carrier.backgroundHeard`): on the
// channel of an app's page, that the app asks the person whether it may submit transactions in the background
// (`dock-background-ask`) and that the question is over (`dock-background-over`); on whichever of the dock's
// channels, that an app submitted one (`dock-background-acted`). None of these is told to a page. The dock answers
// the question on that page's channel (`background-answer`), and reads and turns the person's switches on its own
// channel (`background-list`, `background-unwatch`, `background-set`).
// AND OF THE RECORD OF WHAT THIS BROWSER SENT (Supervisor SIGNED-LOG.md, "For Home"; `Carrier.signedHeard`). A page's
// reading of it (`signed`) is carried as a call is, and its answer back; who may read is the supervisor's to say. On
// the channel of an app's page the frame tells the dock that the person is to be asked whether that app may read it
// (`dock-signed-ask`) and that the question is over (`dock-signed-over`); on whichever of the dock's channels, that a
// transaction was applied as the account which this browser did not send (`dock-signed-elsewhere`). None of these is
// told to a page. The dock answers the question by writing the app's line on that page's channel (`signed-allow`,
// `signed-deny`), and lists the lines and turns their switches on its own channel (`signed-list`, `signed-unwatch`,
// `signed-allow`, `signed-deny`). On its own channel too it asks what the person was not told of (`signed-missed`) and
// says what they were shown (`signed-told`). WHAT THE FRAME'S HELLO DOES NOT NAME IS NOT SENT TO IT (`frameUp`): the
// list and the switches only where it names `signed`, those two only where it names `signed-elsewhere`.
// AND THE WORD THAT ERASES WHAT THIS BROWSER KEPT (Supervisor host/erase-dock.ts; `Carrier.eraseKept`): `erase-kept`, on
// the dock's own channel, at the person's second press in Home's settings (erase-core.ts). The frame erases in its own
// storage and answers when that has ended; nothing here ends the wait but that answer, or the frame's saying hello
// again (its document was loaded anew: the erasing is ended as interrupted, `frameUp`). It is the dock's own word: no
// page's `erase-kept` is carried (`CARRIED`), and it is sent only to a frame whose hello names it.
//
// WHO THE DOCK IS ENTERED AS ON THIS DEVICE. The dock's account is the
// node's word (the session cookie at the dock's host). What an app's page
// can DO as that account is the supervisor's: its frame holds the
// account's records, token and key in ITS OWN ORIGIN'S storage. The two
// are kept by different things and can part: a cookie has no port and
// outlives what a browser clears of a site's storage; the storage belongs
// to one scheme, host AND port. (Seen 2026-12-10: signed in at port 8080,
// then the same network opened at port 8180. The node answered the
// account at 8180, the supervisor's frame there held nothing, and every
// app's page in the dock was told "nobody" and drew its own Sign in under
// a dock that showed the account.) So:
//   - every `state` the supervisor's frame sends says who its host runs
//     as, and on the dock's channels that is who the DOCK is entered as
//     on this device. The dock is told each time (`device`);
//   - A PAGE IS NEVER TOLD A STATE OF ANYBODY BUT THE DOCK'S ACCOUNT: not
//     another account's and not nobody's. It stays as it was ("starting")
//     and the dock puts it right (main.ts `onDevice`);
//   - the dock also asks, on its own channel, before any app says
//     anything (`askDevice`: the frame's own `session` answer, read fresh).
//
// THE TERMINAL PAGE (`cli`) IN THE DOCK. The network's terminal page runs
// every app's text screen inside itself, and so it names the app each of
// its channels speaks for. On its own address the supervisor allows that
// to `cli`'s origin. In the dock, the dock passes the name on for the frame
// it made for `cli`, and for no other frame, WITH THE MARK `terminal`: the
// supervisor then holds that channel to the terminal page's narrower rule
// (an app's own actions only; no approval page is put up for it), under
// the dock's session. For that frame the dock also carries the terminal
// page's three own requests (`view-module`: an app's screen file; `views`:
// which apps have one; `host-answer`: what the person chose in a file
// chooser) and hands back their answers and the host's questions.
//
// WHAT THE DOCK ASKS FOR ITSELF, FOR ITS BAR (the "one bar": the account's
// fuel under its name, and in the account's panel its balance of the
// system token). Both are the account's own figures, which a service
// answers only to the account itself; the dock's page holds no token and
// asks no host for them. It asks THE APP THAT OWNS THE FIGURE, through the
// one supervisor, as that app's own view would: on a channel of the dock's
// own that it opens as the view of that app (`ask`), a READ method of the
// app's client plugin, and nothing else. No page's channel is used and no
// page can reach these: they are named `dock/<app>`, which no page's
// channel can be (`<app>:<number>:<name>`). A state the supervisor sends
// on one is who the dock is entered as, like on the others.
//
// AND WHAT THE DOCK WATCHES FOR ITSELF, on those same channels (`live`): a
// LIVE QUERY of the app's plugin, opened as that app's own view would open
// it, answered now and again whenever what it selects changes. The query
// and every answer are bytes, handed on as they came. Nothing here waits
// on a clock for one and nothing asks again: a query is open until it is
// stopped, its plugin ends it, or its channel is closed.
//
// Nothing here touches the document: `post` sends to the supervisor's
// frame, `tell` to a page's window, so that this is tested without a
// browser.
import { actedOf, askedOf, overOf, rowsOf, saidOf, whyOf } from "./background-wire";
import { erasedOf } from "./erase-core";
import type { BackgroundActed, BackgroundAnswer, BackgroundAsked, BackgroundOver, BackgroundRow, BackgroundSaid, BackgroundWhy, ErasedSaid, SignedAnswer, SignedAsked, SignedElsewhere, SignedLine, SignedMissed, SignedOver, SignedSaid, SignedWhy } from "./hooks";
import { eventBlockOf, failureOf, SESSION_ENDED } from "./roles-core";
import { TOLD_MAX, elsewhereOf, isSentId, linesOf, missedOf, signedAskedOf, signedOverOf, signedSaidOf, signedWhyOf } from "./signed-wire";

export const REQUEST = "CLIENT_PLUGIN_REQUEST";
export const MESSAGE = "CLIENT_PLUGIN_MESSAGE";
export const READY = "CLIENT_HOST_READY";
export const PROTOCOL = 1;
/** The id the page library gives its frame of the supervisor's host, and looks for (common-lib client-plugin.ts `HOST_FRAME`). */
export const HOST_FRAME_ID = "iframe-client-host";

const CARRIED: ReadonlySet<string> = new Set(["open", "schema", "call", "close", "network-name", "seal", "unseal", "live", "live-stop", "signed"]);
const BACK: ReadonlySet<string> = new Set(["state", "reply", "event", "network-name", "seal", "live-end", "signed"]);
/**
 * A PAGE'S LIVE QUERY (common-lib client-plugin.ts `live`) is carried as a call is: on the page's own channel, to the
 * app the dock made its frame for. The query and every answer are BYTES (`Uint8Array`) and go on as they came: the
 * dock reads neither and makes neither text. The most a query and one answer may be (common-lib messaging).
 */
export const LIVE_QUERY_MAX_BYTES = 64 * 1024;
export const LIVE_ITEM_MAX_BYTES = 8 * 1024 * 1024;
const isBytes = (value: unknown, most: number): value is Uint8Array => Object.prototype.toString.call(value) === "[object Uint8Array]" && (value as Uint8Array).byteLength <= most;
/** One answer of a live query: the block it is of, whether it holds what is not confirmed yet, whether it is kept current, and the answer's BYTES as the plugin wrote them. */
export type LiveItem = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };
/** Whether what came is one answer of a live query as it is carried (common-lib messaging `isLiveItem`): for a page's query and for the dock's own. */
const isLiveItem = (item: { block?: unknown; pending?: unknown; followed?: unknown; answer?: unknown }): item is LiveItem =>
    Number.isInteger(item.block) && (item.block as number) >= 0 && typeof item.pending === "boolean" && typeof item.followed === "boolean" && isBytes(item.answer, LIVE_ITEM_MAX_BYTES);
/** What a query is told that was sent an answer which is none. */
const NOT_A_LIVE_ITEM = "what came for the live query is not an answer of one (or is more than 8 MiB)";
/**
 * THE BYTE VALUES OF A PAGE'S CALL AND OF ITS RESULT (common-lib messaging `Beside`) are carried as a live query's
 * bytes are: `beside.bytes`, a list of `Uint8Array`, goes on as it came, both ways, and the dock reads neither it
 * nor the JSON whose markers name its values. What is not byte values as they are carried (text, a list of numbers,
 * more than 8 MiB together, more than 64 values) is not carried, and the page is told in words.
 */
export const CALL_BYTES_MAX = 8 * 1024 * 1024;
export const CALL_BYTES_MAX_VALUES = 64;
type Beside = { marker: string; bytes: Uint8Array[] };
const isBeside = (value: unknown): value is Beside => {
    const v = value as { marker?: unknown; bytes?: unknown } | null;
    if (!v || typeof v.marker !== "string" || !/^[0-9A-F]{32}$/.test(v.marker) || !Array.isArray(v.bytes) || v.bytes.length > CALL_BYTES_MAX_VALUES) return false;
    let total = 0;
    for (const bytes of v.bytes as unknown[]) {
        if (!isBytes(bytes, CALL_BYTES_MAX)) return false;
        total += bytes.byteLength;
    }
    return total <= CALL_BYTES_MAX;
};
const buffersOf = (beside: Beside): Transferable[] => [...new Set(beside.bytes.map((bytes) => bytes.buffer as ArrayBuffer))];
/**
 * What the dock does for a page beside calls, as its hello says it (common-lib dock.ts `DockHello.carries`): `seal`
 * (carried to the supervisor's frame), `peer` (the introducer, which the dock itself is the router of: peer.ts), `live`
 * (a page's live query) and `signed` (a page's reading of the record of what this browser sent: Supervisor
 * SIGNED-LOG.md. Until the dock says so, a page in it is told the supervisor has no such call).
 */
export const CARRIES: readonly string[] = ["seal", "peer", "live", "signed", "packed"];
/**
 * A frame of the supervisor's host says in its hello which questions of its own it answers (common-lib messaging
 * `CLIENT_HOST_ANSWERS`). `signed`: it has a page's reading of the record, the question, and the dock's five actions on
 * who may read. `signed-elsewhere`: it has the notice of a transaction this browser did not send, and the dock's two
 * actions on what the person was not told of (`signed-missed`, `signed-told`).
 */
const SIGNED = "signed";
const SIGNED_ELSEWHERE = "signed-elsewhere";
/**
 * The dock's word to the frame to erase what this browser kept, and its name in the frame's hello (Supervisor
 * host/erase-dock.ts `ERASE_KEPT`). The frame names it after the page library's list: it is no page's to ask.
 */
const ERASE_KEPT = "erase-kept";
/** What a page is told of its reading of the record under a supervisor that has no such call (the page library's own words for it). */
export const NO_SIGNED_CALL = "this supervisor has no call that reads the log of what was sent";
/** The most hex a `seal` / `unseal` carries: what the supervisor takes (host/seal.ts `SEALED_CAP`), as hex. */
const SEAL_HEX = 2 * (2 * 262_144 + 256);
/** Not done by the vault: `code` is the supervisor's word for why ("locked", "another-account", "refused", "unavailable"). */
export class SealError extends Error {
    constructor(readonly code: string, message: string) {
        super(message);
    }
}
/** The dock's own account (common-lib `DOCK_APP`): a question of the dock's OWN plugin is the dock's page asking as any app's page does, and names no view. */
export const DOCK = "home";
/** What a page is told of a request the dock does not carry (`notCarried`). */
export const NOT_CARRIED = "Home does not carry this app's requests now";
/** The network's terminal page: the one app whose frame may name the app a channel speaks for. */
export const TERMINAL_APP = "cli";
const CARRIED_FOR_TERMINAL: ReadonlySet<string> = new Set(["view-module", "views", "host-answer"]);
const BACK_TO_TERMINAL: ReadonlySet<string> = new Set(["view-module", "views", "host-ask", "present"]);
const ID = /^[A-Za-z0-9_-]{1,64}$/;
const APP = appNamePattern;
/** A request of the vault's frame as the sign-in page takes one (`dock-key-needed`). What is not one is not passed on. */
const ENTER_REQUEST = /^[A-Za-z0-9._~-]{1,512}$/;

/** A page the dock made a frame for: which app's, and a number of the dock's own for that frame. */
export type PageId = number;

/** The plugin of `app` needs the person's decision on its request `request`; `asker` is the page whose call waits. */
/** How long the frame is waited for on a send in a role: a signature may be asked of the person in between. */
const ROLES_WAIT_MS = 120_000;
export type Asked = { app: string; request: string; asker: PageId; askerApp: string; channel: string };

export interface Carrier {
    backgroundPeers(user: string, apps: readonly string[]): void;
    peerFlush(user: string, app: string): void;
    peerLive(user: string, command: Record<string, unknown> & {app:string}): boolean;
    peerStatus(user: string, app: string, account: string): void;
    peerFetch(user: string, app: string, account: string, cid: Uint8Array): Promise<Uint8Array | undefined>;
    /** A message from the page `page` (a frame the dock made for `app`). `true`: it was one of the supervisor's requests. */
    from(page: PageId, app: string, data: unknown): boolean;
    /** A message from the supervisor's frame (already known to be from its window and its origin). */
    back(data: unknown): void;
    /** The page is gone: its channels are closed, and what was shown for its calls is over. */
    gone(page: PageId): void;
    /** The person closed the approval page for `asked` without deciding. */
    undecided(asked: Asked): void;
    /**
     * A SEND IN A ROLE WAS ANSWERED BY THE DOCK'S OWN WINDOW (main.ts, "sends in a role"): the call of the asking
     * page that waits on this request is answered with THAT, in place of the supervisor's "undecided" refusal:
     * `proposed` or `sent` as the call's result, or a refusal in the dock's words. Once, for the next refused reply
     * on that page's channel; a reply that succeeds is never touched. (Until the supervisor knows roles itself.)
     */
    roleAnswer(asked: Asked, answer: { result: "proposed" | "sent" } | { refused: string }): void;
    /**
     * A SEND IN A ROLE, UNWOUND BY THE DOCK: `roles-wrap` (the `wrap` of the auth plugin of the account named, which
     * the frame finds from the chain) and `roles-send` (what the bottom layer signs, sent as the person `as`).
     * Resolves with the frame's answer; rejects with its words.
     */
    roles(action: "roles-wrap" | "roles-send" | "roles-use" | "roles-render" | "roles-working", as: string, payload: object): Promise<unknown>;
    /** The network's name, as the supervisor says it (its own question of the network, on a channel of the dock's own); undefined: it has none, or could not say. */
    networkName(): Promise<string | undefined>;
    /**
     * Asks the supervisor's frame who the dock is entered as on this device, now. The answer comes to `device`: the
     * frame's own, or the state of its host. A frame that cannot say has said nothing yet. One that says nothing of
     * who while the dock's questions wait (`ASK_WAIT_MS`) is told as NOBODY ("").
     */
    askDevice(): void;
    /**
     * THE DOCK'S OWN QUESTION of `app`'s client plugin, for its bar: a read method and its arguments by name. Resolves
     * with the plugin's answer; rejects with its words, when the session ended, or when no answer came in time.
     * IT ONLY READS (Supervisor DOCK-APPS.md, section 14): the call says nothing of a press, and on the dock's channel
     * to an app's plugin the supervisor then has nothing signed, no key used, no outside host reached and nobody
     * shown anything for it, whatever the plugin tries while it answers. So it is safe to ask of ANY app, also one
     * the dock's code never named. (A live query, `live`, only reads too.)
     */
    ask(app: string, method: string, args?: object): Promise<unknown>;
    askHome(method: string, args: Uint8Array): Promise<Uint8Array>;
    /**
     * WHAT THE PERSON DOES IN THE DOCK'S OWN UI, done by `app`'s client plugin: `ask`, WITH THE WORD THAT A PRESS OF
     * THE PERSON IS BEHIND IT (`intent: true`). The supervisor then takes the call as it takes that app's own page's:
     * the plugin's own service's actions are signed as the person. ONLY FOR A PRESS, and only of an app the dock
     * means by name; never for something the dock asks by itself. Answers and fails as `ask` does.
     */
    intent(app: string, method: string, args?: object): Promise<unknown>;
    /**
     * `app`'s plugin said `event` on the dock's own channel to it (opened by the first `ask`, `live` or `listen`).
     * `block`: the block the host says the event is of. `record`: what the plugin said with it (the event's own
     * record, read from the JSON the host carries it as); undefined where it said nothing that can be read.
     */
    on(app: string, event: string, handler: (block: number | undefined, record: unknown) => void): void;
    /**
     * THE DOCK'S OWN LIVE QUERY of `app`'s client plugin, on the dock's channel to it (opened as `ask` opens it):
     * `query` is the prepared query's BYTES and goes on as it is; each answer is handed to `onItem` with its bytes
     * as they came. `onEnd` is told ONCE when the query is over other than by its own stop: the plugin or the host
     * ended it (their words), what came was no answer, the channel's host became another session's (a role entered
     * or left), or the dock closed its channels (`forgetOwn`: another account). A query that cannot be opened
     * (nobody signed in, an app the dock does not ask, a query that is not bytes or is too long) is told its end
     * the same way, after this call has returned. Returns the stop: the supervisor is told nobody waits, and
     * nothing more is handed over. NOTHING HERE RUNS ON A CLOCK: no time limit and no asking again; whoever
     * opened the query opens it again when it wants it again.
     */
    live(app: string, query: Uint8Array, onItem: (item: LiveItem) => void, onEnd: (reason?: string) => void): () => void;
    /** The dock's channel to `app`'s plugin is opened, with nothing asked: so that what the plugin says (`on`), and what its host says of itself (`hostState`), is heard. */
    listen(app: string): void;
    /** The dock's account changed: what was asked for the last one is void, its channels are closed, and every live query open on them is told its end. */
    forgetOwn(): void;
    /**
     * THE DOCK'S OWN DATA, sealed or opened by the vault for `as` (its settings: common-lib settings.ts), on the dock's
     * own channel: the supervisor takes the app from the dock's origin, as for any page. Hex in, hex out; rejects
     * with a `SealError`.
     */
    seal(action: "seal" | "unseal", name: string, data: string, as: string): Promise<string>;
    sealBytes(action: "seal" | "unseal", name: string, data: Uint8Array, as: string): Promise<Uint8Array>;
    /**
     * THE SUPERVISOR'S LIST OF OUTSIDE HOSTS, for `app`, read or changed by the dock (Supervisor OUTSIDE-HOSTS.md,
     * "The dock's three actions"): on the dock's own channel `dock/<app>`, which no page's channel can be named.
     * `outside-add` carries the question the person answered (`asked`: the same line, and how long it was up).
     * Never rejects: no answer, or one that is not one, is `{ ok: false, why }`.
     */
    outside(app: string, action: "outside-list" | "outside-add" | "outside-remove", line?: { via: string; host: string; shown_ms?: number }): Promise<OutsideAnswer>;
    /**
     * A TICKET FOR THE ACCOUNT'S CONNECTION TO A PROVIDER'S INTRODUCER (Supervisor host/intro-ticket.ts), on the
     * dock's own channel: the supervisor's frame asks the node for it with `as`'s token, which stays there, and
     * gives it to the dock and to no page. `provider`: that node's origin; none: this network's own. No page's
     * request for one is carried (`CARRIED`).
     */
    ticket(as: string, provider?: string): Promise<{ ticket: string; socket: string }>;
    /**
     * THE ACCOUNT'S OWN PUBLISHED KEYS, one an app (Supervisor host/publish-roots.ts `keyRowsAsked`), on the dock's
     * own channel. Without `remove`: the rows (one read; nothing is sent). `remove` with `press` true: THE PERSON
     * PRESSED "Remove" on that app's row in the dock's panel; the supervisor's frame removes it (one transaction of
     * the account's) and answers the rows as they are then. The caller says `true` only for a press the browser says
     * the person made. No page's request for this is carried (`CARRIED`). Rejects where it could not be read or done.
     */
    /** `marked`: the dock's look at its start, answered only from a mark the supervisor's frame keeps (no rows, and nothing asked of the node, where there is none). */
    keyRows(as: string, remove: string | undefined, press: boolean, marked?: boolean): Promise<KeyRow[]>;
    /**
     * BACKGROUND TRANSACTIONS: WHAT THE SUPERVISOR'S FRAME TELLS THE DOCK OF THEM BY ITSELF (Supervisor
     * BACKGROUND-SEND.md, "For Home"; what each message is held to: background-wire.ts). `onEvent` is handed each;
     * the function returned stops it.
     *   A QUESTION (`dock-background-ask`) IS TAKEN ONLY ON THE CHANNEL OF A PAGE OF THAT SAME APP THAT THE DOCK
     *   CARRIES. The app is the dock's own word for the frame it made that channel for: a question that names another
     *   app, or comes on the terminal page's channel or on a channel that is no page's, is dropped and said in the
     *   log (`dropped`).
     *   IT IS OVER (`dock-background-over`) at the frame's word on that same channel; and, said here in the frame's
     *   place, when that channel is closed (the page is gone) or its host becomes another: the frame says nothing of
     *   a question then.
     *   A TRANSACTION AN APP SUBMITTED (`dock-background-acted`) IS TAKEN ON WHICHEVER CHANNEL IT COMES: the app is
     *   the message's own `app`, never the channel's.
     */
    backgroundHeard(onEvent: (event: BackgroundAsked | BackgroundOver | BackgroundActed) => void): () => void;
    /**
     * `background-answer`: what the person did with the question `of`, on the channel that question came on, and for
     * how long it had been in view. Never rejects. A question that is not up here (over, or its page gone) is
     * answered `not-a-page` and nothing is sent; no word in time: `no-answer`.
     */
    backgroundAnswer(of: Pick<BackgroundAsked, "session" | "ask">, answer: BackgroundAnswer, shown_ms: number): Promise<BackgroundSaid>;
    /**
     * `background-list`, LIVE, on the dock's own channel: `onSaid` is handed the frame's list now and again after
     * every change of it, or the frame's refusal. ONE AT A TIME, as the frame keeps one: another one opened ends
     * this one, which is handed nothing more. Returns the stop (`background-unwatch`). NOTHING HERE RUNS ON A CLOCK:
     * the list is never asked for a second time, and no time is set for its answer.
     */
    backgroundList(onSaid: (said: { ok: true; apps: BackgroundRow[] } | { ok: false; why: BackgroundWhy }) => void): () => void;
    /** `background-set`, on the dock's own channel: the switch of an app that asked. Never rejects; no word in time: `no-answer`. */
    backgroundSet(app: string, on: boolean): Promise<BackgroundSaid>;
    /**
     * THE RECORD OF WHAT THIS BROWSER SENT: WHAT THE SUPERVISOR'S FRAME TELLS THE DOCK OF IT BY ITSELF (Supervisor
     * SIGNED-LOG.md, "For Home"; what each message is held to: signed-wire.ts). `onEvent` is handed each; the function
     * returned stops it.
     *   THE QUESTION (`dock-signed-ask`: may this app read the record?) IS TAKEN ONLY ON THE CHANNEL OF A PAGE OF THAT
     *   SAME APP THAT THE DOCK CARRIES. The app is the dock's own word for the frame it made that channel for: a
     *   question that names another app, or comes on the terminal page's channel or on a channel that is no page's,
     *   is dropped and said in the log (`dropped`).
     *   IT IS OVER (`dock-signed-over`) at the frame's word on that same channel; and, said here in the frame's place,
     *   when that channel is closed (the page is gone): the frame says nothing of a question then. (Not when the
     *   channel's host becomes another: the question is the frame's, and its number is the frame's own.)
     *   A TRANSACTION APPLIED AS THE ACCOUNT THAT THIS BROWSER DID NOT SEND (`dock-signed-elsewhere`) IS TAKEN ON
     *   WHICHEVER CHANNEL IT COMES, and only where the account it names is who the dock is signed in as: any other is
     *   dropped and said in the log. A ROLE'S ACCOUNT IS ANOTHER, while that role is in use as at any time: nothing of
     *   the supervisor's listens as a role's account, so its frame posts none for one (Supervisor SIGNED-LOG.md, "Not
     *   built"), and the person's own is told while they act in a role as it is with none. (The account is a name of
     *   any length the chain takes: signed-wire.ts.)
     */
    signedHeard(onEvent: (event: SignedAsked | SignedOver | SignedElsewhere) => void): () => void;
    /**
     * THE PERSON'S ANSWER TO THE QUESTION `of`, written as the app's line on the channel that question came on:
     * `signed-allow` (with how long the question had been in view) or `signed-deny`. Never rejects. A question that
     * is not up here (over, or its page gone) is answered `not-a-page` and nothing is sent; no word in time:
     * `no-answer`.
     */
    signedAnswer(of: Pick<SignedAsked, "session" | "ask">, answer: SignedAnswer, shown_ms: number): Promise<SignedSaid>;
    /**
     * `signed-list`, LIVE, on the dock's own channel: `onSaid` is handed the frame's list now and again after every
     * change of it, or the frame's refusal. ONE AT A TIME, as the frame keeps one: another one opened ends this one,
     * which is handed nothing more. Returns the stop (`signed-unwatch`). NOTHING HERE RUNS ON A CLOCK: the list is
     * never asked for a second time, and no time is set for its answer.
     * SENT ONLY TO A FRAME WHOSE HELLO NAMES `signed`, once it has come up (asked before, it waits for the hello). A
     * frame that names none keeps no such lines: nothing is sent to it, not the stop either, and the list is said, once
     * this call has returned, to be of no app.
     */
    signedList(onSaid: (said: { ok: true; apps: SignedLine[] } | { ok: false; why: SignedWhy }) => void): () => void;
    /**
     * THE SWITCH OF AN APP THAT HAS A LINE, on the dock's own channel: `signed-allow` (`shown_ms`: how long its row
     * had been in view) or `signed-deny`. Never rejects; no word in time: `no-answer`. Sent only to a frame whose hello
     * names `signed`: one that names none has no line of any app, and is answered for (`not-asked`) with nothing sent.
     */
    signedSet(app: string, allowed: boolean, shown_ms: number): Promise<SignedSaid>;
    /**
     * `signed-missed`, on the dock's own channel: WHAT WAS APPLIED AS WHO IS SIGNED IN, NOT SENT FROM THIS BROWSER,
     * THAT THE PERSON WAS NOT TOLD OF, as the frame lists it (signed-wire.ts `missedOf`). One question, one answer:
     * nothing here asks a second time. Never rejects; refused, or no word in time: said so, AND SAID IN THE LOG
     * (`dropped`). SENT ONLY TO A FRAME WHOSE HELLO NAMES `signed-elsewhere`, once it has come up: one that names none
     * has no such record, nothing is sent to it, and nothing was missed that it knows of.
     */
    signedMissed(): Promise<SignedMissed>;
    /**
     * `signed-told`, on the dock's own channel: THE PERSON HAS BEEN SHOWN the transactions with these ids. An id that
     * is not 64 hex digits in small letters is not sent, and is said in the log. AN ID IS SENT ONCE WHILE THIS PAGE IS
     * LOADED, whatever the frame said of it or did not say: one that a call before took with it is left out (none
     * left: a yes, and nothing is sent). More than `TOLD_MAX` of them are no one call (`not-a-line`, as the frame
     * would say, and nothing is sent). Never rejects; no word in time: `no-answer`. Sent only to a frame whose hello
     * names `signed-elsewhere` (one that names none: `no-answer`, at once, nothing sent). WHAT THE FRAME DID NOT
     * TAKE IS SAID IN THE LOG (`dropped`), whatever its word.
     */
    signedTold(ids: readonly string[]): Promise<SignedSaid>;
    /**
     * "ERASE WHAT THIS BROWSER KEPT": WHETHER THE FRAME TAKES THE DOCK'S WORD FOR IT, as its hello says (it names
     * `erase-kept`). `then` is told ONCE: at once where the frame has come up, else when it does. Of a frame that has
     * not come up nothing is said. Nothing is sent.
     */
    eraseTaken(then: (taken: boolean) => void): void;
    /**
     * `erase-kept`, on the dock's own channel: THE PERSON PRESSED "Erase" ON THE QUESTION in Home's settings
     * (erase-core.ts). The frame erases what the person and their apps saved on this device, in its own storage, and
     * answers when that has ended (Supervisor host/erase-dock.ts): resolves with what it said. Never rejects.
     * SENT ONLY TO A FRAME THAT HAS COME UP AND WHOSE HELLO NAMES THE WORD: any other is answered for here, at once
     * (`not-taken`), and nothing is sent, now or when one comes up. NOTHING HERE RUNS ON A CLOCK: nothing ends the wait
     * but the frame's answer, taken only on the dock's own channel with the id the word went with; or the frame's
     * saying hello again (`frameUp`), which ends it as `interrupted`. Who is signed in is not looked at: the erasing is
     * of every account's.
     */
    eraseKept(): Promise<ErasedSaid>;
    /**
     * THE SUPERVISOR'S FRAME CAME UP, and said which questions of its own it answers (its hello's `answers`). A page's
     * request for one it did not name (`signed`, under a supervisor that has no such call yet) is answered here, at
     * once, that there is none: it is not sent, and the page does not wait for an answer nobody gives. What of the
     * dock's own waited for the hello (`signedList`, `signedSet`, `signedMissed`, `signedTold`) is sent now where it
     * is named, and answered here where it is not.
     * SAID AGAIN, the frame's document was loaded anew: an erasing that waits (`eraseKept`) was sent to the document
     * that is gone, and is ended here as `interrupted`. WHAT THAT DOES NOT MEND: the document loaded anew has none of
     * the dock's channels open, so what else the dock asks on a channel it opened before stays unanswered there.
     */
    frameUp(answers: unknown): void;
}

/**
 * One of the account's published keys (common-lib messaging, `key-rows`): `kind` 1 a plain key, 2 an extended one.
 * `kind` 0: NO KEY IS PUBLISHED for the app because the person removed it here, and the app is held from
 * publishing it again from this device until they press "Publish again" (the same request, naming the app).
 * `other`: THE ROW HOLDS A KEY THE PASSKEY ON THIS DEVICE DOES NOT MAKE (what is sealed to it cannot be opened here);
 * its removal does not hold.
 */
export type KeyRow = { app: string; kind: number; other?: true };
/** THE ACCOUNT'S OWN ROW among them (its first-contact key): no app's name, `kind` 3. Listed only with `other`. */
export const ACCOUNT_ROW = "";
export const KIND_ACCOUNT = 3;
/** THE ACCOUNT'S OLDER KEY ROOTS among them: no app's name either, `kind` 4. Listed only with `other`; it has no removal. */
export const KIND_ROOTS = 4;
const APP_NAME = appNamePattern;
/** The rows of an answer, if it is one: at most 256, each an app's name and a kind. */
const keyRowsOf = (rows: unknown): KeyRow[] | undefined =>
    Array.isArray(rows) &&
    rows.length <= 258 &&
    rows.every(
        (row) =>
            typeof row?.app === "string" &&
            (row.other === undefined || row.other === true) &&
            // (The account's own row is said only as another passkey's; an app's removed-and-held row never is.)
            (row.app === ACCOUNT_ROW ? (row.kind === KIND_ACCOUNT || row.kind === KIND_ROOTS) && row.other === true : APP_NAME.test(row.app) && (row.kind === 1 || row.kind === 2 || (row.kind === 0 && row.other === undefined))),
    )
        ? (rows as KeyRow[]).map((row) => ({ app: row.app, kind: row.kind, ...(row.other === true ? { other: true as const } : {}) }))
        : undefined;

/** How long the dock waits for a removal the person pressed: the vault's frame, the chain's row, a transaction and its block. */
export const ROOTS_WAIT_MS = 60_000;

/** How long the dock waits for an answer to a question of its own. */
export const ASK_WAIT_MS = 20_000;
/** What the supervisor answers about its list of outside hosts: its lines for the app, or why not in its word. */
export type OutsideAnswer = { ok: true; lines: unknown } | { ok: false; why: string };

/**
 * Who a `state` of the supervisor's says its host runs as ("": nobody); undefined: it says nothing of that. The one
 * state that names nobody without meaning it is the frame's "the host could not start" (Supervisor host/frame.ts
 * `couldNotStart`): a failure, not a sign-out.
 */
export const userOfState = (payload: unknown): string | undefined => {
    const state = (payload as { kind?: unknown; state?: { user?: unknown; status?: unknown; reason?: unknown } } | null)?.state;
    if ((payload as { kind?: unknown } | null)?.kind !== "state" || !state || typeof state.user !== "string") return undefined;
    if (state.user === "" && state.status === "stale" && typeof state.reason === "string" && state.reason.startsWith("the host could not start")) return undefined;
    return state.user;
};

export const carrier = (deps: {
    peerChain?(chain: string): void;
    peerLive?(event: Record<string, unknown>): void;
    peerLiveAccess?(app: string, account: string): Promise<import("./peer-privacy").Access>;
    peerAccess?(app: string, account: string): Promise<import("./peer-privacy").Access>;
    peerNotice?(app: string, account: string, kind: "message" | "read" | "online" | "away" | "hidden"): void;
    deviceSync?(report: DeviceReport): void;
    /** To the supervisor's frame. */
    post(message: object): void;
    /** To a page's window, at its app's origin. `transfer`: what of the message is handed over, not copied (a live answer's bytes). */
    tell(page: PageId, message: object, transfer?: Transferable[]): void;
    /** Who the dock is signed in as. */
    who(): string | null;
    /**
     * Who the PAGE of `app` is told is signed in, where that is not `who` (a role in use: an ordinary app the role
     * account, never the person; an auth service of the stack as roles-core.ts `shownAccount` says). A promise: the
     * page is answered when it is known.
     */
    shownTo?(app: string): string | null | Promise<string | null>;
    /** Whether `account` is one a page is told in place of the person (an account of the role stack in use). */
    onStack?(account: string): boolean;
    /** The supervisor asks for `asked.app`'s approval page to be put on top. */
    present(asked: Asked): void;
    /** That request is decided: its page comes down. */
    dismiss(app: string, request: string): void;
    /**
     * Whether the dock speaks for A PAGE of `app`: an app the account has installed, or one of the dock's own (main.ts
     * `mayShow`: the same rule a frame is made by). For any other page nothing is answered and nothing is carried.
     */
    serves(app: string): boolean;
    /**
     * Whether THE DOCK ITSELF may ask `app`'s plugin a question of its own (`ask`): an app this network's store lists,
     * installed or not (the account's fuel and balance are read of the apps that own them; the store is asked what it
     * lists). Wider than `serves`, and no page can reach it: these channels are the dock's own (`dock/<app>`).
     */
    asks(app: string): boolean;
    /** Whether the dock carries for no page now: this device's supervisor is not entered as the dock's account (main.ts `apart`). */
    parted(): boolean;
    /**
     * The supervisor's frame says who the dock is entered as ON THIS DEVICE ("": nobody), each time it says so. Where
     * that is not the dock's account the page whose channel said it is not told, and the dock puts it right.
     */
    device(user: string): void;
    /**
     * THE STATE OF THE HOST, AS THE SUPERVISOR SAYS IT on the dock's own channel to `app`'s plugin, each time it says
     * one: "starting", "live", or (the host's connection to the network is lost, or the node is not live) "stale" or
     * "not live"; with the host's own number (`session`) where the state names one. Its own word; nothing here
     * concludes it from anything else.
     */
    hostState?(app: string, status: string, session: number | undefined): void;
    /**
     * The supervisor says that the account's keys which were due to be published with a transaction made here WERE
     * NOT, and why (its own short word); "": they ride one now. The dock says it to the person.
     */
    unpublished(why: string): void;
    /**
     * The supervisor says that THIS DEVICE COULD NOT SIGN FOR THE ACCOUNT in a call of `app`'s page (`why`: its vault
     * is "locked", or keeps "no-key" the network takes), after it answered that call; or (`why` "") that it signed a
     * transaction made in that page. `enter`: a request of the vault's frame, in the form of one. The dock leads the
     * person to their passkey (key-round.ts). No page is told.
     */
    keyNeeded?(said: { why: "locked" | "no-key" | ""; app: string; enter?: string }): void;
    /** Something the supervisor's frame said was not taken, and why, in words: for the log. Nothing of it is shown. */
    dropped?(why: string): void;
}): Carrier => {
    /** The channel as the supervisor's frame knows it → the page it was opened by and the page's own name for it. */
    const channels = new Map<string, { page: PageId; app: string; own: string; terminal: boolean }>();
    /**
     * A REQUEST OF A PAGE THE DOCK SPEAKS FOR THAT IT DOES NOT CARRY NOW IS ANSWERED, where it is one that waits for
     * an answer: the page is told at once that there is none, in that answer's own shape, and does not wait for
     * nothing. It is told NOTHING ELSE: not who is signed in (`session`: "cannot be said"; `accounts`: none), and
     * nothing reaches the supervisor. (A page the dock does NOT speak for is told nothing at all: `serves`.)
     */
    const notCarried = (page: PageId, m: { channel?: unknown; action?: unknown; id?: unknown }) => {
        if (typeof m.id !== "number" || typeof m.channel !== "string") return;
        const [id, message] = [m.id, NOT_CARRIED];
        const payload =
            m.action === "call" || m.action === "schema"
                ? { kind: "reply", id, ok: false, source: "host", code: "unavailable", message }
                : m.action === "seal" || m.action === "unseal"
                  ? { kind: "seal", id, ok: false, code: "unavailable", message }
                  : m.action === "live"
                    ? { kind: "live-end", id, message }
                  : m.action === SIGNED
                    ? { kind: "signed", id, ok: false, code: "unavailable", message }
                  : m.action === "network-name"
                    ? { kind: "network-name", id, ok: false, message }
                    : m.action === "session"
                      ? { kind: "session", id, unavailable: true }
                      : m.action === "accounts"
                        ? { kind: "accounts", id, accounts: [] }
                        : undefined;
        if (payload) deps.tell(page, { type: MESSAGE, channel: m.channel, payload });
    };
    /** The dock's own answer to a send in a role, by the asking page's channel, until the refusal it stands for comes (`roleAnswer`). */
    const roleAnswers = new Map<string, { result: "proposed" | "sent" } | { refused: string }>();
    const closeAll = (page: PageId) => {
        for (const [channel, of] of [...channels])
            if (of.page === page) {
                channels.delete(channel);
                deps.post({ type: REQUEST, channel, action: "close" });
                backgroundOver(channel);
                signedOver(channel);
            }
    };
    /** The dock's own channel to the supervisor (no app's): for the one thing the dock asks for itself. */
    const OWN = "dock";
    let named: ((name: string | undefined) => void) | undefined;
    let naming: Promise<string | undefined> | undefined;
    let ownOpen = false;
    const own = () => {
        if (!ownOpen) deps.post({ type: REQUEST, channel: OWN, action: "open" });
        ownOpen = true;
    };
    /**
     * THE WAIT FOR WHO THE DOCK IS ENTERED AS ON THIS DEVICE (`askDevice`), no longer than the dock's other questions
     * wait. A frame that says nothing in that time is taken to say NOBODY: a dock left without the word shows neither
     * its apps nor the way to put it right. Whatever the frame says of WHO meanwhile ends the wait (`deviceSaid`: an
     * account, or nobody; its own answer, or its host's state), and what it says later is told as ever: an account
     * named after the wait puts the dock right. "I CANNOT SAY" SAYS NOTHING OF WHO: it neither ends the wait nor
     * starts it anew, so a frame that cannot say and whose host never says anything is nobody when the time that
     * began with the question is over, and not before.
     */
    let deviceWait: ReturnType<typeof setTimeout> | undefined;
    const deviceSaid = (user: string) => {
        clearTimeout(deviceWait);
        deviceWait = undefined;
        deps.device(user);
    };
    // ---- BACKGROUND TRANSACTIONS (`Carrier.backgroundHeard` says the rule) ----
    type BackgroundEvent = BackgroundAsked | BackgroundOver | BackgroundActed;
    const backgroundTold = new Set<(event: BackgroundEvent) => void>();
    const tellBackground = (event: BackgroundEvent) => {
        for (const hear of [...backgroundTold]) hear(event);
    };
    /** The questions that are up, by their host's number and their own: the page's channel each came on. */
    const backgroundUp = new Map<string, { channel: string; session: number; ask: number }>();
    const upKey = (of: { session: number; ask: number }) => `${of.session} ${of.ask}`;
    /** The questions that came on `channel` are over, and whoever hears is told: all of them, or all but those of the host `but`. */
    const backgroundOver = (channel: string, but?: number) => {
        for (const [key, up] of [...backgroundUp]) {
            if (up.channel !== channel || up.session === but) continue;
            backgroundUp.delete(key);
            tellBackground({ kind: "dock-background-over", session: up.session, ask: up.ask });
        }
    };
    /** What the dock sent the frame of an answer or a switch and waits to hear of, by id; and the one live list. */
    const backgroundWaits = new Map<number, { channel: string; took?: string; resolve(said: BackgroundSaid): void; timer: ReturnType<typeof setTimeout> }>();
    let listing: { id: number; onSaid(said: { ok: true; apps: BackgroundRow[] } | { ok: false; why: BackgroundWhy }): void } | undefined;
    /** The ids of the dock's answers on A PAGE'S channel: under zero, where no id of the page's own library is (it counts up from one). */
    let answerId = 0;
    /** The frame's word with the id `id` on `channel`, if the dock waits for one there. False: it is not the dock's. */
    const backgroundWord = (channel: string, id: number, payload: unknown): boolean => {
        if (channel === OWN && listing?.id === id) {
            const said = payload as { ok?: unknown; apps?: unknown; why?: unknown };
            const apps = said.ok === true ? rowsOf(said.apps) : undefined;
            listing.onSaid(apps ? { ok: true, apps } : { ok: false, why: said.ok === false ? whyOf(said.why) : "no-answer" });
            return true;
        }
        const waits = backgroundWaits.get(id);
        if (!waits || waits.channel !== channel) return false;
        backgroundWaits.delete(id);
        clearTimeout(waits.timer);
        const said = saidOf(payload);
        // (An answer the frame took: that question is answered, and is up no longer.)
        if (said.ok && waits.took !== undefined) backgroundUp.delete(waits.took);
        waits.resolve(said);
        return true;
    };
    /** Sends the frame something of the dock's own that it answers `{ id, ok }`, and waits for that word (not for ever). */
    const backgroundSend = (channel: string, id: number, message: object, took?: string): Promise<BackgroundSaid> =>
        new Promise((resolve) => {
            const timer = setTimeout(() => {
                backgroundWaits.delete(id);
                resolve({ ok: false, why: "no-answer" });
            }, ASK_WAIT_MS);
            backgroundWaits.set(id, { channel, resolve, timer, ...(took === undefined ? {} : { took }) });
            deps.post({ type: REQUEST, channel, id, ...message });
        });
    /** A question, or its end, as the frame said it on `name`: taken only on the channel of a page of that same app. */
    const backgroundQuestion = (name: string, payload: unknown) => {
        const channel = channels.get(name);
        if ((payload as { kind?: unknown }).kind === "dock-background-over") {
            const over = overOf(payload);
            // (Only the channel a question came on says that it is over.)
            if (!over || backgroundUp.get(upKey(over))?.channel !== name) return;
            backgroundUp.delete(upKey(over));
            return tellBackground(over);
        }
        const asked = askedOf(payload);
        if (!asked) return deps.dropped?.("a question about background transactions that is not in its shape was dropped");
        if (!channel || channel.terminal) return deps.dropped?.(`a question about background transactions for ${asked.app} came on a channel that is no page's of an app, and was dropped`);
        if (asked.app !== channel.app) return deps.dropped?.(`a question about background transactions for ${asked.app} came on a page of ${channel.app}, and was dropped`);
        // (Said a second time: the question that is up.)
        if (backgroundUp.has(upKey(asked))) return;
        backgroundUp.set(upKey(asked), { channel: name, session: asked.session, ask: asked.ask });
        tellBackground(asked);
    };
    // ---- THE RECORD OF WHAT THIS BROWSER SENT (`Carrier.signedHeard` says the rule) ----
    type SignedEvent = SignedAsked | SignedOver | SignedElsewhere;
    const signedTold = new Set<(event: SignedEvent) => void>();
    const tellSigned = (event: SignedEvent) => {
        for (const hear of [...signedTold]) hear(event);
    };
    /** What the frame said it answers when it came up (`frameUp`); undefined: it has not come up yet. */
    let frameAnswers: readonly string[] | undefined;
    /** What of the dock's own waits for the frame's hello: each is told what it named. */
    const awaitsHello: ((answers: readonly string[]) => void)[] = [];
    /** `then` is told whether the frame's hello names `call`: at once where the frame has come up, else when it does. NOTHING OF THE DOCK'S OWN ABOUT THE RECORD IS SENT BEFORE. */
    const whenNamed = (call: string, then: (named: boolean) => void) => {
        if (frameAnswers) then(frameAnswers.includes(call));
        else awaitsHello.push((answers) => then(answers.includes(call)));
    };
    /** The questions that are up, by the frame's number and their own: the page's channel each came on, and the app it is about (the dock's own word for that channel). */
    const signedUp = new Map<string, { channel: string; session: number; ask: number; app: string }>();
    /** The questions that came on `channel` are over, and whoever hears is told. */
    const signedOver = (channel: string) => {
        for (const [key, up] of [...signedUp]) {
            if (up.channel !== channel) continue;
            signedUp.delete(key);
            tellSigned({ kind: "dock-signed-over", session: up.session, ask: up.ask });
        }
    };
    /** What the dock sent the frame of a line (or of what the person was shown) and waits to hear of, by id; what it asked was missed; and the one live list. */
    const signedWaits = new Map<number, { channel: string; took?: string; resolve(said: SignedSaid): void; timer: ReturnType<typeof setTimeout> }>();
    const missedWaits = new Map<number, { resolve(said: SignedMissed): void; timer: ReturnType<typeof setTimeout> }>();
    /** The ids of the transactions the frame was told the person was shown, since this page was loaded: none is said a second time. */
    const toldOnce = new Set<string>();
    let signedListing: { id: number; onSaid(said: { ok: true; apps: SignedLine[] } | { ok: false; why: SignedWhy }): void } | undefined;
    /** The frame's word with the id `id` on `channel`, if the dock waits for one there. False: it is not the dock's. */
    const signedWord = (channel: string, id: number, payload: unknown): boolean => {
        if (channel === OWN && signedListing?.id === id) {
            const said = payload as { ok?: unknown; apps?: unknown; why?: unknown };
            const apps = said.ok === true ? linesOf(said.apps) : undefined;
            signedListing.onSaid(apps ? { ok: true, apps } : { ok: false, why: said.ok === false ? signedWhyOf(said.why) : "no-answer" });
            return true;
        }
        const missed = channel === OWN ? missedWaits.get(id) : undefined;
        if (missed) {
            missedWaits.delete(id);
            clearTimeout(missed.timer);
            missed.resolve(missedOf(payload));
            return true;
        }
        const waits = signedWaits.get(id);
        if (!waits || waits.channel !== channel) return false;
        signedWaits.delete(id);
        clearTimeout(waits.timer);
        const said = signedSaidOf(payload);
        // (A line the frame wrote: that question is answered, and is up no longer.)
        if (said.ok && waits.took !== undefined) signedUp.delete(waits.took);
        waits.resolve(said);
        return true;
    };
    /** Sends the frame something of the dock's about the record that it answers `{ id, ok }`, and waits for that word (not for ever). */
    const signedPost = (channel: string, id: number, message: object, took?: string): Promise<SignedSaid> =>
        new Promise((resolve) => {
            const timer = setTimeout(() => {
                signedWaits.delete(id);
                resolve({ ok: false, why: "no-answer" });
            }, ASK_WAIT_MS);
            signedWaits.set(id, { channel, resolve, timer, ...(took === undefined ? {} : { took }) });
            deps.post({ type: REQUEST, channel, id, ...message });
        });
    /** A line of the dock's, sent so. (Leave is given with the question the person answered: the same app, and how long it was in view. Taken back, it needs none.) */
    const signedSend = (channel: string, id: number, app: string, allowed: boolean, shown_ms: number, took?: string): Promise<SignedSaid> =>
        signedPost(channel, id, allowed ? { action: "signed-allow", app, asked: { app, shown_ms } } : { action: "signed-deny", app }, took);
    /** What the dock did not get of what the person was not told of, said in the log: nothing is shown of it. */
    const missedNot = (said: SignedMissed): SignedMissed => {
        if (!said.ok) deps.dropped?.(`what was applied as the account, not sent from this browser, that the person was not told of could not be asked (${said.why}): nothing of it is shown`);
        return said;
    };
    /** The question, or its end, as the frame said it on `name`: taken only on the channel of a page of that same app. */
    const signedQuestion = (name: string, payload: unknown) => {
        const channel = channels.get(name);
        if ((payload as { kind?: unknown }).kind === "dock-signed-over") {
            const over = signedOverOf(payload);
            // (Only the channel a question came on says that it is over.)
            if (!over || signedUp.get(upKey(over))?.channel !== name) return;
            signedUp.delete(upKey(over));
            return tellSigned(over);
        }
        const asked = signedAskedOf(payload);
        if (!asked) return deps.dropped?.("a question about reading the record of what was sent that is not in its shape was dropped");
        if (!channel || channel.terminal) return deps.dropped?.(`a question about reading the record of what was sent, for ${asked.app}, came on a channel that is no page's of an app, and was dropped`);
        if (asked.app !== channel.app) return deps.dropped?.(`a question about reading the record of what was sent, for ${asked.app}, came on a page of ${channel.app}, and was dropped`);
        // (Said a second time: the question that is up.)
        if (signedUp.has(upKey(asked))) return;
        signedUp.set(upKey(asked), { channel: name, session: asked.session, ask: asked.ask, app: channel.app });
        tellSigned(asked);
    };
    // ---- THE WORD THAT ERASES WHAT THIS BROWSER KEPT (`Carrier.eraseKept` says the rule) ----
    /** Each word the frame was sent and has not answered, by its id: the way to say what it answered. No time is set for any. */
    const eraseWaits = new Map<number, (said: ErasedSaid) => void>();
    /** The frame's word with the id `id` on the dock's own channel, if an erasing waits for it. False: it is not that. */
    const erasedWord = (id: number, payload: unknown): boolean => {
        const said = eraseWaits.get(id);
        if (!said) return false;
        eraseWaits.delete(id);
        said(erasedOf(payload));
        return true;
    };
    /** The dock's own channels to apps' plugins: `dock/<app>` → what waits on it and who listens. */
    type Own = {
        app: string;
        waiting: Map<number, { packed: boolean; resolve(value: unknown): void; reject(why: Error): void; timer: ReturnType<typeof setTimeout> }>;
        /** The live queries open on it, by the id each was asked with (the ids of `ask`: one sequence). */
        lives: Map<number, { onItem(item: LiveItem): void; onEnd(reason?: string): void }>;
        session: number | undefined;
        /** The session the channel's host last said, 0 ("starting": on no host yet) included; undefined: it has said none. */
        said: number | undefined;
    };
    const asks = new Map<string, Own>();
    const listeners = new Map<string, Map<string, Set<(block: number | undefined, record: unknown) => void>>>();
    let askId = 0;
    /** The dock's channel to `app`'s plugin, opened if it is not: as that app's view (the dock's own plugin: as the dock's page, which it is). */
    const ownChannel = (app: string): { channel: string; of: Own } => {
        const channel = `dock/${app}`;
        let of = asks.get(channel);
        if (!of) {
            asks.set(channel, (of = { app, waiting: new Map(), lives: new Map(), session: undefined, said: undefined }));
            // (The dock's own plugin: this page IS that app's page, by its origin. A channel that named `home` as a
            // view would be the dock speaking for an app, and the dock has no app's page to speak for there.)
            deps.post({ type: REQUEST, channel, action: "open", ...(app === DOCK ? { packed: true } : { view: app }) });
        }
        return { channel, of };
    };
    /**
     * A call of `app`'s plugin on the dock's channel to it. `pressed`: A PRESS OF THE PERSON IS BEHIND IT (`intent`),
     * said to the supervisor as `intent: true`; without the word the call only reads there (`ask`). The word is
     * posted HERE and nowhere else.
     */
    const asked = (app: string, method: string, args: object | undefined, pressed: boolean, packed?: Uint8Array): Promise<unknown> =>
        new Promise((resolve, reject) => {
            if (!APP.test(app) || !deps.who() || !deps.asks(app)) return reject(new Error("not asked"));
            const { channel, of } = ownChannel(app);
            const id = ++askId;
            const mine = of;
            const timer = setTimeout(() => {
                mine.waiting.delete(id);
                reject(new Error("no answer"));
            }, ASK_WAIT_MS);
            of.waiting.set(id, { resolve, reject, timer, packed: !!packed });
            deps.post({ type: REQUEST, channel, action: "call", id, method, args: packed ?? JSON.stringify(args ?? {}), ...(pressed ? { intent: true } : {}) });
        });
    /** Every live query open on a channel of the dock's own is over: each is told once, and none is open any more. */
    const endLives = (of: Own, why: string) => {
        const ended = [...of.lives.values()];
        of.lives.clear();
        for (const query of ended) query.onEnd(why);
    };
    const endAsks = (of: { waiting: Map<number, { reject(why: Error): void; timer: ReturnType<typeof setTimeout> }> }, why: string) => {
        for (const w of of.waiting.values()) {
            clearTimeout(w.timer);
            w.reject(new Error(why));
        }
        of.waiting.clear();
    };
    /** What the dock asked of the supervisor's list of outside hosts, by id (the ids of `ask`: one sequence, so that none meets a call's on the same channel). */
    const outsideWaits = new Map<number, { channel: string; resolve(answer: OutsideAnswer): void; timer: ReturnType<typeof setTimeout> }>();
    const sealing = new Map<number, { resolve(data: string | Uint8Array): void; reject(why: Error): void; timer: ReturnType<typeof setTimeout> }>();
    const sendSeal = <T extends string | Uint8Array>(action: "seal" | "unseal", name: string, data: T, as: string): Promise<T> =>
        new Promise((resolve, reject) => {
            own();
            const id = ++sealId;
            const timer = setTimeout(() => {
                sealing.delete(id);
                reject(new SealError("unavailable", "no answer"));
            }, ASK_WAIT_MS * 2);
            sealing.set(id, {
                resolve(answer) {
                    if (typeof answer !== typeof data) return reject(new SealError("unavailable", "unexpected format"));
                    resolve(answer as T);
                },
                reject, timer,
            });
            deps.post({ type: REQUEST, channel: OWN, action, id, name, data, as });
        });
    let sealId = 100;
    let peerChain = "",
        peerUser = "";
    const peerReads = new Map<number, (data?: Uint8Array) => void>();
    const control = (user: string, command: object) => {
        if (!peerChain || user !== peerUser || deps.who() !== user) return false;
        deps.post({ type: REQUEST, channel: OWN, action: "peer-control", command: { ...command, user, chain: peerChain } });
        return true;
    };
    const hearControl = (input: unknown) => {
        if (!input || typeof input !== "object") return;
        const m = input as Record<string, unknown>;
        if (!m.user || m.user !== deps.who() || typeof m.user !== "string" || typeof m.chain !== "string" || !m.chain) return;
        const user = m.user,
            chain = m.chain;
        if (m.op === "chain") {
            for (const end of peerReads.values()) end();
            peerChain = chain;
            peerUser = user;
            deps.peerChain?.(chain);
            return;
        }
        if (peerChain !== chain || user !== peerUser) return;
        if (m.op === "result" && typeof m.id === "number") {
            peerReads.get(m.id)?.(m.data instanceof Uint8Array && m.data.length <= 1048576 ? m.data : undefined);
            return;
        }
        if (typeof m.app !== "string" || !deps.serves(m.app)) return;
        if (m.op === "live-result" || m.op === "live-event" || m.op === "ring" || m.op === "ring-end") {
            deps.peerLive?.(m);
            return;
        }
        if (typeof m.account !== "string") return;
        const app = m.app,
            account = m.account;
        if (m.op === "access" && typeof m.id === "number") {
            const answer = (value?: import("./peer-privacy").Access) => {
                if (peerChain === chain) control(user, { op: "answer", id: m.id, value: deps.serves(app) ? value : undefined });
            };
            const check = m.live === true ? deps.peerLiveAccess : deps.peerAccess;
            if (!check) return answer();
            void check(app, account).then(answer, () => answer());
        } else if (
            m.op === "notice" &&
            (m.kind === "message" || m.kind === "read" || m.kind === "online" || m.kind === "away" || m.kind === "hidden")
        ) {
            deps.peerNotice?.(app, account, m.kind);
        }
    };
    const ticketing = new Map<number, { resolve(given: { ticket: string; socket: string }): void; reject(why: Error): void; timer: ReturnType<typeof setTimeout> }>();
    const rowing = new Map<number, { resolve(rows: KeyRow[]): void; reject(why: Error): void; timer: ReturnType<typeof setTimeout> }>();
    /**
     * WHO A HOST OF AN APP'S CHANNEL RUNS FOR, from the account its state names. In a role the supervisor's frame
     * tells an app's plugin the ROLE account (Supervisor host/acting.ts), and that is the account the dock itself told
     * the page (`shownTo`): such a host runs for the person the dock is signed in as, and is not "another account".
     */
    const entered = (told: string | undefined): string | undefined => {
        const person = deps.who();
        return told !== undefined && person && told !== person && deps.onStack?.(told) ? person : told;
    };
    /** The dock's requests for a send in a role that wait for the frame's answer (`roles`). */
    const roling = new Map<number, { resolve(value: unknown): void; reject(why: Error): void; timer: ReturnType<typeof setTimeout> }>();
    return {
        roles(action, as, payload) {
            return new Promise((resolve, reject) => {
                own();
                const id = ++sealId;
                // (A person may be asked on a page before the answer comes: long.)
                const timer = setTimeout(() => {
                    roling.delete(id);
                    reject(new Error("no answer"));
                }, ROLES_WAIT_MS);
                roling.set(id, { resolve, reject, timer });
                deps.post({ type: REQUEST, channel: OWN, action, id, as, ...payload });
            });
        },
        keyRows(as, remove, press, marked) {
            return new Promise((resolve, reject) => {
                own();
                const id = ++sealId;
                // (A removal is a press and an app: one without the other only reads.)
                const removing = press === true && typeof remove === "string";
                const timer = setTimeout(
                    () => {
                        rowing.delete(id);
                        reject(new Error("no answer"));
                    },
                    removing ? ROOTS_WAIT_MS : ASK_WAIT_MS,
                );
                rowing.set(id, { resolve, reject, timer });
                deps.post({ type: REQUEST, channel: OWN, action: "key-rows", id, as, ...(removing ? { remove } : {}), press: removing, ...(marked === true && !removing ? { marked: true } : {}) });
            });
        },
        backgroundPeers(user, apps) {
            control(user, { op: "apps", apps: apps.filter((a) => deps.serves(a)).slice(0, 64) });
        },
        peerLive(user, command) {
            return (command.op === "live" || command.op === "decline") && deps.serves(command.app) && control(user,command);
        },
        peerFlush(user, app) {
            if (deps.serves(app)) control(user, { op: "flush", app });
        },
        peerStatus(user, app, account) {
            if (deps.serves(app)) control(user, { op: "status", app, account });
        },
        peerFetch(user, app, account, cid) {
            if (!deps.serves(app) || peerReads.size >= 16 || cid.length !== 36) return Promise.resolve(undefined);
            return new Promise((resolve) => {
                const id = ++sealId;
                const timer = setTimeout(() => finish(), 19500);
                const finish = (data?: Uint8Array) => {
                    clearTimeout(timer);
                    peerReads.delete(id);
                    resolve(deps.who() === user && deps.serves(app) ? data : undefined);
                };
                peerReads.set(id, finish);
                if (!control(user, { op: "fetch", id, app, account, cid })) finish();
            });
        },
        ticket(as, provider) {
            return new Promise((resolve, reject) => {
                own();
                const id = ++sealId;
                const timer = setTimeout(() => {
                    ticketing.delete(id);
                    reject(new Error("no answer"));
                }, ASK_WAIT_MS);
                ticketing.set(id, { resolve, reject, timer });
                deps.post({ type: REQUEST, channel: OWN, action: "intro-ticket", id, as, ...(provider === undefined ? {} : { provider }) });
            });
        },
        seal: sendSeal,
        sealBytes: sendSeal,
        backgroundHeard(onEvent) {
            backgroundTold.add(onEvent);
            return () => void backgroundTold.delete(onEvent);
        },
        backgroundAnswer(of, answer, shown_ms) {
            const up = backgroundUp.get(upKey(of));
            // (Never asked, over, or its page is gone (a question goes with its channel): there is no channel to answer on, and the frame would say the same.)
            if (!up) return Promise.resolve({ ok: false, why: "not-a-page" });
            return backgroundSend(up.channel, --answerId, { action: "background-answer", ask: up.ask, answer, shown_ms }, upKey(up));
        },
        backgroundList(onSaid) {
            // (Nobody signed in on this device as the dock's account: the frame's list would be nobody's, or another's. Said once this call has returned.)
            if (!deps.who() || deps.parted()) {
                let stopped = false;
                void Promise.resolve().then(() => void (stopped || onSaid({ ok: false, why: "not-signed-in" })));
                return () => void (stopped = true);
            }
            own();
            const id = ++askId;
            listing = { id, onSaid };
            deps.post({ type: REQUEST, channel: OWN, action: "background-list", id, live: true });
            return () => {
                // (Ended already by another list: the frame let go of this one then.)
                if (listing?.id !== id) return;
                listing = undefined;
                deps.post({ type: REQUEST, channel: OWN, action: "background-unwatch", id });
            };
        },
        backgroundSet(app, on) {
            if (!deps.who() || deps.parted()) return Promise.resolve({ ok: false, why: "not-signed-in" });
            own();
            return backgroundSend(OWN, ++askId, { action: "background-set", app, on });
        },
        signedHeard(onEvent) {
            signedTold.add(onEvent);
            return () => void signedTold.delete(onEvent);
        },
        signedAnswer(of, answer, shown_ms) {
            const up = signedUp.get(upKey(of));
            // (Never asked, over, or its page is gone (a question goes with its channel): there is no channel to answer on.)
            if (!up) return Promise.resolve({ ok: false, why: "not-a-page" });
            // (The line's app is the dock's own word for the channel the question came on. An id under zero: no id of the page's own library is there.)
            return signedSend(up.channel, --answerId, up.app, answer === "allow", shown_ms, upKey(up));
        },
        signedList(onSaid) {
            let stopped = false;
            // (Nobody signed in on this device as the dock's account: the frame's list would be nobody's, or another's. Said once this call has returned.)
            if (!deps.who() || deps.parted()) {
                void Promise.resolve().then(() => void (stopped || onSaid({ ok: false, why: "not-signed-in" })));
                return () => void (stopped = true);
            }
            /** The id the list was asked with, once it was. */
            let id: number | undefined;
            whenNamed(SIGNED, (named) => {
                // (A FRAME THAT NAMES NO `signed` KEEPS NO LINES: nothing is sent to it, and the list is of no app. Said once this call has returned.)
                if (!named) return void Promise.resolve().then(() => void (stopped || onSaid({ ok: true, apps: [] })));
                if (stopped) return;
                own();
                id = ++askId;
                signedListing = { id, onSaid };
                deps.post({ type: REQUEST, channel: OWN, action: "signed-list", id, live: true });
            });
            return () => {
                stopped = true;
                // (Never asked for: there is nothing to let go of. Ended already by another list: the frame let go of this one then.)
                if (id === undefined || signedListing?.id !== id) return;
                signedListing = undefined;
                deps.post({ type: REQUEST, channel: OWN, action: "signed-unwatch", id });
            };
        },
        signedSet(app, allowed, shown_ms) {
            if (!deps.who() || deps.parted()) return Promise.resolve({ ok: false, why: "not-signed-in" });
            return new Promise((resolve) =>
                whenNamed(SIGNED, (named) => {
                    // (A frame that names no `signed` has no line of any app: what it would say of an app with none.)
                    if (!named) return resolve({ ok: false, why: "not-asked" });
                    own();
                    void signedSend(OWN, ++askId, app, allowed, shown_ms).then(resolve);
                }),
            );
        },
        signedMissed() {
            // (Nobody signed in on this device as the dock's account: what the frame listed would be nobody's, or another's.)
            if (!deps.who() || deps.parted()) return Promise.resolve(missedNot({ ok: false, why: "not-signed-in" }));
            return new Promise<SignedMissed>((resolve) =>
                whenNamed(SIGNED_ELSEWHERE, (named) => {
                    // (A frame that names no `signed-elsewhere` has no such record: nothing was missed that it knows of.)
                    if (!named) return resolve({ ok: true, missed: [], more: false });
                    own();
                    const id = ++askId;
                    const timer = setTimeout(() => {
                        missedWaits.delete(id);
                        resolve({ ok: false, why: "no-answer" });
                    }, ASK_WAIT_MS);
                    missedWaits.set(id, { resolve, timer });
                    deps.post({ type: REQUEST, channel: OWN, action: "signed-missed", id });
                }),
            ).then(missedNot);
        },
        signedTold(ids) {
            /** The frame was not told of `count` of them, or did not say it was: said in the log. */
            const not = (count: number, said: SignedSaid): SignedSaid => {
                if (!said.ok) deps.dropped?.(`the frame did not take that the person was shown ${count} of the transactions applied as the account, not sent from this browser (${said.why}): it is not said again`);
                return said;
            };
            if (!deps.who() || deps.parted()) return Promise.resolve(not(ids.length, { ok: false, why: "not-signed-in" }));
            // (WHAT IS NO ID AS THE FRAME TAKES ONE IS NOT SENT, and is said in the log; the others are.)
            const hex = ids.filter((id) => isSentId(id));
            if (hex.length < ids.length) deps.dropped?.(`${ids.length - hex.length} of the ids of transactions the person was shown are not 64 hex digits in small letters, and were not sent`);
            // (AN ID IS SENT ONCE WHILE THIS PAGE IS LOADED: what a call before took with it is not said again, whatever came of that call.)
            const sent = hex.filter((id) => !toldOnce.has(id));
            if (sent.length > TOLD_MAX) return Promise.resolve(not(sent.length, { ok: false, why: "not-a-line" }));
            if (!sent.length) return Promise.resolve({ ok: true });
            for (const id of sent) toldOnce.add(id);
            return new Promise<SignedSaid>((resolve) =>
                whenNamed(SIGNED_ELSEWHERE, (named) => {
                    if (!named) return resolve({ ok: false, why: "no-answer" });
                    own();
                    void signedPost(OWN, ++askId, { action: "signed-told", ids: sent }).then(resolve);
                }),
            ).then((said) => not(sent.length, said));
        },
        eraseTaken(then) {
            whenNamed(ERASE_KEPT, then);
        },
        eraseKept() {
            // (A frame that has not come up, or whose hello does not name the word: answered for at once. Nothing is
            // sent, and nothing is kept to send when one comes up: an erasing happens at the press or not at all.)
            if (!frameAnswers?.includes(ERASE_KEPT)) return Promise.resolve({ ok: false, why: "not-taken" });
            return new Promise((said) => {
                own();
                const id = ++askId;
                eraseWaits.set(id, said);
                deps.post({ type: REQUEST, channel: OWN, action: ERASE_KEPT, id });
            });
        },
        frameUp(answers) {
            // (AN ERASING THAT WAITS when the frame says hello was sent to a document that is gone: this hello is of
            // one loaded anew, which was asked nothing. Ended here, and what that document erased is not known. None
            // waits at the first hello: before it the word is not sent.)
            for (const [id, said] of [...eraseWaits]) {
                eraseWaits.delete(id);
                said({ ok: false, why: "interrupted" });
            }
            const names = (frameAnswers = Array.isArray(answers) ? answers.filter((one): one is string => typeof one === "string") : []);
            for (const told of awaitsHello.splice(0)) told(names);
        },
        outside(app, action, line) {
            return new Promise((resolve) => {
                if (!APP.test(app) || !deps.who()) return resolve({ ok: false, why: "not-signed-in" });
                const channel = `dock/${app}`;
                const id = ++askId;
                const timer = setTimeout(() => {
                    outsideWaits.delete(id);
                    resolve({ ok: false, why: "no-answer" });
                }, ASK_WAIT_MS);
                outsideWaits.set(id, { channel, resolve, timer });
                const named = line ? { app, via: line.via, host: line.host } : {};
                deps.post({ type: REQUEST, channel, action, id, ...named, ...(action === "outside-add" && line ? { asked: { ...named, shown_ms: line.shown_ms ?? 0 } } : {}) });
            });
        },
        async askHome(method, args) {
            const value = await asked(DOCK, method, undefined, false, args);
            if (!(value instanceof Uint8Array)) throw new Error("missing packed reply");
            return value;
        },
        ask(app, method, args) {
            return asked(app, method, args, false);
        },
        intent(app, method, args) {
            return asked(app, method, args, true);
        },
        listen(app) {
            // (The dock's own plugin as well: its channel is the one the page's own host says its state on.)
            if (!APP.test(app) || !deps.who() || !deps.asks(app)) return;
            ownChannel(app);
        },
        live(app, query, onItem, onEnd) {
            // (Not opened: told as its end, once this call has returned, so that whoever asked holds its stop by then.)
            const refused = (why: string) => {
                let stopped = false;
                void Promise.resolve().then(() => void (stopped || onEnd(why)));
                return () => void (stopped = true);
            };
            if (!APP.test(app) || !deps.who() || !deps.asks(app)) return refused("not asked");
            // (Its bytes as they are; what is not bytes, or is more than a query may be, is not sent: as for a page's.)
            if (!isBytes(query, LIVE_QUERY_MAX_BYTES)) return refused(`a live query is bytes, at most ${LIVE_QUERY_MAX_BYTES} of them`);
            const { channel, of } = ownChannel(app);
            const id = ++askId;
            of.lives.set(id, { onItem, onEnd });
            deps.post({ type: REQUEST, channel, action: "live", id, query });
            return () => {
                // (Over already: nothing to stop. On a channel the dock has closed: the supervisor let go of it there.)
                if (!of.lives.delete(id)) return;
                if (asks.get(channel) === of) deps.post({ type: REQUEST, channel, action: "live-stop", id });
            };
        },
        on(app, event, handler) {
            let of = listeners.get(app);
            if (!of) listeners.set(app, (of = new Map()));
            let set = of.get(event);
            if (!set) of.set(event, (set = new Set()));
            set.add(handler);
        },
        forgetOwn() {
            const closed = [...asks];
            for (const [channel, of] of closed) {
                endAsks(of, "the account changed");
                asks.delete(channel);
                deps.post({ type: REQUEST, channel, action: "close" });
            }
            // (Told once every channel is closed: a query opened again from its end goes on a channel opened anew.)
            for (const [, of] of closed) endLives(of, "the account changed");
        },
        networkName() {
            return (naming ??= new Promise<string | undefined>((resolve) => {
                named = resolve;
                own();
                deps.post({ type: REQUEST, channel: OWN, action: "network-name", id: 1 });
            }));
        },
        askDevice() {
            own();
            // (One wait, for the question asked last.)
            clearTimeout(deviceWait);
            deviceWait = setTimeout(() => deviceSaid(""), ASK_WAIT_MS);
            deps.post({ type: REQUEST, channel: OWN, action: "session", id: 2 });
        },
        from(page, app, data) {
            const m = data as {
                type?: unknown;
                channel?: unknown;
                action?: unknown;
                id?: unknown;
                method?: unknown;
                args?: unknown;
                packed?: unknown;
                as?: unknown;
                view?: unknown;
                apps?: unknown;
                ok?: unknown;
                json?: unknown;
            } | null;
            if (!m || m.type !== REQUEST) return false;
            const terminal = app === TERMINAL_APP;
            if (typeof m.channel !== "string" || m.channel.length > 64 || typeof m.action !== "string") return true;
            // NOTHING FOR A PAGE THE DOCK DOES NOT SPEAK FOR: not who is signed in, not a channel, not a call. (The dock
            // makes a frame only for such an app; this holds it here too, where the account's name and the calls go out.)
            if (!deps.serves(app)) return true;
            // THE DOCK CARRIES FOR NOBODY NOW (this device's supervisor is not entered as its account): a page it
            // does speak for is not left waiting. It is answered that there is no answer, and is told nothing else.
            if (deps.parted()) return (notCarried(page, m), true);
            // The dock's own answers: who is signed in here, for every app.
            if ((m.action === "session" || m.action === "accounts") && typeof m.id === "number") {
                // (WHO A PAGE IS TOLD the dock is signed in as: in a role, the role account and never the person. `shownTo`.)
                const { action, id, channel } = m;
                const answer = (user: string | null) => {
                    const payload = action === "session" ? { kind: "session", id, user, accounts: user ? [user] : [] } : { kind: "accounts", id, accounts: user ? [user] : [] };
                    deps.tell(page, { type: MESSAGE, channel, payload });
                };
                // (At once where it is known; a role stack not confirmed yet: when it is, and nothing until then.)
                const said = deps.shownTo ? deps.shownTo(app) : deps.who();
                if (said instanceof Promise) void said.then(answer);
                else answer(said);
                return true;
            }
            if (!CARRIED.has(m.action) && !(terminal && CARRIED_FOR_TERMINAL.has(m.action))) return true;
            const channel = `${app}:${page}:${m.channel}`;
            if (m.action === "open") {
                if (channels.has(channel)) return true;
                // THE APP IS THE DOCK'S WORD: the window this message came from is one the dock made for `app`. Only
                // the terminal page's frame names another (the app whose text screen the channel carries), and its
                // channels say that they are the terminal page's.
                const view = terminal && m.view !== undefined ? m.view : app;
                if (typeof view !== "string" || !APP.test(view)) return true;
                channels.set(channel, { page, app, own: m.channel, terminal });
                deps.post({ type: REQUEST, channel, action: "open", view, ...(m.packed === true && !terminal ? {packed:true} : {}), ...(terminal ? { terminal: true } : {}) });
            } else if (!channels.has(channel)) return (notCarried(page, m), true);
            else if (m.action === "view-module") {
                if (typeof m.id === "number") deps.post({ type: REQUEST, channel, action: "view-module", id: m.id });
            } else if (m.action === "views") {
                if (typeof m.id === "number" && Array.isArray(m.apps)) deps.post({ type: REQUEST, channel, action: "views", id: m.id, apps: m.apps.filter((a): a is string => typeof a === "string").slice(0, 32) });
            } else if (m.action === "host-answer") {
                if (typeof m.id === "number" && typeof m.ok === "boolean" && typeof m.json === "string") deps.post({ type: REQUEST, channel, action: "host-answer", id: m.id, ok: m.ok, json: m.json });
            } else if (m.action === "schema" || (m.action === "call" && typeof m.args !== "string")) {
                if (!Number.isSafeInteger(m.id)) return true;
                const refuse = (message:string) => deps.tell(page, {
                    type: MESSAGE,
                    channel: m.channel as string,
                    payload: {kind:"reply", id:m.id, ok:false, source:"host", code:"bad-arguments", message},
                });
                if (terminal || m.as !== undefined || (data as {beside?:unknown}).beside !== undefined)
                    return (refuse("Packed requests use the calling page’s own plugin."), true);
                if (m.action === "call" && (typeof m.method !== "string" || !isBytes(m.args, CALL_BYTES_MAX)))
                    return (refuse("Expected packed page arguments up to 8 MiB."), true);
                if (frameAnswers && !frameAnswers.includes("packed"))
                    return (refuse("Supervisor does not support packed page calls."), true);
                deps.post({type: REQUEST, channel, action:m.action, id:m.id,
                    ...(m.action==="call"?{method:m.method,args:m.args}:{})});
            } else if (m.action === "call") {
                if (typeof m.id !== "number" || typeof m.method !== "string" || typeof m.args !== "string") return true;
                // (Its byte values as they came, beside the JSON; what is not byte values is not carried, and the page is told.)
                const beside = (data as { beside?: unknown }).beside;
                if (beside !== undefined && !isBeside(beside))
                    return (
                        deps.tell(page, {
                            type: MESSAGE,
                            channel: m.channel,
                            payload: { kind: "reply", id: m.id, ok: false, source: "host", code: "bad-arguments", message: `the byte values of a call are bytes, at most ${CALL_BYTES_MAX} of them together (8 MiB)` },
                        }),
                        true
                    );
                deps.post({ type: REQUEST, channel, action: "call", id: m.id, method: m.method, args: m.args, ...(typeof m.as === "string" ? { as: m.as } : {}), ...(beside ? { beside } : {}) });
            } else if (m.action === "live") {
                // (Its bytes as they came; what is not bytes, or is more than a query may be, is not carried, and the page is told.)
                const query = (data as { query?: unknown }).query;
                if (typeof m.id !== "number") return true;
                if (!isBytes(query, LIVE_QUERY_MAX_BYTES))
                    return (
                        deps.tell(page, {
                            type: MESSAGE,
                            channel: m.channel,
                            payload: { kind: "live-end", id: m.id, message: `a live query is bytes, at most ${LIVE_QUERY_MAX_BYTES} of them` },
                        }),
                        true
                    );
                deps.post({ type: REQUEST, channel, action: "live", id: m.id, query });
            } else if (m.action === "live-stop") {
                if (typeof m.id === "number") deps.post({ type: REQUEST, channel, action: "live-stop", id: m.id });
            } else if (m.action === "network-name") {
                if (typeof m.id === "number") deps.post({ type: REQUEST, channel, action: "network-name", id: m.id });
            } else if (m.action === SIGNED) {
                // A PAGE READS THE RECORD OF WHAT THIS BROWSER SENT: carried with what the page library sends of it
                // (which account; from where, how many; one row; whether the person pressed to be asked) and nothing
                // else. WHOSE record, and whether this app may read it, is the supervisor's to say: nothing here names
                // an app. What is not such a request is not carried (the frame would not take it either).
                const r = data as { before?: unknown; limit?: unknown; at?: unknown; name?: unknown; ask?: unknown };
                const number = (value: unknown) => value === undefined || typeof value === "number";
                if (typeof m.id !== "number" || typeof m.as !== "string" || !number(r.before) || !number(r.limit) || !number(r.at) || (r.name !== undefined && typeof r.name !== "string") || (r.ask !== undefined && r.ask !== true)) return true;
                // (THE SUPERVISOR HERE HAS NO SUCH CALL, by its own hello: the page is told so at once, as it is at its own address.)
                if (frameAnswers && !frameAnswers.includes(SIGNED))
                    return (
                        deps.tell(page, {
                            type: MESSAGE,
                            channel: m.channel,
                            payload: { kind: "signed", id: m.id, ok: false, code: "unavailable", message: NO_SIGNED_CALL },
                        }),
                        true
                    );
                const given = Object.fromEntries((["before", "limit", "at", "name", "ask"] as const).flatMap((key) => (r[key] === undefined ? [] : [[key, r[key]]])));
                deps.post({ type: REQUEST, channel, action: SIGNED, id: m.id, as: m.as, ...given });
            } else if (m.action === "seal" || m.action === "unseal") {
                // (Not the terminal page's: no app's data is sealed or opened for it. The supervisor refuses it too.)
                const s = data as { name?: unknown; data?: unknown };
                if (terminal || typeof m.id !== "number" || typeof s.name !== "string" || s.name.length > 64 || (typeof s.data === "string" ? s.data.length > SEAL_HEX : !(s.data instanceof Uint8Array) || !(s.data.buffer instanceof ArrayBuffer) || s.data.length > SEAL_HEX / 2) || typeof m.as !== "string") return true;
                deps.post({ type: REQUEST, channel, action: m.action, id: m.id, name: s.name, data: s.data, as: m.as });
            } else {
                channels.delete(channel);
                deps.post({ type: REQUEST, channel, action: "close" });
                backgroundOver(channel);
                signedOver(channel);
            }
            return true;
        },
        back(data) {
            const m = data as { type?: unknown; channel?: unknown; payload?: { kind?: unknown; app?: unknown; request?: unknown } } | null;
            if (!m || m.type !== MESSAGE || typeof m.channel !== "string" || !m.payload || typeof m.payload.kind !== "string") return;
            // BACKGROUND TRANSACTIONS, for the dock alone (no page is told any of it). An app submitted one: taken on
            // whichever channel it came, its app read from the message. A question or its end: only on the channel of a
            // page of that same app (`backgroundQuestion`).
            if (m.payload.kind === "dock-background-acted") {
                const acted = actedOf(m.payload);
                return acted ? tellBackground(acted) : deps.dropped?.("a notice of a background transaction that is not in its shape was dropped");
            }
            if (m.payload.kind === "dock-background-ask" || m.payload.kind === "dock-background-over") return backgroundQuestion(m.channel, m.payload);
            // THE RECORD OF WHAT THIS BROWSER SENT, for the dock alone as well. A transaction applied as the account
            // that this browser did not send: taken on whichever channel it came, and only for who the dock is signed
            // in as (the account of a role in use is not that: the frame posts none for a role). The question whether
            // an app may read the record, or its end: only on the channel of a page of that same app (`signedQuestion`).
            if (m.payload.kind === "dock-signed-elsewhere") {
                const seen = elsewhereOf(m.payload);
                if (!seen) return deps.dropped?.("a notice of a transaction that this browser did not send, which is not in its shape, was dropped");
                if (seen.account !== deps.who()) return deps.dropped?.(`a notice of a transaction applied as ${seen.account}, who is not who Home is signed in as, was dropped`);
                return tellSigned(seen);
            }
            if (m.payload.kind === "dock-signed-ask" || m.payload.kind === "dock-signed-over") return signedQuestion(m.channel, m.payload);
            if (m.channel === OWN) {
                if (m.payload.kind === "peer-control") return hearControl((m.payload as { event?: unknown }).event);
                if (m.payload.kind === "device-sync") {
                    if (isDeviceReport(m.payload)) deps.deviceSync?.(m.payload);
                    return;
                }
                // (The frame's word on the list of background switches, or on one that was turned: `backgroundWord`. Or on the list of who may read the record, or on a line of it: `signedWord`. Or its answer to the word that erases what this browser kept: `erasedWord`.)
                const word = m.payload as { kind?: unknown; id?: unknown };
                if (word.kind === "reply" && typeof word.id === "number") return void (backgroundWord(OWN, word.id, m.payload) || signedWord(OWN, word.id, m.payload) || erasedWord(word.id, m.payload));
                const said = m.payload as { kind?: unknown; ok?: unknown; name?: unknown };
                if (said.kind === "network-name") {
                    named?.(said.ok === true && typeof said.name === "string" && said.name.trim() ? said.name.trim().slice(0, 60) : undefined);
                    named = undefined;
                }
                // WHO THE DOCK IS ENTERED AS ON THIS DEVICE: the frame's own answer to `askDevice` (read from its
                // records as it answers), and the state of the host the dock's own channel is attached to.
                // `unavailable`: THE FRAME CANNOT SAY, AND THAT IS NOTHING SAID YET. It is not "nobody": the frame
                // could not read its record (WebKit, where the key of that record is not there yet: an account that
                // has just arrived by an invite's link), and the host it starts all the same says who it runs as a
                // moment later, an account or nobody. Taken for "nobody", the dock set out on a round through the
                // sign-in page that nobody needed (gofractally/psibase#3208). The wait goes on as it was (`deviceWait`).
                const answer = m.payload as { kind?: unknown; user?: unknown; unavailable?: unknown };
                if (answer.kind === "session" && answer.unavailable !== true && (typeof answer.user === "string" || answer.user === null)) deviceSaid(answer.user ?? "");
                const runsAs = userOfState(m.payload);
                if (runsAs !== undefined) deviceSaid(runsAs);
                const given = m.payload as { kind?: unknown; id?: unknown; ok?: unknown; ticket?: unknown; socket?: unknown; message?: unknown };
                if (given.kind === "intro-ticket" && typeof given.id === "number") {
                    const waits = ticketing.get(given.id);
                    if (!waits) return;
                    ticketing.delete(given.id);
                    clearTimeout(waits.timer);
                    if (given.ok === true && typeof given.ticket === "string" && /^[0-9a-f]{32}$/.test(given.ticket) && typeof given.socket === "string" && /^wss?:\/\/[^/?#]+\/socket$/.test(given.socket)) waits.resolve({ ticket: given.ticket, socket: given.socket });
                    else waits.reject(new Error(typeof given.message === "string" ? given.message.slice(0, 200) : "no ticket"));
                    return;
                }
                const rowed = m.payload as { kind?: unknown; id?: unknown; ok?: unknown; rows?: unknown; message?: unknown };
                const roled = m.payload as { kind?: unknown; id?: unknown; ok?: unknown; value?: unknown; message?: unknown };
                if (roled.kind === "roles" && typeof roled.id === "number") {
                    const waits = roling.get(roled.id);
                    if (!waits) return;
                    roling.delete(roled.id);
                    clearTimeout(waits.timer);
                    if (roled.ok === true) waits.resolve(roled.value);
                    // (WITH ITS CODE where the frame said one: the dock acts on the code. roles-core.ts `isRefusal`)
                    else waits.reject(failureOf(roled.message, (roled as { code?: unknown }).code, "not said"));
                    return;
                }
                if (rowed.kind === "key-rows" && typeof rowed.id === "number") {
                    const waits = rowing.get(rowed.id);
                    if (!waits) return;
                    rowing.delete(rowed.id);
                    clearTimeout(waits.timer);
                    const rows = rowed.ok === true ? keyRowsOf(rowed.rows) : undefined;
                    if (rows) waits.resolve(rows);
                    else waits.reject(new Error(typeof rowed.message === "string" ? rowed.message.slice(0, 200) : "not said"));
                    return;
                }
                const sealed = m.payload as { kind?: unknown; id?: unknown; ok?: unknown; data?: unknown; code?: unknown; message?: unknown };
                if (sealed.kind === "seal" && typeof sealed.id === "number") {
                    const waits = sealing.get(sealed.id);
                    if (!waits) return;
                    sealing.delete(sealed.id);
                    clearTimeout(waits.timer);
                    if (sealed.ok === true && (typeof sealed.data === "string" || isBytes(sealed.data, CALL_BYTES_MAX))) waits.resolve(sealed.data);
                    else waits.reject(new SealError(typeof sealed.code === "string" ? sealed.code : "unavailable", typeof sealed.message === "string" ? sealed.message.slice(0, 200) : "not done"));
                }
                return;
            }
            // THE SUPERVISOR'S ANSWER ABOUT ITS LIST OF OUTSIDE HOSTS: a `reply` on a `dock/<app>` channel with an id
            // the dock asked that with. (Such a channel need not be open, and `asks` may not have it.)
            const listed = m.payload as { kind?: unknown; id?: unknown; ok?: unknown; lines?: unknown; why?: unknown };
            const waits = listed.kind === "reply" && typeof listed.id === "number" ? outsideWaits.get(listed.id) : undefined;
            if (waits) {
                if (waits.channel !== m.channel) return;
                outsideWaits.delete(listed.id as number);
                clearTimeout(waits.timer);
                return waits.resolve(listed.ok === true ? { ok: true, lines: listed.lines } : { ok: false, why: typeof listed.why === "string" ? listed.why.slice(0, 40) : "refused" });
            }
            const mine = asks.get(m.channel);
            if (mine) {
                const said = m.payload as {
                    kind?: unknown;
                    id?: unknown;
                    ok?: unknown;
                    json?: unknown;
                    packed?: unknown;
                    message?: unknown;
                    name?: unknown;
                    block?: unknown;
                    state?: { session?: unknown };
                };
                const runsAs = entered(userOfState(m.payload));
                const status = said.kind === "state" ? (said.state as { status?: unknown } | undefined)?.status : undefined;
                if (typeof status === "string") deps.hostState?.(mine.app, status, typeof said.state?.session === "number" ? said.state.session : undefined);
                // THE HOST SAYS IT IS NOT LIVE (its connection to the network is lost, the node is not live, or this
                // app's plugin could not be started): the live queries open on this channel are over, each told once
                // with the host's own reason. None is left waiting for an answer nobody will give; whoever opened one
                // opens it again (the person's "Try again", or the host saying it is live).
                if (status === "stale" || status === "not live") {
                    const reason = (said.state as { reason?: unknown } | undefined)?.reason;
                    for (const id of [...mine.lives.keys()]) deps.post({ type: REQUEST, channel: m.channel, action: "live-stop", id });
                    endLives(mine, typeof reason === "string" && reason ? reason.slice(0, 200) : "the host is not live");
                }
                if (runsAs !== undefined) {
                    deps.device(runsAs);
                    // (Another session of the host: what was asked of the last one is not answered any more.)
                    const session = typeof said.state?.session === "number" ? said.state.session : undefined;
                    if (mine.session !== undefined && session !== undefined && session !== mine.session) endAsks(mine, SESSION_ENDED);
                    if (session) mine.session = session;
                    // THE LIVE QUERIES OF THE SESSION THAT IS OVER END WITH IT (the host that answered them let go of
                    // them: Supervisor host.ts `detach`, `end`), each told once. The rule is the page library's
                    // (common-lib client-plugin.ts): a session's number changed. "Starting" (0) after a number ends
                    // them; the next host's first number after "starting" does not, so that a query opened again in
                    // between, which that next host serves, stays open.
                    if (session !== undefined) {
                        if (mine.said !== undefined && mine.said !== 0 && mine.said !== session) endLives(mine, SESSION_ENDED);
                        mine.said = session;
                    }
                } else if (said.kind === "reply" && typeof said.id === "number") {
                    const waits = mine.waiting.get(said.id);
                    if (!waits) return;
                    mine.waiting.delete(said.id);
                    clearTimeout(waits.timer);
                    try {
                        if (said.ok === true && waits.packed && isBytes(said.packed, CALL_BYTES_MAX)) waits.resolve(said.packed);
                        else if (said.ok === true && !waits.packed && typeof said.json === "string") waits.resolve(JSON.parse(said.json));
                        else waits.reject(new Error(typeof said.message === "string" ? said.message.slice(0, 200) : "refused"));
                    } catch {
                        waits.reject(new Error("the answer could not be read"));
                    }
                } else if (said.kind === "event" && typeof said.name === "string") {
                    // (`block`: the block the host says the event is of; a handler that reads because of it reads at that block or after.)
                    const block = eventBlockOf(said.block);
                    // (THE EVENT'S RECORD, as its plugin said it: the host carries it as JSON text, Supervisor host.ts `event`.)
                    let record: unknown;
                    try {
                        record = typeof said.json === "string" ? JSON.parse(said.json) : undefined;
                    } catch {
                        record = undefined;
                    }
                    listeners.get(mine.app)?.get(said.name)?.forEach((handler) => handler(block, record));
                } else if (said.kind === "live" && typeof said.id === "number") {
                    // ONE ANSWER OF A LIVE QUERY OF THE DOCK'S OWN: handed on with its bytes as they came. What is not
                    // an answer as it is carried, or is more than one may be, ends the query: whoever opened it is
                    // told in words, and the supervisor that nobody waits. (The checks are a page's query's, below.)
                    const query = mine.lives.get(said.id);
                    if (!query) return;
                    const item = m.payload as { block?: unknown; pending?: unknown; followed?: unknown; answer?: unknown };
                    if (!isLiveItem(item)) {
                        mine.lives.delete(said.id);
                        deps.post({ type: REQUEST, channel: m.channel, action: "live-stop", id: said.id });
                        return query.onEnd(NOT_A_LIVE_ITEM);
                    }
                    query.onItem({ block: item.block, pending: item.pending, followed: item.followed, answer: item.answer });
                } else if (said.kind === "live-end" && typeof said.id === "number") {
                    // (Over at the supervisor's word: its plugin ended it, or the host says why. Nothing is asked again here.)
                    const query = mine.lives.get(said.id);
                    if (!query) return;
                    mine.lives.delete(said.id);
                    query.onEnd(typeof said.message === "string" ? said.message.slice(0, 200) : undefined);
                }
                return;
            }
            const channel = channels.get(m.channel);
            if (!channel) return;
            const { kind, app, request } = m.payload;
            // (THE HOST OF THIS PAGE'S CHANNEL IS ANOTHER NOW, or none yet: the questions about background transactions
            // that the host before put on this channel are over. It is gone, and says nothing of them.)
            const hostNow = kind === "state" ? (m.payload as { state?: { session?: unknown } }).state?.session : undefined;
            if (typeof hostNow === "number") backgroundOver(m.channel, hostNow);
            // (The frame's word on the dock's own answer to a question that came on this channel: not the page's.)
            const wordId = kind === "reply" ? (m.payload as { id?: unknown }).id : undefined;
            if (typeof wordId === "number" && (backgroundWord(m.channel, wordId, m.payload) || signedWord(m.channel, wordId, m.payload))) return;
            // THE SUPERVISOR'S HOST RUNS AS SOMEBODY ELSE THAN THE DOCK SHOWS, OR AS NOBODY (the account was switched
            // or signed out in another tab and the supervisor's frame followed at once; or this device's supervisor
            // never held the account the node's session names: see the top of this file). The page is NOT told: it
            // never acts or draws as another account, or as a visitor with its own "Sign in", inside this account's
            // dock. The dock is told, and puts it right.
            const runsAs = entered(userOfState(m.payload));
            if (runsAs !== undefined) {
                const shown = deps.who();
                deps.device(runsAs);
                if (runsAs !== shown) return;
            }
            if (kind === "dock-present" || kind === "dock-dismiss") {
                // Whose page: the supervisor's word (its broker's stamp). Which request: that app's own id, in the form of one.
                if (typeof app !== "string" || !APP.test(app) || typeof request !== "string" || !ID.test(request)) return;
                // (Never for the terminal page: a screen there that needs another app's approval is told so, and the
                // person decides it in that app. The supervisor sends none on such a channel; one that came is dropped.)
                if (channel.terminal) return;
                if (kind === "dock-present") deps.present({ app, request, asker: channel.page, askerApp: channel.app, channel: m.channel });
                else deps.dismiss(app, request);
                return;
            }
            // (For the dock alone, as those two: no page is told. A word of the supervisor's own, in the form of one.)
            if (kind === "dock-unpublished") {
                const why = (m.payload as { why?: unknown }).why;
                if (!channel.terminal && typeof why === "string" && /^[a-z-]{0,48}$/.test(why)) deps.unpublished(why);
                return;
            }
            // THIS DEVICE COULD NOT SIGN FOR THE ACCOUNT in a call of this page, or (`why` "") signed a transaction made
            // in it (gofractally/psibase#2905; Supervisor ui host/host.ts `dock-key-needed`). For the dock alone, as
            // those: no page is told, whatever else the word holds. Which app's page: the channel's, the dock's own
            // word. `why` is one of the supervisor's three words or the whole is dropped; the vault's request goes on
            // only in the form of one, and only with a refusal.
            if (kind === "dock-key-needed") {
                const { why, enter } = m.payload as { why?: unknown; enter?: unknown };
                if (!channel.terminal && (why === "locked" || why === "no-key" || why === ""))
                    deps.keyNeeded?.({ why, app: channel.app, ...(why !== "" && typeof enter === "string" && ENTER_REQUEST.test(enter) ? { enter } : {}) });
                return;
            }
            // (A send in a role the dock's window answered: the refusal that follows its `undecided` is said as that answer. `roleAnswer`.)
            const role = kind === "reply" && (m.payload as { ok?: unknown }).ok !== true ? roleAnswers.get(m.channel) : undefined;
            if (role) {
                roleAnswers.delete(m.channel);
                const id = (m.payload as { id?: unknown }).id;
                return deps.tell(channel.page, { type: MESSAGE, channel: channel.own, payload: "result" in role ? { kind: "reply", id, ok: true, json: JSON.stringify(role.result) } : { kind: "reply", id, ok: false, message: role.refused.slice(0, 200) } });
            }
            if (kind === "live") {
                // ONE ANSWER OF A PAGE'S LIVE QUERY: its bytes go on as they came, handed over to the page's window.
                // What is not an answer as it is carried, or is more than one may be, ends the query: the page is
                // told in words, and the supervisor that nobody waits.
                const item = m.payload as { id?: unknown; block?: unknown; pending?: unknown; followed?: unknown; answer?: unknown };
                const id = item.id;
                if (typeof id !== "number") return;
                if (!isLiveItem(item)) {
                    deps.post({ type: REQUEST, channel: m.channel, action: "live-stop", id });
                    return deps.tell(channel.page, { type: MESSAGE, channel: channel.own, payload: { kind: "live-end", id, message: NOT_A_LIVE_ITEM } });
                }
                return deps.tell(channel.page, { type: MESSAGE, channel: channel.own, payload: { kind: "live", id, block: item.block, pending: item.pending, followed: item.followed, answer: item.answer } }, [item.answer.buffer as ArrayBuffer]);
            }
            if ((kind === "reply" || kind === "event") && (m.payload as { packed?: unknown }).packed !== undefined) {
                const {packed,id,beside} = m.payload as {packed?:unknown;id?:number;beside?:unknown};
                if (!isBytes(packed,CALL_BYTES_MAX) || beside !== undefined) {
                    if(kind==="reply") deps.tell(channel.page,{type:MESSAGE,channel:channel.own,
                        payload:{kind:"reply",id,ok:false,source:"host",code:"unavailable",message:"Invalid packed reply."}});
                    return;
                }
                // Only transfer an independently owned complete buffer. A
                // subview could expose unrelated bytes to another origin.
                const bytes=packed.byteOffset===0 && packed.byteLength===packed.buffer.byteLength && packed.buffer instanceof ArrayBuffer
                    ? packed : packed.slice();
                const payload = {...(m.payload as object),packed:bytes};
                return deps.tell(channel.page,{type:MESSAGE,channel:channel.own,payload},[bytes.buffer as ArrayBuffer]);
            }
            if (kind === "reply" && (m.payload as { beside?: unknown }).beside !== undefined) {
                // A REPLY WITH ITS RESULT'S BYTE VALUES: they go on as they came, handed over to the page's window.
                const reply = m.payload as { id?: unknown; beside?: unknown };
                if (!isBeside(reply.beside))
                    return deps.tell(channel.page, { type: MESSAGE, channel: channel.own, payload: { kind: "reply", id: reply.id, ok: false, source: "host", code: "unavailable", message: "what came with the answer is not its byte values (or is more than 8 MiB)" } });
                return deps.tell(channel.page, { type: MESSAGE, channel: channel.own, payload: m.payload }, buffersOf(reply.beside));
            }
            if (BACK.has(kind) || (channel.terminal && BACK_TO_TERMINAL.has(kind))) deps.tell(channel.page, { type: MESSAGE, channel: channel.own, payload: m.payload });
        },
        gone: closeAll,
        roleAnswer(asked, answer) {
            if (channels.has(asked.channel)) roleAnswers.set(asked.channel, answer);
        },
        undecided(asked) {
            if (channels.has(asked.channel)) deps.post({ type: REQUEST, channel: asked.channel, action: "undecided", app: asked.app, request: asked.request });
        },
    };
};

/**
 * The one frame of the supervisor's host, made in this document, and the
 * carrier on it. What arrives is taken only from that frame's window at the
 * supervisor's origin, both as the browser reports them.
 */
export const startCarrier = (origin: string, deps: Omit<Parameters<typeof carrier>[0], "post">): Carrier => {
    const element = document.createElement("iframe");
    // THE ONE FRAME OF THE SUPERVISOR'S HOST ON THIS PAGE. The page library, when the dock's own page uses it (for
    // the dock's account: who has been signed in here), finds this element by its id and speaks to this same
    // frame on a channel of its own (common-lib client-plugin.ts, `hostOnlyFrame`): it makes no second one.
    element.id = HOST_FRAME_ID;
    element.dataset.dock = "1";
    element.src = `${origin}/host.html`;
    element.hidden = true;
    element.title = "";
    let ready = false;
    const waiting: object[] = [];
    const carry = carrier({
        ...deps,
        post: (message) => {
            if (ready) element.contentWindow?.postMessage(message, origin);
            else waiting.push(message);
        },
    });
    window.addEventListener("message", (event: MessageEvent) => {
        if (event.source !== element.contentWindow || event.origin !== origin || !event.data) return;
        const data = event.data as { type?: unknown; protocol?: unknown };
        if (data.type === READY) {
            if (data.protocol !== PROTOCOL) return;
            // A LATER HELLO: the frame's document was loaded anew. The carrier is told, and ends what cannot be
            // answered any more (`frameUp`: an erasing that waits). NOTHING ELSE OF THE FIRST HELLO IS DONE AGAIN:
            // nothing waits to be sent, and what this page's library reads of the frame stays as it was.
            if (ready) return carry.frameUp((data as { answers?: unknown }).answers);
            ready = true;
            // (For the page library on this page: the frame is up, and which of its own questions it answers.)
            element.dataset.answers = JSON.stringify(Array.isArray((data as { answers?: unknown }).answers) ? (data as { answers: unknown[] }).answers : []);
            element.dataset.ready = "1";
            for (const message of waiting.splice(0)) element.contentWindow?.postMessage(message, origin);
            // (And for the pages the dock carries: a request for a call this frame did not name is not sent to it. What
            // of the dock's own waited for this hello is sent now, AFTER what was posted before it: a channel is opened
            // before anything is asked on it.)
            carry.frameUp((data as { answers?: unknown }).answers);
            return;
        }
        carry.back(event.data);
    });
    document.body.append(element);
    return carry;
};
