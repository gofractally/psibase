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

import {
    CLIENT_HOST_PAGE,
    CLIENT_HOST_PROTOCOL,
    CLIENT_PLUGIN_REQUEST,
    type ClientPluginErrorCode,
    type ClientPluginState,
    isClientHostReady,
    isClientPluginMessage,
} from "./messaging/client-plugin";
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
    /**
     * Told when the plugin asks for this app's view, to decide a request
     * only this app can explain (another app asks for the user's data
     * here). `route` and `request` are the plugin's; `asker` is the app
     * whose plugin asked and `origin` the app whose page started it, as
     * the supervisor recorded them. The page shows the request from what
     * its plugin answers about `request` and tells the plugin the decision.
     */
    onPresent(handler: (asked: ClientPluginPresent) => void): () => void;
}

export interface ClientPluginPresent {
    route: string;
    request: string;
    asker: string;
    origin: string;
}

// ---------------------------------------------------------------------
// The page's side

type Waiting = {
    resolve: (value: unknown) => void;
    reject: (error: ClientPluginError) => void;
};

const SUPERVISOR_FRAME = "iframe-supervisor";
const HOST_FRAME = "iframe-client-host";
/** How long a host-only frame that has loaded may stay silent before the legacy frame is used. */
const HOST_FRAME_QUIET_MS = 2000;
/** How long the host-only frame is waited for at all. */
const HOST_FRAME_WAIT_MS = 15000;

const connect = (): ClientPlugin => {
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
    const presentHandlers = new Set<(asked: ClientPluginPresent) => void>();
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
        } else if (payload.kind === "present") {
            if (payload.session !== state.session) return;
            const { route, request, asker, origin } = payload;
            presentHandlers.forEach((h) =>
                safely(() => h({ route, request, asker, origin })),
            );
        }
    };
    window.addEventListener("message", received);

    // The supervisor's frame, once it has said it is ready. (An empty
    // preload is the cheapest public way to wait for that.)
    const legacyFrame = (): Promise<{ frame: Window; origin: string }> =>
        getSupervisor()
            .preLoadPlugins([])
            .then(() => {
                const element = document.getElementById(
                    SUPERVISOR_FRAME,
                ) as HTMLIFrameElement | null;
                const frame = element?.contentWindow;
                if (!element || !frame)
                    throw new Error("the supervisor's frame is gone");
                return { frame, origin: new URL(element.src).origin };
            });

    // THE FRAME. A page that uses only `clientPlugin()` gets the HOST-ONLY
    // frame (`/host.html` of the supervisor's origin): the host of client
    // plugins without the legacy supervisor's startup. A page that also
    // uses the legacy supervisor (it asked for it before this ran, or its
    // frame is in the document) shares that frame, as before. If the
    // host-only frame does not say it is ready, or says it speaks other
    // messages (an older or newer supervisor), it is removed and the legacy
    // frame is used: a page never fails for it.
    // (A page that asks for the legacy supervisor only AFTER this ran gets
    // both frames. It works; it pays for both. Ask for the supervisor
    // first.)
    const hostOnlyFrame = (): Promise<
        { frame: Window; origin: string } | undefined
    > =>
        new Promise((resolve) => {
            const origin = new URL(siblingUrl(undefined, "supervisor")).origin;
            const element = document.createElement("iframe");
            element.id = HOST_FRAME;
            element.src = origin + CLIENT_HOST_PAGE;
            element.style.display = "none";
            let done = false;
            const timers: ReturnType<typeof setTimeout>[] = [];
            const finish = (ready: boolean) => {
                if (done) return;
                done = true;
                window.removeEventListener("message", heard);
                timers.forEach(clearTimeout);
                const frame = element.contentWindow;
                if (ready && frame) resolve({ frame, origin });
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
                finish(event.data.protocol === CLIENT_HOST_PROTOCOL);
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

    const usesLegacy = () =>
        supervisorInUse() || !!document.getElementById(SUPERVISOR_FRAME);
    const opened: Promise<void> = (
        usesLegacy()
            ? legacyFrame()
            : hostOnlyFrame().then((found) => found ?? legacyFrame())
    ).then((found) => {
        target = found;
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
        onPresent: (handler) => listen(presentHandlers, handler),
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
