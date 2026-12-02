// The view API of an app's CLIENT PLUGIN (`/client-plugin.wasm`).
//
// A client plugin is the app's client side: its state, its logic, its
// commands. It runs under the supervisor (in a browser) or under `clpsi`
// (in a terminal); the same bytes in both. A web page is a VIEW of it: it
// draws what the plugin answers and tells the plugin what the user did.
// This file is everything a view has:
//
//     const tokens = clientPlugin<Tokens2Methods, Tokens2Events>();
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
//   - Arguments and results are JSON, typed by the plugin's schema. The
//     supervisor converts to and from the plugin's packed form; a page
//     never packs anything.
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
//   - A reload of the page starts the plugin again: its tables are read
//     again from the node; what it keeps on the device (its persistent
//     tables) is still there; what it kept only in memory (for example a
//     list of the commands given in this session) is not.
//   - Several tabs (PROTOTYPE): each tab has its own host, its own start
//     of the plugin and its own socket. They agree because each follows
//     the chain, and they share the plugin's persistent tables; they do
//     not share what is only in memory, and an event emitted in one tab is
//     not seen in another. (The design's end state is one host per user,
//     shared by that user's tabs.)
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
//   In JSON: bytes are hex text, 64-bit integers that do not fit a JS
//   number are text, an absent optional is `null`.

import { getSupervisor } from "./supervisor";

// ---------------------------------------------------------------------
// What a view sees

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
    | "unavailable";

/** Why a call gave no result. */
export class ClientPluginError extends Error {
    constructor(
        /** "plugin": the plugin said no. "host": no answer could be had. */
        readonly source: "plugin" | "host",
        message: string,
        /** Set when `source` is "host". */
        readonly code?: ClientPluginErrorCode,
    ) {
        super(message);
        this.name = "ClientPluginError";
    }
}

/** A plugin's methods: for each, its arguments by name and its result. */
export type MethodMap = Record<string, { args: object; result: unknown }>;
/** A plugin's events: for each, its arguments by name. */
export type EventMap = Record<string, object>;

export type Attempt<T> =
    | { ok: true; value: T }
    | { ok: false; error: ClientPluginError };

/** A method with no parameters may be called without arguments. */
type ArgsOf<A> = keyof A extends never ? [args?: A] : [args: A];

export interface ClientPlugin<
    M extends MethodMap = MethodMap,
    E extends EventMap = EventMap,
> {
    /** One request; its result, or a `ClientPluginError` thrown. */
    call<K extends keyof M & string>(
        method: K,
        ...args: ArgsOf<M[K]["args"]>
    ): Promise<M[K]["result"]>;
    /** The same, with the failure as a value. Never rejects. */
    attempt<K extends keyof M & string>(
        method: K,
        ...args: ArgsOf<M[K]["args"]>
    ): Promise<Attempt<M[K]["result"]>>;
    /** Each `event` the plugin emits from now on. Returns the stop. */
    on<K extends keyof E & string>(
        event: K,
        handler: (args: E[K]) => void,
    ): () => void;
    /** The state as it is now. */
    state(): ClientPluginState;
    /** The state now (at once) and at each change. Returns the stop. */
    onState(handler: (state: ClientPluginState) => void): () => void;
    /**
     * Told when the session the page was talking to is over and another
     * began: what the page read is void. Returns the stop.
     */
    onSession(handler: (state: ClientPluginState) => void): () => void;
}

// ---------------------------------------------------------------------
// The messages between a page and the supervisor's frame. A UI does not
// use these; the supervisor's side is Supervisor/ui/src/client-plugin/.

export const CLIENT_PLUGIN_REQUEST = "CLIENT_PLUGIN_REQUEST" as const;
export const CLIENT_PLUGIN_MESSAGE = "CLIENT_PLUGIN_MESSAGE" as const;

/**
 * Page to supervisor. `channel` names this page's connection (one per page
 * load); it names no service: the supervisor reads the app from the
 * origin of the window that posted.
 * - `open`: start (or join) this app's plugin and tell me its state and
 *   events from now on;
 * - `call`: `args` is the JSON text of the arguments; answered by a
 *   `reply` with the same `id`;
 * - `close`: nothing more for this channel.
 */
export type ClientPluginRequest = {
    type: typeof CLIENT_PLUGIN_REQUEST;
    channel: string;
} & (
    | { action: "open" }
    | { action: "call"; id: number; method: string; args: string }
    | { action: "close" }
);

/** Supervisor to page. `json` is JSON text. */
export type ClientPluginPayload =
    | { kind: "state"; state: ClientPluginState }
    | { kind: "reply"; id: number; ok: true; json: string }
    | {
          kind: "reply";
          id: number;
          ok: false;
          source: "plugin" | "host";
          code?: ClientPluginErrorCode;
          message: string;
      }
    | { kind: "event"; session: number; name: string; json: string };

export interface ClientPluginMessage {
    type: typeof CLIENT_PLUGIN_MESSAGE;
    channel: string;
    payload: ClientPluginPayload;
}

export const isClientPluginRequest = (data: any): data is ClientPluginRequest =>
    !!data &&
    data.type === CLIENT_PLUGIN_REQUEST &&
    typeof data.channel === "string" &&
    (data.action === "open" ||
        data.action === "close" ||
        (data.action === "call" &&
            typeof data.id === "number" &&
            typeof data.method === "string" &&
            typeof data.args === "string"));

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

// ---------------------------------------------------------------------
// The page's side

type Waiting = {
    resolve: (value: unknown) => void;
    reject: (error: ClientPluginError) => void;
};

const SUPERVISOR_FRAME = "iframe-supervisor";

const connect = (): ClientPlugin => {
    const supervisor = getSupervisor();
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
    const waiting = new Map<number, Waiting>();
    const handlers = new Map<string, Set<(args: any) => void>>();
    const stateHandlers = new Set<(state: ClientPluginState) => void>();
    const sessionHandlers = new Set<(state: ClientPluginState) => void>();
    let target: { frame: Window; origin: string } | undefined;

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
            if (before.session !== 0 && before.session !== state.session) {
                // What was open was asked of a session that is over.
                const ended = [...waiting.values()];
                waiting.clear();
                const error = new ClientPluginError(
                    "host",
                    "the session ended (another account, or the plugin was started again)",
                    "session-ended",
                );
                ended.forEach((w) => w.reject(error));
                sessionHandlers.forEach((h) => safely(() => h(state)));
            }
            stateHandlers.forEach((h) => safely(() => h(state)));
        } else if (payload.kind === "reply") {
            const asked = waiting.get(payload.id);
            if (!asked) return;
            waiting.delete(payload.id);
            if (payload.ok) asked.resolve(JSON.parse(payload.json));
            else
                asked.reject(
                    new ClientPluginError(
                        payload.source,
                        payload.message,
                        payload.code,
                    ),
                );
        } else if (payload.kind === "event") {
            if (payload.session !== state.session) return;
            const args = JSON.parse(payload.json);
            handlers.get(payload.name)?.forEach((h) => safely(() => h(args)));
        }
    };
    window.addEventListener("message", received);

    // The supervisor's frame, once it has said it is ready. (An empty
    // preload is the cheapest public way to wait for that.)
    const opened: Promise<void> = supervisor.preLoadPlugins([]).then(() => {
        const frame = (
            document.getElementById(SUPERVISOR_FRAME) as HTMLIFrameElement | null
        )?.contentWindow;
        if (!frame) throw new Error("the supervisor's frame is gone");
        const origin = new URL(
            (document.getElementById(SUPERVISOR_FRAME) as HTMLIFrameElement).src,
        ).origin;
        target = { frame, origin };
        post({ action: "open" });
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
            | { action: "open" }
            | { action: "close" }
            | { action: "call"; id: number; method: string; args: string },
    ) =>
        target!.frame.postMessage(
            { type: CLIENT_PLUGIN_REQUEST, channel, ...request },
            target!.origin,
        );

    window.addEventListener("pagehide", () => {
        if (target) post({ action: "close" });
    });

    const call = (method: string, args?: object): Promise<unknown> =>
        new Promise((resolve, reject) => {
            const id = ++lastId;
            opened.then(
                () => {
                    waiting.set(id, { resolve, reject });
                    post({
                        action: "call",
                        id,
                        method,
                        args: JSON.stringify(args ?? {}),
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

    const listen = <T>(set: Set<T>, handler: T) => {
        set.add(handler);
        return () => void set.delete(handler);
    };

    return {
        call: call as ClientPlugin["call"],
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
        state: () => state,
        onState: (handler) => {
            safely(() => handler(state));
            return listen(stateHandlers, handler);
        },
        onSession: (handler) => listen(sessionHandlers, handler),
    };
};

let connected: ClientPlugin | undefined;

/**
 * This page's app's client plugin. One connection per page, made when
 * first asked for; every call of this returns the same one.
 */
export const clientPlugin = <
    M extends MethodMap = MethodMap,
    E extends EventMap = EventMap,
>(): ClientPlugin<M, E> =>
    (connected ??= connect()) as unknown as ClientPlugin<M, E>;
