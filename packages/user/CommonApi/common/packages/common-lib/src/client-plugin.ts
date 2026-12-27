// The view API of an app's CLIENT PLUGIN (`/client/client-plugin.wasm`).
//
// A client plugin is the app's client side: its state, its logic, its
// commands. It runs under the supervisor (in a browser) or under `clpsi`
// (in a terminal); the same bytes in both. A web page is a VIEW of it: it
// draws what the plugin answers and tells the plugin what the user did.
// This file is everything a view has:
//
//     const tokens = clientPlugin<TokensMethods, TokensEvents>();
//     const page = await tokens.call("balances", { page: { first: 20 } });
//     const off = tokens.on("balance_changed", ({ balance }) => redraw(balance));
//     tokens.onState((s) => banner(s.status, s.reason));
//
// RULES (the supervisor enforces them; nothing here can get around them)
//   - A page talks to ITS OWN app's client plugin and to no other: the
//     supervisor takes the app from the page's origin. Nothing here names a
//     service.
//   - A page holds no credential and opens no connection: the token, every
//     query, the event socket and the user's keys stay in the supervisor.
//     A view needs no `fetch`, no GraphQL and no other plugin.
//   - Pass { transport: "pssz", bytes: "binary" } for Uint8Array results and events, including calls without byte arguments.
//   - Pass { transport: "pssz" } on first use to pack arguments and read
//     results and event arguments with the current plugin's binary schema.
//     This mode requires host support. It never retries as a text call.
//   - The default below is the existing JSON transport.
//   - BYTES: where a method takes bytes the page gives a `Uint8Array`. It
//     travels as bytes, beside the JSON, and is never text or numbers on
//     the way. A call that gives a `Uint8Array` is answered in kind: every
//     byte value of its result is a `Uint8Array` too. At most 8 MiB
//     together in one call, and in one result, and at most 64 values; a
//     call with more rejects with "bad-arguments" and nothing is sent. A
//     `Uint8Array` where the method takes no bytes is "bad-arguments".
//     (A call that gives no `Uint8Array` is as it was: bytes written as
//     hex text are read, and its result's bytes are hex text.)
//
// CALLS
//   `call(method, args)` sends one request and resolves with its result.
//   `args` is an object by parameter name (`{}` or nothing for none).
//   A call made while the plugin is starting is held and answered when it
//   can be: a view does not wait for "ready" before asking.
//   A failure REJECTS with a `ClientPluginError` (a value, not a string):
//     - `source: "plugin"`: the plugin answered with a failure; `message`
//       is the plugin's own text, for the user ("bob is not an account").
//     - `source: "host"`: no answer could be had; `code` says why:
//         "bad-arguments"  the arguments do not fit the method's schema
//         "no-method"      the plugin has no such method
//         "timeout"        the plugin did not answer in time (120 s)
//         "session-ended"  the session ended while the call was open (see
//                          SESSIONS); nothing is known about what it did
//         "another-account" a call made for a named account (`callAs`) was
//                          refused, and nothing was done: this app is not
//                          entered as that account (any more)
//         "unavailable"    the plugin could not be loaded, or it stopped
//   `attempt(method, args)` is the same and never rejects: it resolves
//   with `{ ok: true, value }` or `{ ok: false, error }`.
//   A COMMAND (one that changes something on the chain) resolves when its
//   transaction was applied, or rejects with why it was not. The user's own
//   view asking its own app's plugin is not asked to confirm each
//   transaction; what crosses apps is asked by the supervisor, never by a
//   page.
//
// EVENTS
//   `on(event, handler)` is told each time the plugin emits `event` to its
//   views, in the order emitted; it returns the function that stops it.
//   An event says what changed; a view applies it to what it shows or
//   calls again for that page. Events are not replayed: a handler added
//   later does not get what was emitted before. So: subscribe first, then
//   read. Between a read's answer and the events after it nothing is
//   missed, because both come through the one ordered channel.
//
// STATE
//   `state()` / `onState(handler)`: whether what the plugin answers is
//   current. `onState` calls the handler at once with the state as it is,
//   then at each change.
//     "starting"  being loaded, signed in and brought up to date; calls
//                 wait
//     "live"      current, and kept so by the node's events
//     "stale"     the connection to the node dropped, or its events could
//                 not be followed (`reason` says which); what is answered
//                 is as of before, and it is being read again. It returns
//                 to "live" by itself.
//     "not live"  the node answers but sends no events now (it is at its
//                 limit; `reason`): what is answered is a snapshot. Tried
//                 again later by itself.
//   `user` is who is signed in at this app ("": nobody; a plugin then
//   answers what is public). `service` is this page's app.
//
// SESSIONS: reloads, another account, several tabs
//   One session is one user on one start of the plugin. `state().session`
//   numbers it; it changes when the session a page was talking to is over:
//     - the user signed out or another account signed in (ONE USER PER
//       BROKER: the plugin for the new user is a new start with new state;
//       nothing of the old one is carried over);
//     - the plugin stopped (a trap) or was replaced and was started again.
//   When `session` changes: every call that was open rejects with
//   "session-ended", `user` may be another, and EVERYTHING THE PAGE READ IS
//   VOID. Read again (or reload the page). Event handlers stay registered.
//   `onSession(handler)` is told exactly then, and not at the first one.
//   It is also told when the USER the page was told of changes before any
//   session was numbered (the page is still `starting`, session 0, and the
//   account is changed in another tab): every change of the user a page
//   was told of is told, once.
//   - A reload of the page starts the plugin again: its tables are read
//     again from the node; what it keeps on the device (its persistent
//     tables) is still there; what it kept only in memory (for example a
//     list of the commands given in this session) is not.
//   - Several tabs of one user are one host: one start of the plugin and
//     one socket (a shared worker of the supervisor's origin). A browser
//     without shared workers has a host in each tab.
//
// WHO IS SIGNED IN, for the page's own chrome (its account menu)
//   `state().user` is who the HOST this page is attached to runs as. The
//   three below are for what a page shows around its plugin's content, and
//   need NO legacy plugin. They are answered only by the HOST-ONLY frame
//   (a page that also uses the legacy supervisor asks that instead).
//
//   `session()` resolves with `{ user, accounts }`: who this app is entered
//   as (null: nobody) and the accounts connected to it, in the order they
//   were connected. It is read FRESH at each call, by the supervisor's
//   frame, from the device's key store: never from memory, the page's or
//   the host's. Or it resolves with `{ unavailable: true }`: the frame
//   cannot say, and the page asks the legacy supervisor instead
//   (`getSupervisor()`, asked for lazily: nothing here loads it). It never
//   rejects.
//     - `unavailable` is ALWAYS the answer on WebKit (Safari, every
//       browser on iOS): the key the records are sealed under is kept in a
//       cookie there, which only the legacy path may renew. A page with an
//       account menu therefore still pays for the legacy supervisor's
//       startup at first render there. It is a limit, not a failure.
//     - It is also the answer when the frame is the legacy supervisor's
//       or an older host-only frame, and when the store is not what the
//       reader expects (another version, a record that does not open, a
//       record of another layout). The reader never writes, never repairs.
//     - `session().user` and `state().user` can differ for a moment: the
//       first is the store now, the second is the host the page is
//       attached to. When the store's user changes (a sign-in, a switch
//       or a log-out, in any tab), the frame attaches the page to that
//       user's host: `state` says "starting" and then the new user's
//       state, and `onSession` fires. A page should then read again or
//       reload.
//   `onSessionChanged(handler)` is told when what `session()` answers may
//   have changed while the USER did not (an account was connected to or
//   disconnected from this app, in any tab): ask `session()` again. It
//   carries nothing. (A change of the user is `onSession`, above.)
//
//   `accounts()` resolves with the accounts THIS APP has been entered as
//   in this browser: what a page lists to switch to. Names only, and only
//   this app's: the frame answers for the app of the page's origin, from
//   its own record of the accounts connected to the app, or, in a browser
//   that keeps a framed origin's storage apart (Safari), from the vault's
//   frame under this app's pages, which holds a standing grant for each
//   account that entered the app (the one entered last first). Never the
//   list of accounts the browser knows. Empty where neither can say. It
//   never rejects. The page's module for it is `account.accounts`.
//
//   `networkName()` resolves with `{ name, block }`: the network's name
//   as the branding service has it, as of `block` (0: the node did not say
//   which). The host asks once and keeps the answer until its connection
//   to the node is made again. It rejects with a `ClientPluginError`
//   ("unavailable") when it cannot be had. The network's logo is an image
//   at the app's own host (`/proxy/branding/network_logo`); nothing here
//   is needed for it.
//
//   The rounds of an account menu are `account` (./account.ts): signing
//   in, switching, connecting and logging out are visits to the sign-in
//   page, never calls.
//
// TYPES
//   `clientPlugin<Methods, Events>()` takes the plugin's interface as two
//   type maps, so calls and handlers are checked:
//
//     type Methods = { balances: { args: { page: Page }; result: Connection<BalanceLine> }; ... };
//     type Events  = { balance_changed: { balance: BalanceLine }; ... };
//
//   They are generated from the plugin's own schema
//   (`clpsi describe <service> --typescript`), not written by hand.
//   Without them every method takes and gives `unknown`-typed JSON.
//   Bytes are a `Uint8Array` (see RULES; hex text in a call that gives
//   none); 64-bit integers that do not fit a JS number are text, an
//   absent optional is `null`.
//
// LIVE QUERIES
//   `live(prepared, onItem, onEnd?)` opens a live query on this page's own
//   app's plugin and returns the function that stops it. `prepared` is the
//   bytes of a prepared query; `onItem` is handed every answer, the first
//   at once and the next whenever what the query reads changes:
//   `{ block, pending, answer }`, where `answer` is BYTES (a `Uint8Array`:
//   what the query selects, packed; the page reads it typed) as of
//   `block`, and `pending` says that it includes what the user did and the
//   chain has not yet said (it is replaced when the chain does). Nothing
//   on the way reads the query or an answer, and neither is ever text.
//     - A query whose data does not change says nothing, for as long as it
//       is open. It has no time limit after its first answer.
//     - `onEnd(error?)` is told, once, when the query is over WITHOUT the
//       page having stopped it: with words (the plugin failed or stopped,
//       it does not answer live queries, an answer was over 8 MiB, too
//       many are open (64 a page), the session ended), or with nothing
//       (the plugin ended it). After it, and after the stop, `onItem` is
//       not called again.
//     - Leaving or reloading the page stops every query it has open: the
//       plugin evaluates for nobody.
//     - A query is at most 64 KiB.

import { raiseReadFloor } from "./read-floor";
import {
    type Beside,
    CALL_BYTES_MAX,
    type ClientHostAnswer,
    CLIENT_HOST_PAGE,
    CLIENT_HOST_PROTOCOL,
    CLIENT_PLUGIN_REQUEST,
    type ClientPluginErrorCode,
    type ClientPluginState,
    isBeside,
    isBytes,
    isClientHostReady,
    isClientPluginMessage,
    goExpected,
    isLiveItem,
    LIVE_QUERY_MAX_BYTES,
    packBeside,
    type SignedLogRow,
    transferOfBeside,
    unpackBeside,
} from "./messaging/client-plugin";
import { binaryArguments, packedPlugin, type PackedPlugin } from "./packed-plugin";
import { dock, dockOrigin } from "./dock";
import { lacksPreferences, learnPreferences } from "./preferences";
import { siblingUrl } from "./rpc";
import { getSupervisor, supervisorInUse } from "./supervisor";

export type {
    ClientPluginErrorCode,
    ClientPluginState,
    ClientPluginStatus,
} from "./messaging/client-plugin";

// ---------------------------------------------------------------------
// What a view sees

/** Why a call gave no result. */
export class ClientPluginError extends Error {
    constructor(
        /** "plugin": the plugin said no. "host": no answer could be had. */
        readonly source: "plugin" | "host",
        message: string,
        /** Set when `source` is "host". */
        readonly code?: ClientPluginErrorCode,
        /**
         * Set when the call ended because ANOTHER APP needs the person's decision first, on a page of its own:
         * see `needsUser`. Never set in the dock, where that app's page is shown and the call waits.
         */
        readonly needs?: { app: string; hop: string },
    ) {
        super(message);
        this.name = "ClientPluginError";
    }
}

/**
 * ANOTHER APP NEEDS THE PERSON'S DECISION before what this page asked can be done, and this page is at the top of
 * its own host (packages/user/Supervisor/DOCK-APPS.md, section 5). `app`: whose decision it is, by the
 * supervisor's word. `sentence`: that app's own words for what is asked, to show beside ONE button. `hop`: what
 * the button hands to `plugin.proceed`. Null for every other failure.
 *
 * The page never builds the address and never reads an id out of the message: the supervisor says where to go,
 * after the person pressed.
 */
export type NeedsUser = { app: string; sentence: string; hop: string };
export const needsUser = (error: unknown): NeedsUser | null => {
    const e = error as Partial<ClientPluginError> | null;
    if (!e || e.name !== "ClientPluginError" || !e.needs || typeof e.message !== "string") return null;
    // `needs-user: <app> <id>: <the app's sentence>`: only the sentence is shown.
    const at = e.message.indexOf(": ", "needs-user: ".length);
    return { app: e.needs.app, hop: e.needs.hop, sentence: at < 0 ? e.message : e.message.slice(at + 2) };
};

/** A plugin's methods: for each, its arguments by name and its result. */
export type MethodMap = Record<string, { args: object; result: unknown }>;
/** A plugin's events: for each, its arguments by name. */
export type EventMap = Record<string, object>;

export type Attempt<T> =
    | { ok: true; value: T }
    | { ok: false; error: ClientPluginError };

/** A method with no parameters may be called without arguments. */
type ArgsOf<A> = keyof A extends never ? [args?: A] : [args: A];

/** What the host says of an event beside its arguments. `block`: the block it is of (a read made because of it is of that block or after: read-floor.ts). */
export type ClientPluginEventOf = { block?: number };

export interface ClientPlugin<
    M extends MethodMap = MethodMap,
    E extends EventMap = EventMap,
> {
    /**
     * THE PERSON PRESSED the one button shown for a `needsUser` refusal: the supervisor is asked where to go, and
     * this page goes there (another app's approval page). Call it from the press. Nothing happens in the dock,
     * where no such refusal is given.
     */
    proceed(need: { hop: string }): void;
    /** One request; its result, or a `ClientPluginError` thrown. */
    call<K extends keyof M & string>(
        method: K,
        ...args: ArgsOf<M[K]["args"]>
    ): Promise<M[K]["result"]>;
    /**
     * The same, AS `account` (null: nobody) and as nobody else: the page
     * names the account it shows, and the supervisor's frame makes the
     * call only if the host this page is attached to runs as that account.
     * Otherwise nothing is done and it rejects with "another-account". A
     * page that shows one account while its app has been entered as
     * another (in another tab, a moment ago) cannot then act as the other.
     * The name is fixed as this is called; it is not read again later.
     */
    callAs<K extends keyof M & string>(
        account: string | null,
        method: K,
        ...args: ArgsOf<M[K]["args"]>
    ): Promise<M[K]["result"]>;
    /** The same as `call`, with the failure as a value. Never rejects. */
    attempt<K extends keyof M & string>(
        method: K,
        ...args: ArgsOf<M[K]["args"]>
    ): Promise<Attempt<M[K]["result"]>>;
    /** Each `event` the plugin emits from now on. Returns the stop. */
    on<K extends keyof E & string>(
        event: K,
        handler: (args: E[K], of: ClientPluginEventOf) => void,
    ): () => void;
    /**
     * A LIVE QUERY on this app's plugin: `preparedBytes` is the prepared query; `onItem` is handed every answer, now
     * and whenever what it reads changes; `onEnd` is told once if it is over without having been stopped (`error`:
     * why, in words; none: the plugin ended it). Returns the stop. See LIVE QUERIES.
     */
    live(preparedBytes: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void): () => void;
    /** The state as it is now. */
    state(): ClientPluginState;
    /** The state now (at once) and at each change. Returns the stop. */
    onState(handler: (state: ClientPluginState) => void): () => void;
    /**
     * Told when the session the page was talking to is over and another
     * began, and at every change of the user the page was told of (also
     * one that comes while the page is still `starting`): what the page
     * read is void. Returns the stop.
     */
    onSession(handler: (state: ClientPluginState) => void): () => void;
    /**
     * Told when the plugin asks for this app's view, to decide a request
     * only this app can explain (another app asks for the user's data
     * here). `route` and `request` are the plugin's; `asker` is the app
     * whose plugin asked and `origin` the app whose page started it, as
     * the supervisor recorded them. The page shows the request from what
     * its plugin answers about `request` and tells the plugin the decision.
     */
    onPresent(handler: (asked: ClientPluginPresent) => void): () => void;
    /**
     * Who this app is entered as and the accounts connected to it, read
     * fresh from the device's key store; or `{ unavailable: true }`: ask
     * the legacy supervisor (always so on WebKit). Never rejects. See WHO
     * IS SIGNED IN.
     */
    session(): Promise<ClientPluginSession>;
    /**
     * Told when what `session()` answers may have changed while the user
     * did not: ask again. Returns the stop.
     */
    onSessionChanged(handler: () => void): () => void;
    /** The network's name, as of `block` (0: the node did not say which). */
    networkName(): Promise<{ name: string; block: number }>;
    /**
     * The accounts this app has been entered as in this browser; empty
     * where the frame cannot say. Never rejects. See WHO IS SIGNED IN.
     */
    accounts(): Promise<string[]>;
    /**
     * This app's account leaves this app, done by the supervisor's frame
     * itself for the app of this page's origin: true once it is done.
     * False where the frame does not answer it or could not: the page then
     * visits the sign-in page, which asks the visitor. It never rejects.
     * The page's module for it is `account.signOut()`.
     */
    signOut(): Promise<boolean>;
    /**
     * Tells the supervisor's frame that this page is about to send the
     * visitor to the switching page for `account`, by the address whose
     * one-use value is `n`: the frame notes it for the app of this page's
     * origin, and the switching page skips its question (where the visitor
     * set "Don't ask again" for this app) only for a switch so noted. True
     * once noted; false where the frame does not answer it. Never rejects.
     * The page's module for it is `account.switchTo(name)`.
     */
    switchIntent(account: string, n: string): Promise<boolean>;
    /**
     * THE VAULT SEALS THIS APP'S DATA for `account`, under `name`: bytes in, sealed bytes out. The key is this
     * app's own for that account, made from the account's passkey, and STAYS IN THE VAULT: nothing here, and no
     * app, is ever given it. WHICH APP is the supervisor's word, from this page's origin: there is no way to name
     * another. What is sealed opens only for the same app, account and name, on any device that has the passkey.
     * At most 262,144 bytes. NOBODY IS ASKED ANYTHING: where the account's vault is locked in this browser it
     * rejects with code "locked" (keep the device's copy, try again later); "another-account": this page's host
     * does not run as `account`; "refused"; "unavailable" (no vault to ask, or a supervisor that has no such
     * call). `openSettings` (./settings.ts) is the helper built on this pair: use that for an app's settings.
     */
    seal(name: string, bytes: Uint8Array, account: string): Promise<Uint8Array>;
    /** What `seal` sealed, opened. Rejects as `seal` does; "refused" where the bytes were not sealed for this app, account and name, or were changed. */
    unseal(name: string, sealed: Uint8Array, account: string): Promise<Uint8Array>;
    /**
     * THE LOG OF WHAT THIS BROWSER SENT TO BE PUT IN A BLOCK, for `account`: every transaction the supervisor pushed
     * as that account on this device, written down before it left, with what the node answered. ONLY FOR AN APP THE
     * PERSON GAVE LEAVE: any other rejects with code "no-leave". WHICH APP is the supervisor's word, from this
     * page's origin. THE PERSON IS ASKED BY HOME, in Home's own words, the FIRST time a page of the app in Home
     * reads; the call then waits for their answer, however long they take (`onAsking` is called when it starts to
     * wait). After a "no" nothing asks again of its own accord: Home's settings have the switch, and a call made
     * with `ask: true`, WHICH A PAGE MAKES ONLY FROM THE PERSON'S PRESS on a button that says so, has Home ask once
     * more (not more often than once a minute). A page at its own address is never asked for.
     * Rows come newest first, at most `limit` (and 200), those sent before `before` (ms); `more` says there are
     * rows after the last one. TO READ ON, ask from the last row's `at` + 1 and leave out the rows you have (a row
     * is itself by `at` and `name`): two rows can be of one millisecond, and `before` bounds the time, not the row.
     * `{ at, name }`: that one row with its bytes (hex), or no row. Rejects "another-account" (this
     * page's host does not run as `account`), "refused", "unavailable" (a supervisor that has no such call).
     */
    signedLog(
        account: string,
        query?: { before?: number; limit?: number; ask?: boolean; onAsking?: () => void } | { at: number; name: string },
    ): Promise<{ rows: SignedLogRow[]; more: boolean }>;
}

export type ClientPluginSession =
    | {
          /** Who this app is entered as; null: nobody. */
          user: string | null;
          /** The accounts connected to this app, in the order connected. */
          accounts: string[];
          unavailable?: undefined;
      }
    | { unavailable: true };

/**
 * One answer of a live query: what it selects, packed (`answer`: bytes), as of `block`; `pending`: it includes what the user did and
 * the chain has not yet said; `followed`: true, the node pushes the plugin its events, so changes by others arrive by themselves;
 * false, the answer is as of the last action or navigation.
 */
export interface LiveItem {
    block: number;
    pending: boolean;
    followed: boolean;
    answer: Uint8Array;
}

export interface ClientPluginPresent {
    route: string;
    request: string;
    asker: string;
    origin: string;
}

// ---------------------------------------------------------------------
// The page's side

/** The supervisor's frame this page talks to, and what it said it answers besides calls. */
type Target = { frame: Window; origin: string; answers: string[] };

type Waiting = {
    unpack?: (bytes: Uint8Array) => unknown;
    schema?: boolean;
    resolve: (value: unknown) => void;
    reject: (error: ClientPluginError) => void;
};

const SUPERVISOR_FRAME = "iframe-supervisor";
const HOST_FRAME = "iframe-client-host";
/** How long a host-only frame that has loaded may stay silent before the legacy frame is used. */
const HOST_FRAME_QUIET_MS = 2000;
/** How long the host-only frame is waited for at all. */
const HOST_FRAME_WAIT_MS = 15000;

const connect = (packed: boolean, byteViews: boolean): ClientPlugin => {
    const channel =
        window.crypto.randomUUID?.() ?? Math.random().toString(36).slice(2);
    let state: ClientPluginState = {
        status: "starting",
        reason: "",
        user: "",
        service: window.location.hostname.split(".")[0],
        session: 0,
    };
    let lastId = 0;
    let generation = 0;
    let codec: PackedPlugin | undefined;
    let loading: Promise<PackedPlugin> | undefined;
    const waiting = new Map<number, Waiting>();
    /** This page asked the supervisor to proceed to another app's approval page: a `go` is expected. */
    let proceeding = false;
    /** When a call of this page's was last answered: for a little while after, a `go` back to the asking app is expected. */
    let answeredAt = 0;
    const handlers = new Map<string, Set<(args: any, of: ClientPluginEventOf) => void>>();
    const stateHandlers = new Set<(state: ClientPluginState) => void>();
    const sessionHandlers = new Set<(state: ClientPluginState) => void>();
    const presentHandlers = new Set<(asked: ClientPluginPresent) => void>();
    const sessionChangedHandlers = new Set<() => void>();
    /**
     * What was asked besides calls, by id: `session` and `accounts` of the
     * frame itself, `network-name` of the host behind it.
     */
    const asked = new Map<
        number,
        { of: ClientHostAnswer; answer: (payload: any) => void }
    >();
    /** The live queries this page has open, by its own number for each. `sent`: the frame was asked for it. */
    const lives = new Map<number, { onItem: (item: LiveItem) => void; onEnd?: (error?: string) => void; sent: boolean }>();
    /** The live query `id` is over, and not by this page's stop: told once. */
    const endLive = (id: number, error?: string) => {
        const query = lives.get(id);
        if (!query) return;
        lives.delete(id);
        const { onEnd } = query;
        if (onEnd) safely(() => onEnd(error));
    };
    let target: Target | undefined;
    /** Whether the frame has told this page a state yet (the one above is this page's own guess). */
    let told = false;

    const safely = (run: () => void) => {
        try {
            run();
        } catch (e) {
            console.error("client plugin: a handler threw:", e);
        }
    };

    const received = (event: MessageEvent) => {
        if (
            !target ||
            event.source !== target.frame ||
            event.origin !== target.origin ||
            !isClientPluginMessage(event.data) ||
            event.data.channel !== channel
        )
            return;
        const payload = event.data.payload;
        if (payload.kind === "state") {
            const before = state;
            state = payload.state;
            learn(state.user);
            // The session the page was talking to is over: its number
            // changed; OR the user the page was TOLD of changed while no
            // session was numbered yet (the page was attached and told
            // `starting` as one user, and before that host's first state
            // the frame says `starting` as another: both with session 0).
            // Either way what the page was told is void, and it is told
            // once: the new host's first numbered state is then not a
            // change (0 to a number, the same user).
            const over =
                (before.session !== 0 && before.session !== state.session) ||
                (told && before.user !== state.user);
            told = true;
            if (over) {
                ++generation;
                codec = undefined;
                loading = undefined;
                // What was open was asked of a session that is over.
                const ended = [...waiting.values()];
                waiting.clear();
                const error = new ClientPluginError(
                    "host",
                    "the session ended (another account, or the plugin was started again)",
                    "session-ended",
                );
                ended.forEach((w) => w.reject(error));
                // What the ended host was asked is not answered any more.
                // (`session` is the frame's own answer: it still comes.)
                for (const [id, a] of [...asked])
                    if (a.of === "network-name") {
                        asked.delete(id);
                        a.answer(undefined);
                    }
                // (The host that answered them is no longer this page's; the frame let go of them there.)
                for (const id of [...lives.keys()]) endLive(id, "the session ended (another account, or the plugin was started again)");
                sessionHandlers.forEach((h) => safely(() => h(state)));
            }
            stateHandlers.forEach((h) => safely(() => h(state)));
        } else if (payload.kind === "reply") {
            const call = waiting.get(payload.id);
            if (!call) return;
            waiting.delete(payload.id);
            if (payload.ok) {
                // (The result's byte values came beside its JSON, as bytes: each is put at its place as it came.)
                try {
                    // (An answer with none beside it is its JSON alone.)
                    if (call.unpack) {
                        if (!isBytes(payload.packed, CALL_BYTES_MAX) || payload.beside !== undefined || payload.json)
                            throw Error("Expected a packed plugin reply.");
                        call.resolve(call.unpack(payload.packed));
                    } else if (payload.packed !== undefined) throw Error("Unexpected packed plugin reply.");
                    else if (payload.beside === undefined) call.resolve(JSON.parse(payload.json));
                    else if (!isBeside(payload.beside)) throw new Error("what came with the answer is not its byte values (or is more than 8 MiB)");
                    else call.resolve(unpackBeside(payload.json, payload.beside));
                } catch (e) {
                    call.reject(new ClientPluginError("host", (e as Error).message, "unavailable"));
                }
            } else
                call.reject(
                    new ClientPluginError(
                        payload.source,
                        payload.message,
                        payload.code,
                        payload.needsUser && typeof payload.needsUser.app === "string" && typeof payload.needsUser.hop === "string" ? payload.needsUser : undefined,
                    ),
                );
            if (!call.schema) answeredAt = Date.now();
        } else if (payload.kind === "live") {
            const id = payload.id;
            const query = lives.get(id);
            if (!query) return;
            // (What is not an answer as it is carried, or is over the size one may be, ends the query here, in words.)
            if (!isLiveItem(payload)) {
                post({ action: "live-stop", id });
                return endLive(id, "what came for the live query is not an answer of one (or is more than 8 MiB)");
            }
            const { block, pending, followed, answer } = payload;
            safely(() => query.onItem({ block, pending, followed, answer }));
        } else if (payload.kind === "live-end") {
            endLive(payload.id, typeof payload.message === "string" ? payload.message : undefined);
        } else if (payload.kind === "go") {
            // THE SUPERVISOR SAYS WHERE THIS PAGE GOES NEXT (to another app's approval page after the person
            // pressed, or back to the app that asked after they decided). It came from the supervisor's frame at
            // the supervisor's origin (`onMessage`, above: nothing else is heard). Followed only by a page at
            // the top of its own host, only while one is expected (this page asked to proceed, a call of its own
            // is still open, or one was just answered: `goExpected`), and only to an app's host of this network.
            // (`waiting` is this document's own table of calls sent and not answered: another page's calls are
            // in that page's.)
            if (window.top !== window) return;
            const expected = goExpected({ proceeding, openCalls: waiting.size, answeredAt, now: Date.now() });
            proceeding = false;
            if (!expected || typeof payload.to !== "string") return;
            let to: URL;
            try {
                to = new URL(payload.to);
            } catch {
                return;
            }
            const root = window.location.host.slice(window.location.host.indexOf(".") + 1);
            if (to.protocol !== window.location.protocol || !to.host.endsWith(`.${root}`) || to.host.slice(0, -root.length - 1).includes(".")) return;
            window.location.assign(to.href);
        } else if (payload.kind === "event") {
            if (payload.session !== state.session) return;
            const deliver = (args: unknown) => {
                if (payload.session !== state.session) return;
                raiseReadFloor(payload.block);
                const of: ClientPluginEventOf = typeof payload.block === "number" ? { block: payload.block } : {};
                handlers.get(payload.name)?.forEach((h) => safely(() => h(args, of)));
            };
            if (packed) {
                const { packed: bytes, name } = payload;
                if (!isBytes(bytes, CALL_BYTES_MAX) || payload.json) return;
                const epoch = generation;
                const emit = (schema: PackedPlugin) => {
                    if (epoch === generation) deliver(schema.event(name, bytes, byteViews));
                };
                const ready = codec;
                if (ready) safely(() => emit(ready));
                else void schemaForSession().then(emit).catch(error => console.error("Invalid plugin event", error));
                return;
            }
            if (payload.packed !== undefined) return;
            deliver(JSON.parse(payload.json));
        } else if (payload.kind === "present") {
            if (payload.session !== state.session) return;
            const { route, request, asker, origin } = payload;
            presentHandlers.forEach((h) =>
                safely(() => h({ route, request, asker, origin })),
            );
        } else if (
            payload.kind === "session" ||
            payload.kind === "network-name" ||
            payload.kind === "accounts" ||
            payload.kind === "sign-out" ||
            payload.kind === "seal" ||
            payload.kind === "signed" ||
            payload.kind === "user-preferences" ||
            payload.kind === "switch-intent"
        ) {
            const a = asked.get(payload.id);
            if (a?.of !== payload.kind) return;
            // (Not an answer: the request waits on the person, and whoever asked is told so.)
            if (payload.kind === "signed" && "asking" in payload) return void a.answer(payload as never);
            asked.delete(payload.id);
            a.answer(payload);
        } else if (payload.kind === "session-changed") {
            sessionChangedHandlers.forEach((h) => safely(h));
        }
    };
    window.addEventListener("message", received);

    // The supervisor's frame, once it has said it is ready. (An empty
    // preload is the cheapest public way to wait for that.)
    const legacyFrame = (): Promise<Target> =>
        getSupervisor()
            .preLoadPlugins([])
            .then(() => {
                const element = document.getElementById(
                    SUPERVISOR_FRAME,
                ) as HTMLIFrameElement | null;
                const frame = element?.contentWindow;
                if (!element || !frame)
                    throw new Error("the supervisor's frame is gone");
                // The legacy frame is not asked for `session` or
                // `network-name`: a page that has it asks it directly.
                // It is asked for `live`, as for a call: the host behind
                // it is the same one.
                // It is asked for `accounts`: it is the same host's frame
                // code that answers (Supervisor host/frame.ts), and the
                // legacy supervisor has no call that is held to the
                // accounts of this one app in both kinds of browser.
                return {
                    frame,
                    origin: new URL(element.src).origin,
                    answers: ["accounts", "sign-out", "switch-intent", "live"],
                };
            });

    // THE FRAME. IN THE DOCK, WHERE THE DOCK CARRIES, the page's requests go
    // to the dock, WHATEVER ELSE THE PAGE USES (`dockTarget` and `opened`,
    // below). Everywhere else: a page that uses only `clientPlugin()` gets
    // the HOST-ONLY frame (`/host.html` of the supervisor's origin): the
    // host of client plugins without the legacy supervisor's startup. A
    // page that also uses the legacy supervisor (it asked for it before
    // this ran, or its frame is in the document) shares that frame, as
    // before. If the host-only frame does not say it is ready, or says it
    // speaks other messages (an older or newer supervisor), it is removed
    // and the legacy frame is used: a page never fails for it.
    // (Outside the dock, a page that asks for the legacy supervisor only
    // AFTER this ran gets both frames. It works; it pays for both. Ask for
    // the supervisor first.)
    const hostOnlyFrame = (): Promise<Target | undefined> =>
        new Promise((resolve) => {
            const origin = new URL(siblingUrl(undefined, "supervisor")).origin;
            // THE DOCK'S PAGE HOLDS ONE FRAME OF THE SUPERVISOR'S HOST FOR EVERYTHING (gofractally/psibase#2444): the
            // one it carries every app's requests to (packages/user/Home/ui/src/carry.ts). When this library is
            // used on that page (for the dock's own account), it speaks to THAT frame and makes no second one. The
            // dock made the element, under this id, and marks it when the frame said it is ready.
            const had = document.getElementById(HOST_FRAME) as HTMLIFrameElement | null;
            if (had && had.tagName === "IFRAME" && had.dataset.dock === "1" && had.src === origin + CLIENT_HOST_PAGE) {
                const began = Date.now();
                const wait = () => {
                    const frame = had.contentWindow;
                    if (had.dataset.ready === "1" && frame) {
                        let answers: string[] = [];
                        try {
                            answers = (JSON.parse(had.dataset.answers ?? "[]") as unknown[]).filter((a): a is string => typeof a === "string");
                        } catch {
                            // None said.
                        }
                        return resolve({ frame, origin, answers });
                    }
                    if (Date.now() - began > 15_000) return resolve(undefined);
                    setTimeout(wait, 50);
                };
                return wait();
            }
            const element = document.createElement("iframe");
            element.id = HOST_FRAME;
            element.src = origin + CLIENT_HOST_PAGE;
            element.style.display = "none";
            let done = false;
            const timers: ReturnType<typeof setTimeout>[] = [];
            const finish = (ready: boolean, answers: string[] = []) => {
                if (done) return;
                done = true;
                window.removeEventListener("message", heard);
                timers.forEach(clearTimeout);
                const frame = element.contentWindow;
                if (ready && frame) resolve({ frame, origin, answers });
                else {
                    element.remove();
                    resolve(undefined);
                }
            };
            const heard = (event: MessageEvent) => {
                if (
                    event.source !== element.contentWindow ||
                    event.origin !== origin ||
                    !isClientHostReady(event.data)
                )
                    return;
                const answers = event.data.answers;
                finish(
                    event.data.protocol === CLIENT_HOST_PROTOCOL,
                    Array.isArray(answers)
                        ? answers.filter((a) => typeof a === "string")
                        : [],
                );
            };
            window.addEventListener("message", heard);
            // The frame says it is ready as its script starts. A document
            // that loaded and has said nothing a while later is not it.
            element.addEventListener("load", () =>
                timers.push(setTimeout(() => finish(false), HOST_FRAME_QUIET_MS)),
            );
            element.addEventListener("error", () => finish(false));
            timers.push(setTimeout(() => finish(false), HOST_FRAME_WAIT_MS));
            const add = () => document.body.appendChild(element);
            if (document.body) add();
            else document.addEventListener("DOMContentLoaded", add);
        });

    // A SPIKE (gofractally/psibase#2444): IN THE DOCK, WHERE THE DOCK SAYS IT
    // HOLDS THE ONE SUPERVISOR FOR EVERY APP, this page makes no frame of
    // its own: its requests go to its parent, the dock, which carries them
    // to its own frame of the supervisor's host on a channel opened as
    // this app's view (packages/user/Home/ui/src/one.ts). Whether the
    // parent is the dock is the browser's word (dock.ts); that the dock
    // carries the channel is the dock's own, said from its origin. Of what
    // a page asks of the frame itself, the dock answers `session` and
    // `accounts` (the dock's account: the one account for every app there)
    // and carries `network-name` to its frame on this page's channel;
    // `sign-out` and `switch-intent` are the dock's own rounds.
    const dockTarget = async (): Promise<Target | undefined> => {
        const hello = await dock.ready;
        // (`carries`: what else this dock carries to its frame for a page, said in its hello: `seal`. An older dock says none.)
        const origin = dockOrigin();
        return hello?.supervisor && origin ? { frame: window.parent, origin, answers: ["session", "accounts", "network-name", ...(hello.carries ?? []).filter((a) => a === "seal" || a === "live" || a === "signed" || a === "packed")] } : undefined;
    };
    /** The host-only frame; for a page inside another (and only then: a page of its own waits for nothing), the dock's first. */
    const ownFrame = (): Promise<Target | undefined> => (window.parent === window ? hostOnlyFrame() : dockTarget().then((found) => found ?? hostOnlyFrame()));

    const usesLegacy = () =>
        supervisorInUse() || !!document.getElementById(SUPERVISOR_FRAME);
    // A PAGE THAT ALSO USES THE LEGACY SUPERVISOR IS CARRIED BY THE DOCK ALL THE SAME (gofractally/psibase#2931). A
    // client plugin's channel at the legacy frame knows of no role (that frame asks the dock who its page acts as
    // only for a call of the legacy kind): sharing it in the dock, the page's client plugin ran as the PERSON while
    // they acted as another account (Union Vote's motion page asks the legacy supervisor what a motion does before
    // it asks its client plugin whose union this is: it said "You are not a member" and drew no vote). So A FRAMED
    // PAGE ASKS THE DOCK FIRST, whatever else it uses, and shares the legacy frame only where the dock does not
    // carry; what the page asks of the legacy supervisor itself still goes to that frame.
    // A PAGE OF ITS OWN shares the legacy frame at once, as before: nothing is waited for there. A framed page that
    // is not in the dock waits for nothing either where the browser lists its ancestors (`dock.ready` is answered as
    // it is asked); where it lists none, the dock's silence is waited out (dock.ts), as it is for a framed page that
    // uses only its client plugin.
    const sharedFrame = (): Promise<Target> => (window.parent === window ? legacyFrame() : dockTarget().then((found) => found ?? legacyFrame()));
    const opened: Promise<void> = (
        usesLegacy()
            ? sharedFrame()
            : ownFrame().then((found) => found ?? legacyFrame())
    ).then((found) => {
        target = found;
        if (packed && !found.answers.includes("packed"))
            throw Error("This supervisor does not support packed plugin calls.");
        post(packed ? { action: "open", packed: true } : { action: "open" });
    });
    opened.catch((e) => {
        state = {
            ...state,
            status: "stale",
            reason: `the supervisor could not be reached: ${e?.message ?? e}`,
        };
        stateHandlers.forEach((h) => safely(() => h(state)));
    });

    const post = (
        request:
            | { action: "open"; packed?: true }
            | { action: "schema"; id: number }
            | { action: "call"; id: number; method: string; args: Uint8Array; as?: string; beside?: never }
            | { action: "close" }
            | { action: "call"; id: number; method: string; args: string; as?: string; beside?: Beside }
            | { action: "live"; id: number; query: Uint8Array }
            | { action: "live-stop"; id: number }
            | { action: "session"; id: number }
            | { action: "network-name"; id: number }
            | { action: "accounts"; id: number }
            | { action: "sign-out"; id: number }
            | { action: "switch-intent"; id: number; account: string; n: string }
            | { action: "seal" | "unseal"; id: number; name: string; data: string | Uint8Array; as: string }
            | { action: "signed"; id: number; as: string; before?: number; limit?: number; at?: number; name?: string; ask?: true }
            | { action: "user-preferences"; id: number }
            | { action: "proceed"; hop: string },
    ) =>
        target!.frame.postMessage(
            { type: CLIENT_PLUGIN_REQUEST, channel, ...request },
            target!.origin,
            // (A call's byte values are handed over, not copied: they are this library's own copies.)
            request.action !== "call" ? [] :
                typeof request.args === "string" ? transferOfBeside(request.beside) :
                    [request.args.buffer as ArrayBuffer],
        );

    window.addEventListener("pagehide", () => {
        if (target) post({ action: "close" });
    });

    const sendPacked = <T>(request: {action: "schema"} | {action: "call"; method: string; args: Uint8Array; as?: string},
        unpack: (bytes: Uint8Array) => T): Promise<T> => new Promise((resolve, reject) => {
        const id = ++lastId;
        waiting.set(id, {schema: request.action === "schema", unpack, resolve: value => resolve(value as T), reject});
        try {
            post({...request, id});
        } catch (e) {
            waiting.delete(id);
            reject(new ClientPluginError("host", (e as Error).message, "unavailable"));
        }
    });

    // A single in-flight schema request for this host session. Ended sessions
    // invalidate it along with calls so stale methods cannot reach a new user.
    function schemaForSession(): Promise<PackedPlugin> {
        if (loading) return loading;
        const epoch = generation;
        loading = opened.then(() => {
            if (epoch !== generation) throw new ClientPluginError("host", "The plugin session ended.", "session-ended");
            return sendPacked({action: "schema"}, packedPlugin);
        }).then(schema => {
            if (epoch !== generation) throw new ClientPluginError("host", "The plugin session ended.", "session-ended");
            return codec = schema;
        }).catch(error => {
            if (epoch === generation) loading = undefined;
            throw error instanceof ClientPluginError ? error : new ClientPluginError("host", error.message, "unavailable");
        });
        return loading;
    }
    async function packedCall(method: string, args: object = {}, as?: string) {
        const epoch = generation;
        // Never retain the caller's mutable data over a schema fetch. Once
        // loaded we can encode synchronously, without a snapshot or copy.
        const snapshot = codec ? args : structuredClone(args);
        const schema = codec ?? await schemaForSession();
        if (epoch !== generation) throw new ClientPluginError("host", "The plugin session ended.", "session-ended");
        let bytes: Uint8Array, binary: boolean;
        try {
            binary = byteViews || binaryArguments(snapshot);
            bytes = schema.encode(method, snapshot);
            if (bytes.length > CALL_BYTES_MAX) throw Error("The packed arguments exceed 8 MiB.");
        } catch (e) {
            throw new ClientPluginError("host", (e as Error).message, "bad-arguments");
        }
        return sendPacked({action: "call", method, args: bytes, ...(as === undefined ? {} : {as})},
            result => schema.decode(method, result, binary));
    }

    const call = (method: string, args?: object, as?: string): Promise<unknown> =>
        packed ? packedCall(method, args, as) :
        new Promise((resolve, reject) => {
            const id = ++lastId;
            // THE ARGUMENTS AS THEY ARE NOW: their JSON, and every `Uint8Array` among them BESIDE it, as bytes.
            let packed: ReturnType<typeof packBeside>;
            try {
                packed = packBeside(args ?? {});
            } catch (e) {
                return reject(new ClientPluginError("host", (e as Error).message, "bad-arguments"));
            }
            opened.then(
                () => {
                    waiting.set(id, { resolve, reject });
                    post({
                        action: "call",
                        id,
                        method,
                        args: packed.json,
                        // (Only a call that gives byte values says so: one that gives none is the message it was.)
                        ...(packed.beside.bytes.length ? { beside: packed.beside } : {}),
                        ...(as === undefined ? {} : { as }),
                    });
                },
                (e) =>
                    reject(
                        new ClientPluginError(
                            "host",
                            `the supervisor could not be reached: ${e?.message ?? e}`,
                            "unavailable",
                        ),
                    ),
            );
        });

    const live = (prepared: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void): (() => void) => {
        const id = ++lastId;
        const query = { onItem, onEnd, sent: false };
        lives.set(id, query);
        const fits = isBytes(prepared, LIVE_QUERY_MAX_BYTES);
        // (The bytes as they are now: what the caller does with its array afterwards changes nothing.)
        const bytes = fits ? prepared.slice() : undefined;
        opened.then(
            () => {
                // (Stopped before the frame was there: nothing is asked.)
                if (lives.get(id) !== query) return;
                if (!bytes) return endLive(id, `a live query is bytes, at most ${LIVE_QUERY_MAX_BYTES} of them`);
                if (!target!.answers.includes("live")) return endLive(id, "this supervisor has no live queries");
                query.sent = true;
                post({ action: "live", id, query: bytes });
            },
            (e) => endLive(id, `the supervisor could not be reached: ${e?.message ?? e}`),
        );
        return () => {
            if (lives.get(id) !== query) return;
            lives.delete(id);
            if (query.sent) post({ action: "live-stop", id });
        };
    };

    /**
     * One request to the frame itself, if it said it answers such; the
     * answer's payload, or undefined: it does not, or cannot be reached.
     */
    const ask = <P>(action: Exclude<ClientHostAnswer, "seal" | "intro-ticket" | "key-rows" | "live" | "signed" | "packed">, more: { account: string; n: string } | undefined = undefined): Promise<P | undefined> =>
        opened.then(
            () =>
                new Promise<P | undefined>((resolve) => {
                    if (!target!.answers.includes(action))
                        return resolve(undefined);
                    const id = ++lastId;
                    asked.set(id, { of: action, answer: resolve });
                    if (action === "switch-intent") post({ action, id, account: more?.account ?? "", n: more?.n ?? "" });
                    else post({ action, id });
                }),
            () => undefined,
        );

    /**
     * THE SIGNED-IN ACCOUNT'S PREFERENCES ON A DEVICE THAT HAS NONE OF THEM (preferences.ts): a page at its own
     * address (under the dock, the dock says them) asks its supervisor's frame once for an account, and what comes
     * is kept for every page of the network here. This page's first picture may be the device's own scheme; the
     * pages after it are right from their first script. Nobody is asked anything.
     */
    const learnt = new Set<string>();
    const learn = (user: string) => {
        if (!user || learnt.has(user) || !lacksPreferences(user)) return;
        learnt.add(user);
        void ask<{ ok?: unknown; preferences?: unknown }>("user-preferences").then((answer) => {
            if (answer?.ok === true && state.user === user) learnPreferences(user, answer.preferences);
        });
    };

    const toHex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
    const fromHex = (hex: string) => {
        if (hex.length % 2 || /[^0-9a-f]/.test(hex)) throw new ClientPluginError("host", "the vault's answer is not bytes", "unavailable");
        const out = new Uint8Array(hex.length / 2);
        for (let i = 0; i < out.length; ++i) out[i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
        return out;
    };
    /** How long the vault is waited for: it asks nobody, so an answer is quick or there is none. */
    const SEAL_WAIT_MS = 45_000;
    const sealing = (action: "seal" | "unseal", name: string, bytes: Uint8Array, account: string): Promise<Uint8Array> =>
        opened.then(
            () =>
                new Promise<Uint8Array>((resolve, reject) => {
                    if (!target!.answers.includes("seal")) return reject(new ClientPluginError("host", "this supervisor has no call that seals an app's data", "unavailable"));
                    const id = ++lastId;
                    const timer = setTimeout(() => {
                        asked.delete(id);
                        reject(new ClientPluginError("host", "the vault did not answer", "unavailable"));
                    }, SEAL_WAIT_MS);
                    asked.set(id, {
                        of: "seal",
                        answer: (payload: { ok?: unknown; data?: unknown; code?: ClientPluginErrorCode; message?: unknown } | undefined) => {
                            clearTimeout(timer);
                            try {
                                if (payload?.ok === true && byteViews && payload.data instanceof Uint8Array) resolve(payload.data);
                                else if (payload?.ok === true && !byteViews && typeof payload.data === "string") resolve(fromHex(payload.data));
                                else reject(new ClientPluginError("host", typeof payload?.message === "string" ? payload.message : "not done", payload?.code ?? "unavailable"));
                            } catch (e) {
                                reject(e as ClientPluginError);
                            }
                        },
                    });
                    post({ action, id, name, data: byteViews ? bytes : toHex(bytes), as: account });
                }),
            (e) => {
                throw new ClientPluginError("host", `the supervisor could not be reached: ${e?.message ?? e}`, "unavailable");
            },
        );

    /** How long the supervisor is waited for when it reads the log. Once it says the person is being asked, it is waited for without end: it answers when they do. */
    const SIGNED_WAIT_MS = 20_000;
    const signedLog = (account: string, query: { before?: number; limit?: number; ask?: boolean; onAsking?: () => void } | { at: number; name: string } = {}): Promise<{ rows: SignedLogRow[]; more: boolean }> =>
        opened.then(
            () =>
                new Promise<{ rows: SignedLogRow[]; more: boolean }>((resolve, reject) => {
                    if (!target!.answers.includes("signed")) return reject(new ClientPluginError("host", "this supervisor has no call that reads the log of what was sent", "unavailable"));
                    const id = ++lastId;
                    const timer = setTimeout(() => {
                        asked.delete(id);
                        reject(new ClientPluginError("host", "the supervisor did not answer", "unavailable"));
                    }, SIGNED_WAIT_MS);
                    asked.set(id, {
                        of: "signed",
                        answer: (payload: { ok?: unknown; rows?: unknown; more?: unknown; code?: ClientPluginErrorCode; message?: unknown; asking?: unknown } | undefined) => {
                            clearTimeout(timer);
                            if (payload?.asking === true) {
                                try {
                                    if (!("at" in query)) query.onAsking?.();
                                } catch {
                                    /* the page's own function: its fault is not the call's */
                                }
                                return;
                            }
                            if (payload?.ok === true && Array.isArray(payload.rows)) resolve({ rows: payload.rows as SignedLogRow[], more: payload.more === true });
                            else reject(new ClientPluginError("host", typeof payload?.message === "string" ? payload.message : "not read", payload?.code ?? "unavailable"));
                        },
                    });
                    post("at" in query ? { action: "signed", id, as: account, at: query.at, name: query.name } : { action: "signed", id, as: account, ...(query.before === undefined ? {} : { before: query.before }), ...(query.limit === undefined ? {} : { limit: query.limit }), ...(query.ask === true ? { ask: true as const } : {}) });
                }),
            (e) => {
                throw new ClientPluginError("host", `the supervisor could not be reached: ${e?.message ?? e}`, "unavailable");
            },
        );

    const listen = <T>(set: Set<T>, handler: T) => {
        set.add(handler);
        return () => void set.delete(handler);
    };

    return {
        call: ((method: string, args?: object) =>
            call(method, args)) as ClientPlugin["call"],
        callAs: ((account: string | null, method: string, args?: object) =>
            call(method, args, account ?? "")) as ClientPlugin["callAs"],
        attempt: ((method: string, args?: object) =>
            call(method, args).then(
                (value) => ({ ok: true, value }),
                (error) => ({ ok: false, error }),
            )) as ClientPlugin["attempt"],
        on: (event, handler) => {
            let set = handlers.get(event);
            if (!set) handlers.set(event, (set = new Set()));
            return listen(set, handler);
        },
        live,
        state: () => state,
        onState: (handler) => {
            safely(() => handler(state));
            return listen(stateHandlers, handler);
        },
        onSession: (handler) => listen(sessionHandlers, handler),
        onPresent: (handler) => listen(presentHandlers, handler),
        proceed: (need) => {
            if (!need || typeof need.hop !== "string") return;
            proceeding = true;
            post({ action: "proceed", hop: need.hop });
        },
        session: async () => {
            const answer = await ask<
                | { user: string | null; accounts: string[]; unavailable?: undefined }
                | { unavailable: true }
            >("session");
            if (!answer || answer.unavailable) return { unavailable: true };
            return { user: answer.user, accounts: [...answer.accounts] };
        },
        onSessionChanged: (handler) => listen(sessionChangedHandlers, handler),
        accounts: async () => {
            const answer = await ask<{ accounts: unknown }>("accounts");
            const names = Array.isArray(answer?.accounts) ? answer.accounts : [];
            return names.filter((name): name is string => typeof name === "string");
        },
        signOut: async () => {
            const answer = await ask<{ done: unknown }>("sign-out");
            return answer?.done === true;
        },
        switchIntent: async (account, n) => {
            const answer = await ask<{ noted: unknown }>("switch-intent", { account, n });
            return answer?.noted === true;
        },
        seal: (name, bytes, account) => sealing("seal", name, bytes, account),
        unseal: (name, sealed, account) => sealing("unseal", name, sealed, account),
        signedLog,
        networkName: async () => {
            const answer = await ask<
                | { ok: true; name: string; block: number }
                | { ok: false; message: string }
            >("network-name");
            if (answer?.ok) return { name: answer.name, block: answer.block };
            throw new ClientPluginError(
                "host",
                answer?.message ??
                    "the network's name is not answered by this supervisor frame",
                "unavailable",
            );
        },
    };
};

let connected: ClientPlugin | undefined;
let packedConnection = false;
let binaryConnection = false;

/**
 * This page's app's client plugin. One connection per page, made when
 * first asked for; every call of this returns the same one.
 */
export const clientPlugin = <
    M extends MethodMap = MethodMap,
    E extends EventMap = EventMap,
>(options?: { transport: "pssz"; bytes?: "binary" }): ClientPlugin<M, E> => {
    if (options?.transport === "pssz") {
        if (connected && !packedConnection) throw Error("Select PSSZ on the first clientPlugin call.");
        if (options.bytes === "binary") {
            if (connected && !binaryConnection) throw Error("Select binary results on the first clientPlugin call.");
            binaryConnection = true;
        }
        packedConnection = true;
    }
    return (connected ??= connect(packedConnection, binaryConnection)) as unknown as ClientPlugin<M, E>;
};
