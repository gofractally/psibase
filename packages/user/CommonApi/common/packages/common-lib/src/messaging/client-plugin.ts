// The messages between a page and the supervisor's frame for an app's
// client plugin. A UI does not use these: it uses `clientPlugin()`
// (../client-plugin.ts). The supervisor's side is Supervisor/ui/src/host/.

export type ClientPluginStatus = "starting" | "live" | "stale" | "not live";

export interface ClientPluginState {
    status: ClientPluginStatus;
    /** Why it is "stale" or "not live", in words; "" otherwise. */
    reason: string;
    /** Who is signed in at this app; "": nobody. */
    user: string;
    /** This page's app: the service whose client plugin this is. */
    service: string;
    /** The session's number; 0 before the first. See SESSIONS. */
    session: number;
}

export type ClientPluginErrorCode =
    | "bad-arguments"
    | "no-method"
    | "timeout"
    | "session-ended"
    | "another-account"
    | "unavailable"
    /** The call had to be signed and this device could not sign as the account (its vault is locked, or keeps no key the network takes): nothing was sent. In Home the dock leads the person to their passkey; do it again afterwards. */
    | "key-needed"
    /** The call's transaction was not signed because an app is not signed in as the account in this browser: nothing was sent. Which app and which account: the reply's `notEntered` (`notEntered(error)` for a page). */
    | "not-entered"
    /** `seal` / `unseal`: the account's vault is locked in this browser (nobody is asked anything): keep the device's copy and try later. */
    | "locked"
    /** `seal` / `unseal`: not done, and trying again will not help (not this app's, account's or name's data, changed data, too much of it). */
    | "refused"
    /** `signed`: the person has not given this app leave to read the log of what they sent (Home's settings give it). */
    | "no-leave";

/**
 * ONE TRANSACTION THIS BROWSER SENT, as the supervisor's log holds it and hands it to an app the person gave leave
 * (`signed`; Supervisor ui/src/host/signed-rows.ts). What was sent is read from the transaction's own bytes; `answer`
 * is THE NODE'S WORD, not a proof, and `state` is what that word comes to. `proven` is THE SENDER'S OWN ASSURANCE,
 * checked on this device, that the block it names holds their transaction: never the proof itself, and not that the
 * block is final.
 */
export type SignedLogRow = {
    /** With `at`, what the row is known by. */
    name: string;
    /** When it was handed to be sent (ms). */
    at: number;
    /** Which of the supervisor's pushes it was: "plugin", "pre-approved", "prepared", "owner", "key-roots". */
    path: string;
    /** The app whose page it was sent for ("": not known). A page shown inside Home is its own app's, not Home's. */
    app: string;
    /** The page that showed that app, where it is another's: "home" (Home). A row noted earlier keeps the name it was noted with. */
    shell?: string;
    /** The account it is filed under. */
    account: string;
    /** The account the page was told it acts as, in a role. */
    as?: string;
    /** The origin it was posted to. */
    to: string;
    /** The transaction's id: 64 hex digits, the SHA-256 of the packed transaction ("": the bytes could not be read, and `unread` says why). */
    id: string;
    actions: { sender: string; service: string; method: string; size: number }[];
    actionCount: number;
    /** Its header: the expiration (seconds; a sequenced one's sequence), the flags, the index of the block it names, and the 16-bit pattern of its budget for proofs. */
    tapos?: { expiration: number; flags: number; refBlockIndex: number; claimBudget: number };
    claims: number;
    proofs: number;
    /** The size of what was sent, in bytes. */
    size: number;
    /** What was sent, as hex: only on the one row asked for by `at` and `name`, where the log kept it. */
    bytes?: string;
    unread?: string;
    background?: true;
    words?: string;
    answer?: {
        at: number;
        /** 0: the request failed and nothing was answered. */
        status: number;
        level?: string;
        outcome?: string;
        /** The id the node named. */
        id?: string;
        block?: { number: number; id: string };
        error?: string;
        cause?: string;
        action?: { index?: number; service?: string; method?: string };
    };
    /** "sent" (no answer recorded), "unknown" (the node said it does not know), "accepted", "in-block", "final", "not-in". */
    state: "sent" | "unknown" | "accepted" | "in-block" | "final" | "not-in";
    /** The node named another transaction than the one that was sent. */
    differs: boolean;
    /**
     * WHAT IS PROVEN TO THE SENDER: the block the transaction was proven to be in and when that was checked on this
     * device, or that the node's proof did not check, the step and why. Never the proof. `final` in it is the node's
     * word that the proven block is irreversible: it is not proven.
     */
    proven?: { is: "proven"; block: { number: number; id: string }; at: number; final?: true } | { is: "refused"; step: string; why: string; at: number };
    /** The node gave a proof and nothing was checked on this device: why, and when. It says nothing of that proof. */
    unchecked?: { why: string; at: number };
    /** The blocks of earlier proofs that are the row's proof no longer, newest first: each with when its proof had been checked. */
    withdrawn?: { number: number; id: string; at: number }[];
    /**
     * WHERE THE TRANSACTION IS NOW IS NOT KNOWN: the row had a proof of the block `was` (its id; it is in `withdrawn`),
     * and a node that was asked named another block at that height (`named`: the node's word; `at`: when). It does
     * not say that the transaction is in no block.
     */
    unplaced?: { was: string; named: { number: number; id: string }; at: number };
};

export const CLIENT_PLUGIN_REQUEST = "CLIENT_PLUGIN_REQUEST" as const;
export const CLIENT_PLUGIN_MESSAGE = "CLIENT_PLUGIN_MESSAGE" as const;

/**
 * The HOST-ONLY FRAME (`/host.html` of the supervisor's origin) to the page
 * that embeds it, once, when it can take requests: `protocol` is the
 * version of the messages in this file that it speaks. A page that hears
 * another number, or nothing, uses the legacy supervisor's frame.
 */
export const CLIENT_HOST_READY = "CLIENT_HOST_READY" as const;
export const CLIENT_HOST_PROTOCOL = 1 as const;
export const CLIENT_HOST_PAGE = "/host.html" as const;
/**
 * What a host-only frame answers BESIDES protocol 1's `open`, `call` and
 * `close`, said in its ready message (`answers`). The protocol grows by
 * adding: a frame that does not name a request is not sent it (the page
 * answers for it: "unavailable"), so a newer page works with an older
 * frame and the other way round.
 */
export const CLIENT_HOST_ANSWERS = ["session", "network-name", "accounts", "sign-out", "switch-intent", "seal", "user-preferences", "intro-ticket", "key-rows", "live", "signed"] as const;
export type ClientHostAnswer = (typeof CLIENT_HOST_ANSWERS)[number];

/**
 * LIVE QUERIES (`live`, `live-stop`; `live`, `live-end` back). The query and every answer are BYTES: a
 * `Uint8Array` in the message itself, at every hop; never text. The most a query may be, and the most one answer.
 */
export const LIVE_QUERY_MAX_BYTES = 64 * 1024;
export const LIVE_ITEM_MAX_BYTES = 8 * 1024 * 1024;

/** Whether `value` is bytes (a `Uint8Array`, of whichever window made it) of at most `most`. */
export const isBytes = (value: unknown, most: number): value is Uint8Array =>
    Object.prototype.toString.call(value) === "[object Uint8Array]" && (value as Uint8Array).byteLength <= most;

/** Whether `payload` is one answer of a live query as it is carried: a block, whether it is pending, whether it is followed, and bytes of at most `LIVE_ITEM_MAX_BYTES`. */
export const isLiveItem = (payload: any): payload is { kind: "live"; id: number; block: number; pending: boolean; followed: boolean; answer: Uint8Array } =>
    !!payload &&
    payload.kind === "live" &&
    typeof payload.id === "number" &&
    Number.isInteger(payload.block) &&
    payload.block >= 0 &&
    typeof payload.pending === "boolean" &&
    typeof payload.followed === "boolean" &&
    isBytes(payload.answer, LIVE_ITEM_MAX_BYTES);

/**
 * THE BYTE VALUES OF A CALL AND OF ITS RESULT (`beside`). A `Uint8Array` among a call's arguments, or in its result,
 * is BYTES at every hop: it travels in `beside.bytes`, a list of `Uint8Array` in the message itself, and never as
 * text or as a list of numbers. At its place the JSON (`args`, `json`) holds its MARKER: `beside.marker` (32 upper-case
 * hex digits the sender chose for this one message) and the value's number in the list (8 hex digits). Nothing on
 * the way reads either. The plugin's schema says where a marker may stand: one where the method takes no bytes is
 * refused, in words. A call WITH `beside` is answered with a `reply` whose byte values are `beside` it; a call
 * without is answered with its result as JSON alone, as before (`clientPlugin().call` says `beside` for a call that
 * gives at least one `Uint8Array`).
 * The most the values of one message may be together, and how many there may be.
 */
export const CALL_BYTES_MAX = 8 * 1024 * 1024;
export const CALL_BYTES_MAX_VALUES = 64;
export type Beside = { marker: string; bytes: Uint8Array[] };

/** Whether `value` is the byte values of one message as they are carried: a marker, and at most `CALL_BYTES_MAX_VALUES` `Uint8Array` of at most `CALL_BYTES_MAX` together. */
export const isBeside = (value: any): value is Beside => {
    if (!value || typeof value.marker !== "string" || !/^[0-9A-F]{32}$/.test(value.marker) || !Array.isArray(value.bytes) || value.bytes.length > CALL_BYTES_MAX_VALUES) return false;
    let total = 0;
    for (const bytes of value.bytes as unknown[]) {
        if (!isBytes(bytes, CALL_BYTES_MAX)) return false;
        total += bytes.byteLength;
    }
    return total <= CALL_BYTES_MAX;
};

/** What of `beside` is handed over to the next window or worker, not copied. */
export const transferOfBeside = (beside: Beside | undefined): Transferable[] => [...new Set((beside?.bytes ?? []).map((bytes) => bytes.buffer as ArrayBuffer))];

const hex8 = (n: number) => n.toString(16).toUpperCase().padStart(8, "0");

/**
 * `value` as JSON with its byte values beside it: every `Uint8Array` in it is copied into the list as it is now, and
 * its place holds its marker. `chosen`: what the markers begin with (32 upper-case hex digits; by default 16 bytes
 * the browser draws). Throws an `Error` in words where the values are more than a message carries.
 */
export const packBeside = (value: unknown, chosen?: string): { json: string; beside: Beside } => {
    const marker = chosen ?? Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).toUpperCase().padStart(2, "0")).join("");
    const bytes: Uint8Array[] = [];
    let total = 0;
    const json = JSON.stringify(value, (_key, found: unknown) => {
        if (Object.prototype.toString.call(found) !== "[object Uint8Array]") return found;
        const given = found as Uint8Array;
        total += given.byteLength;
        if (total > CALL_BYTES_MAX) throw new Error(`the byte values of a call are at most ${CALL_BYTES_MAX} bytes together (8 MiB)`);
        if (bytes.length >= CALL_BYTES_MAX_VALUES) throw new Error(`a call holds at most ${CALL_BYTES_MAX_VALUES} byte values`);
        bytes.push(given.slice());
        return marker + hex8(bytes.length - 1);
    });
    return { json, beside: { marker, bytes } };
};

/** The value `json` is, with each marker of `beside` replaced by the byte value it names (a `Uint8Array`, as it came). Throws where a marker names none. */
export const unpackBeside = (json: string, beside: Beside): unknown =>
    JSON.parse(json, (_key, found: unknown) => {
        if (typeof found !== "string" || found.length !== 40 || !found.startsWith(beside.marker)) return found;
        const digits = found.slice(32);
        const bytes = /^[0-9A-F]{8}$/.test(digits) ? beside.bytes[parseInt(digits, 16)] : undefined;
        if (!bytes) throw new Error("the answer names a byte value that did not come with it");
        return bytes;
    });

export const isClientHostReady = (
    data: any,
): data is { type: typeof CLIENT_HOST_READY; protocol: number; answers?: unknown } =>
    !!data && data.type === CLIENT_HOST_READY && typeof data.protocol === "number";

/**
 * Page to supervisor. `channel` names this page's connection (one per page
 * load); it names no service: the supervisor reads the app from the
 * origin of the window that posted.
 * - `open`: start (or join) this app's plugin and tell me its state and
 *   events from now on;
 * - `call`: `args` is the JSON text of the arguments; answered by a
 *   `reply` with the same `id`. `beside`: its byte values, as BYTES (see
 *   THE BYTE VALUES OF A CALL AND OF ITS RESULT). With `as` (an account's name; "": nobody)
 *   it is made only if the host this page is attached to runs as that
 *   account, and refused with "another-account" otherwise: the page says
 *   whom it shows, and nothing is done as anybody else;
 * - `close`: nothing more for this channel;
 * - `session`: who this app is entered as and the accounts connected to
 *   it, read NOW from the device's key store by the frame; answered by a
 *   `session` with the same `id`;
 * - `network-name`: the network's name; answered by a `network-name` with
 *   the same `id`;
 * - `accounts`: the accounts THIS app has been entered as in this browser
 *   (names only, never the browser's other accounts), for the page's own
 *   list of accounts to switch to; answered by an `accounts` with the same
 *   `id`. It names no app: the frame answers for the app of the origin of
 *   the window that posted, and only to the page it is the frame of;
 * - `sign-out`: THIS app's account leaves this app, now, done by the frame
 *   itself (the app's session and token are ended and the supervisor's
 *   record that the visitor left this app is made); answered by a
 *   `sign-out` with the same `id` and whether it was done. It names no
 *   app: the frame acts for the app of the origin of the window that
 *   posted, and for no other. Nothing is navigated;
 * - `switch-intent`: this page is about to send the visitor to the
 *   supervisor's switching page for `account`, by the address whose
 *   one-use value is `n`. The frame notes it for the app of the origin
 *   that posted; the switching page goes on without its question (where
 *   the visitor set "Don't ask again" for the app) only for a switch so
 *   noted. Answered by a `switch-intent` with the same `id`.
 * - `live`: open a live query on THIS app's plugin (it names no app: the
 *   frame takes it from the origin of the window that posted, as for a
 *   call). `query`: the prepared query, BYTES; `id`: the page's number for
 *   it. Answered by a `live` with the same `id` for every answer, now and
 *   whenever what the query reads changes, until a `live-end` with that
 *   `id` (with `message`: why, in words; without: the plugin ended it);
 * - `live-stop`: the page lets go of the live query `id`: nothing more
 *   comes for it, and the plugin stops evaluating it. A `close` stops all
 *   of the channel's.
 * The last seven are sent only to a frame that said it answers them.
 */
export type ClientPluginRequest = {
    type: typeof CLIENT_PLUGIN_REQUEST;
    channel: string;
} & (
    /**
     * `view`: ONLY THE DOCK'S PAGE (the account `home`; gofractally/psibase#2444) names the app this channel is the
     * view of; the supervisor's frame refuses an `open` that names one from any other origin (Supervisor
     * host/shell.ts). NO CHANNEL IS A TERMINAL'S: an `open` has no member `terminal`, and one that says it, whatever
     * it says, is refused whole by the frame.
     */
    | { action: "open"; view?: string }
    | { action: "call"; id: number; method: string; args: string; as?: string; beside?: Beside }
    /**
     * THE DOCK ONLY (gofractally/psibase#2444): the page it put on top for `app`'s request `request`, at the
     * supervisor's asking (`dock-present`), was closed with nothing decided. Taken only on the channel that
     * request was shown on; from any other page it does nothing.
     */
    | { action: "undecided"; app: string; request: string }
    /** The person pressed: the page asks to go where its refusal pointed (`needsUser.hop`, as the frame gave it). */
    | { action: "proceed"; hop: string }
    | { action: "close" }
    | { action: "live"; id: number; query: Uint8Array }
    | { action: "live-stop"; id: number }
    | { action: "session"; id: number }
    | { action: "network-name"; id: number }
    | { action: "accounts"; id: number }
    | { action: "sign-out"; id: number }
    | { action: "switch-intent"; id: number; account: string; n: string }
    /**
     * THE VAULT SEALS (`seal`) OR OPENS (`unseal`) THIS APP'S DATA for the account `as`, under the name `name`
     * (`data`: hex). WHICH APP is the supervisor's word, from the origin of the page that asked (in the dock: the
     * dock's word for the frame it made); nothing here names one. `as`: the account the page means; the frame
     * does it only if that is who its host runs as. Sent only to a frame that said it answers `seal`.
     */
    | { action: "seal"; id: number; name: string; data: string; as: string }
    | { action: "unseal"; id: number; name: string; data: string; as: string }
    /**
     * THE PERSON'S LOG OF WHAT THIS BROWSER SENT TO BE PUT IN A BLOCK, for the account `as` (the frame reads it only
     * if that is who its host runs as), and ONLY FOR AN APP THE PERSON GAVE LEAVE (the dock's settings; otherwise
     * "no-leave"). WHICH APP is the supervisor's word, from the origin of the page that asked. Rows newest first:
     * those sent before `before` (ms), at most `limit` (and 200). With `at` and `name`: that one row, with its bytes.
     * `ask: true`: this request FOLLOWS THE PERSON'S PRESS (a button of the page that says so): where the person
     * said no before, the dock may ask them again (the supervisor bounds how often). Without it an app is put to
     * the person once, the first time a page of it in the dock asks, and never again of the supervisor's own accord.
     * Sent only to a frame that said it answers `signed`.
     */
    | { action: "signed"; id: number; as: string; before?: number; limit?: number; at?: number; name?: string; ask?: true }
    /** The user's preferences as their account keeps them (the dock's file), for a page at its own address on a device where the dock never said them. */
    | { action: "user-preferences"; id: number }
    /**
     * THE DOCK'S, and no other page's: a ticket for ONE connection of the account `as` to a provider's introducer
     * (the node-local service `x-intro`; `provider`: that node's origin, absent: this network's own). The frame asks
     * the introducer for it with the account's login token, which stays here; the ticket opens one socket, within
     * half a minute, and is good for nothing else. Refused for every origin but the dock's.
     */
    | { action: "intro-ticket"; id: number; as: string; provider?: string }
    /**
     * THE DOCK'S, and no other page's: the account `as`'s OWN PUBLISHED KEYS, one an app (`key-roots`' rows; what
     * others seal to for that app). Without `remove`, or without a press: the rows, read from the chain; nothing is
     * sent. `remove` with `press` true: THE PERSON PRESSED "Remove" on that app's row in the dock's own panel, and
     * the frame removes it (one transaction, the account's) and answers the rows as they are then. Refused for every
     * origin but the dock's.
     */
    /**
     * `shown`, with a press: WHAT THE PRESSED ROW SHOWED, the row's own `kind` as the panel was given it (0: no row,
     * held; any other: a row with a key). THE FRAME COMPARES IT with what the chain and this device's mark say at the
     * press, before it writes a hold, has anything signed or sends anything: an app's row shown with a key is removed
     * only while the chain has a row for the app, and a hold is lifted only while there is no row and the hold is
     * there. In every other state the answer fails under the code `changed`, and NOTHING WAS SENT OR SIGNED AND NO
     * HOLD WRITTEN. A press that says none is not done either: its answer fails as any other failure does, in a
     * sentence of its own.
     * `other`, with a press: THE ROW WAS SHOWN AS HOLDING A KEY THAT IS NOT THIS DEVICE'S (the row's own `other`).
     * Compared the same way: a row shown so is removed as another passkey's key only while it holds one, and a row
     * shown as this device's own is not removed where the list would now show it as another's. WHOSE KEY A ROW HOLDS
     * is told where a mark of this device's says "another passkey's": the vault is asked for the key it makes (no
     * signature) and the chain's row is read once more for the key in it. A mark found stale so, at the press on a
     * row shown as another passkey's key, is taken away before the answer fails under `changed`.
     */
    /** `marked`: ONLY WHERE THIS DEVICE HAS MARKED A ROW as another passkey's (the frame's own memory): else the answer is no rows and NOTHING IS ASKED OF THE NODE (the dock's look at its start). */
    | { action: "key-rows"; id: number; as: string; remove?: string; shown?: number; other?: true; press: boolean; marked?: true }
    /**
     * A SEND IN A ROLE, UNWOUND BY THE DOCK (Supervisor host/roles-wire.ts): `roles-wrap` asks the auth plugin of
     * `account` (which plugin is the host's to say, from the chain) to wrap `actions`; `roles-send` sends what the
     * bottom layer signs, as the signed-in person. Bytes are lowercase hex. The dock's own channel only.
     */
    | { action: "roles-wrap"; id: number; as: string; account: string; parent?: string; actions: unknown; said?: string }
    | { action: "roles-send"; id: number; as: string; account: string; actions: unknown }
    /** One action described by the plugin of the service that owns it (its `render`), for a layer's ask page the dock frames. */
    | { action: "roles-render"; id: number; as: string; account: string; actions: unknown }
    | { action: "roles-working"; id: number; as: string; account: string; actions: unknown }
    /** THE DOCK SAYS WHICH ROLE IS IN USE (Supervisor host/acting.ts): the role account and the auth services of the stack; no `account`: none. */
    /** `atLeast`: the dock asks because of an event of that block; the levels are read at it or after. */
    | { action: "roles-use"; id: number; as: string; account?: string; stack?: string[]; auth?: string[]; atLeast?: number }
);

/** Supervisor to page. `json` is JSON text. */
export type ClientPluginPayload =
    | { kind: "state"; state: ClientPluginState }
    /** `beside`: the result's byte values, as BYTES, for a call that was made with `beside`. */
    | { kind: "reply"; id: number; ok: true; json: string; beside?: Beside }
    | {
          kind: "reply";
          id: number;
          ok: false;
          source: "plugin" | "host";
          code?: ClientPluginErrorCode;
          message: string;
          /** The call ended in another app's `needs-user`: that app (the supervisor's word) and a token to `proceed` with. */
          needsUser?: { app: string; hop: string };
          /** With the code `not-entered`: which app is not signed in as which account in this browser, and which of the supervisor's three checks said so (the page that asked, a service that joined, the keeper of a standing permission). */
          notEntered?: { app: string; account: string; why: "page" | "joined" | "standing" };
      }
    /**
     * One answer of the live query `id`, as of `block`; `pending`: it includes what the user did and the chain has not yet said;
     * `followed`: true, changes by others arrive by themselves; false, it is as of the last action or navigation. `answer`: BYTES.
     */
    | { kind: "live"; id: number; block: number; pending: boolean; followed: boolean; answer: Uint8Array }
    /** The live query `id` is over. `message`: why, in words; none: its plugin ended it. */
    | { kind: "live-end"; id: number; message?: string }
    /** WHERE THIS PAGE GOES NEXT, at the supervisor's word (a top-level page only): an address of this network. */
    | { kind: "go"; to: string }
    /** `block`: where the host says it, the block the event is of: a read made because of it is of that block or after. */
    | { kind: "event"; session: number; name: string; json: string; block?: number }
    | {
          kind: "present";
          session: number;
          route: string;
          request: string;
          asker: string;
          origin: string;
      }
    /** The answer to `session`. `unavailable`: the frame cannot say (ask the legacy supervisor). */
    | { kind: "session"; id: number; user: string | null; accounts: string[] }
    | { kind: "session"; id: number; unavailable: true }
    /** What `session` answers may have changed while the user did not: ask again. */
    | { kind: "session-changed" }
    /** The answer to `network-name`: the name as of `block` (0: the node did not say which). */
    | { kind: "network-name"; id: number; ok: true; name: string; block: number }
    | { kind: "network-name"; id: number; ok: false; message: string }
    /** The answer to `accounts`: the accounts this app has been entered as in this browser; none where the frame cannot say. */
    | { kind: "accounts"; id: number; accounts: string[] }
    /** The answer to `sign-out`: whether the frame ended this app's session itself. Not done: the page visits the sign-in page, which asks. */
    | { kind: "sign-out"; id: number; done: boolean }
    /** The answer to `switch-intent`: whether the frame noted it. */
    | { kind: "switch-intent"; id: number; noted: boolean }
    /** The answer to `seal` and `unseal`: the bytes (hex), or why not (`ClientPluginErrorCode`: "locked", "another-account", "refused", "unavailable"). No key, ever. */
    | { kind: "seal"; id: number; ok: true; data: string }
    | { kind: "seal"; id: number; ok: false; code: ClientPluginErrorCode; message: string }
    /** The answer to `signed`: the rows (`SignedLogRow`) and whether there are earlier ones, or why not ("another-account", "no-leave", "refused", "unavailable"). */
    | { kind: "signed"; id: number; ok: true; rows: SignedLogRow[]; more: boolean }
    | { kind: "signed"; id: number; ok: false; code: ClientPluginErrorCode; message: string }
    /** Not an answer yet: the request WAITS while the dock asks the person whether this app may read. The answer follows, however long the person takes. */
    | { kind: "signed"; id: number; asking: true }
    /** The answer to `intro-ticket`: the ticket and where its socket is opened (`ws(s)://…/socket`), or why not. Never the token. */
    | { kind: "intro-ticket"; id: number; ok: true; ticket: string; socket: string }
    | { kind: "intro-ticket"; id: number; ok: false; code: ClientPluginErrorCode; message: string }
    /** The answer to `key-rows`: the account's published keys, an app each (`kind` 1: a plain key; 2: an extended one), or why they could not be read or the row removed. */
    | { kind: "key-rows"; id: number; ok: true; rows: { app: string; kind: number; other?: true }[] }
    /** (`changed`: a press was refused because its row is not as the press says it showed: nothing was sent or signed and no hold was written, and `message` is the sentence for the person as it is.) */
    /** (`not-known`: a Remove left for the node, and whether it applied is not known: it may still. `message` is the frame's own failure, not a sentence for the person.) */
    /** (`hold-stands`: a Remove failed with nothing left for the node, and the frame could not take back the hold it had written for it: the key is as it was, and the app is kept from publishing it on this device. `message` is what the Remove failed with.) */
    /** (`refused-unread`: the node refused a Remove, and the read of the row that would say whether it is gone failed: nothing was undone (the hold of an own key's Remove is kept), and whether the key was removed is not known. `message` is what the node refused with, not a sentence for the person.) */
    | { kind: "key-rows"; id: number; ok: false; code: ClientPluginErrorCode | "changed" | "not-known" | "hold-stands" | "refused-unread"; message: string }
    /** The answer to `roles-wrap` ({ service, answer }) and `roles-send` (true), or why not. */
    | { kind: "roles"; id: number; ok: true; value: unknown }
    | { kind: "roles"; id: number; ok: false; message: string }
    /** The answer to `user-preferences`: what the account keeps (unknown keys left out by the reader), or that it cannot be said now. */
    | { kind: "user-preferences"; id: number; ok: true; preferences: Record<string, unknown> }
    | { kind: "user-preferences"; id: number; ok: false };

export interface ClientPluginMessage {
    type: typeof CLIENT_PLUGIN_MESSAGE;
    channel: string;
    payload: ClientPluginPayload;
}

export const isClientPluginRequest = (data: any): data is ClientPluginRequest =>
    !!data &&
    data.type === CLIENT_PLUGIN_REQUEST &&
    typeof data.channel === "string" &&
    // (An `open` that says `terminal` is an `open` here: the frame refuses it whole. Dropped here, it would be passed over in silence.)
    ((data.action === "open" && (data.view === undefined || typeof data.view === "string")) ||
        data.action === "close" ||
        ((data.action === "session" ||
            data.action === "network-name" ||
            data.action === "accounts" ||
            data.action === "user-preferences" ||
            data.action === "sign-out") &&
            typeof data.id === "number") ||
        ((data.action === "seal" || data.action === "unseal") && typeof data.id === "number" && typeof data.name === "string" && typeof data.data === "string" && typeof data.as === "string") ||
        (data.action === "signed" &&
            typeof data.id === "number" &&
            typeof data.as === "string" &&
            (data.before === undefined || typeof data.before === "number") &&
            (data.limit === undefined || typeof data.limit === "number") &&
            (data.at === undefined || typeof data.at === "number") &&
            (data.name === undefined || typeof data.name === "string") &&
            (data.ask === undefined || data.ask === true)) ||
        (data.action === "intro-ticket" && typeof data.id === "number" && typeof data.as === "string" && (data.provider === undefined || typeof data.provider === "string")) ||
        (data.action === "key-rows" && typeof data.id === "number" && typeof data.as === "string" && typeof data.press === "boolean" && (data.marked === undefined || data.marked === true) && (data.remove === undefined || typeof data.remove === "string") && (data.shown === undefined || typeof data.shown === "number") && (data.other === undefined || data.other === true)) ||
        (data.action === "roles-use" && typeof data.id === "number" && typeof data.as === "string" && (data.account === undefined || typeof data.account === "string")) ||
        ((data.action === "roles-wrap" || data.action === "roles-send" || data.action === "roles-render" || data.action === "roles-working") && typeof data.id === "number" && typeof data.as === "string" && typeof data.account === "string" && Array.isArray(data.actions) && (data.parent === undefined || typeof data.parent === "string") && (data.said === undefined || typeof data.said === "string")) ||
        (data.action === "switch-intent" && typeof data.id === "number" && typeof data.account === "string" && typeof data.n === "string") ||
        (data.action === "undecided" && typeof data.app === "string" && typeof data.request === "string") ||
        (data.action === "proceed" && typeof data.hop === "string" && data.hop.length <= 64) ||
        (data.action === "live" && typeof data.id === "number" && isBytes(data.query, LIVE_QUERY_MAX_BYTES)) ||
        (data.action === "live-stop" && typeof data.id === "number") ||
        (data.action === "call" &&
            typeof data.id === "number" &&
            typeof data.method === "string" &&
            typeof data.args === "string" &&
            (data.beside === undefined || isBeside(data.beside)) &&
            (data.as === undefined || typeof data.as === "string")));

export const isClientPluginMessage = (data: any): data is ClientPluginMessage =>
    !!data &&
    data.type === CLIENT_PLUGIN_MESSAGE &&
    typeof data.channel === "string" &&
    !!data.payload &&
    typeof data.payload.kind === "string";

export const buildClientPluginMessage = (
    channel: string,
    payload: ClientPluginPayload,
): ClientPluginMessage => ({ type: CLIENT_PLUGIN_MESSAGE, channel, payload });

/** How long after a call of the page's own was answered a `go` is still taken as that call's. */
export const GO_AFTER_ANSWER_MS = 10_000;

/**
 * WHETHER A `go` (THE SUPERVISOR'S WORD OF WHERE THIS PAGE GOES NEXT) IS ONE THIS PAGE ASKED FOR. A page that
 * navigates on a hint has let another app steer the user's wallet: a `go` is followed only when it answers
 * something THIS page asked. That is: the page asked the supervisor to proceed (`proceeding`); or a call of the
 * page's OWN is still open (`openCalls`: how many calls THIS document sent and has not been answered: the plugin
 * says where to go next INSIDE the call that decides, and the supervisor sends that on before the call's own
 * reply); or a call of the page's own was answered within the last `GO_AFTER_ANSWER_MS`. With none of the three
 * the `go` is dropped: the window is not made longer.
 */
export const goExpected = (page: { proceeding: boolean; openCalls: number; answeredAt: number; now: number }): boolean =>
    page.proceeding || page.openCalls > 0 || page.now - page.answeredAt < GO_AFTER_ANSWER_MS;

