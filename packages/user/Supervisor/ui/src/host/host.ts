// The HOST of client plugins in a browser: what rust/clpsi/src/driver.rs is
// in a terminal. One `ClientHost` is ONE USER on one network: one broker
// (`supervisor.wasm`), one start of each app's `/client-plugin.wasm`, one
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
//   vouch, unvouch   the host's record of a standing permission the user
//                    gave in the granting app's own page (vouches.ts)
//   load_fuel        the broker asks for the fuel app's plugin (and the
//                    wallet's, which it calls) before a transaction
//   table_*          the plugin's persistent tables (tables.ts)
//   sleep, present, dismiss, ask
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
import { Broker, type HostCall, type Outcome } from "./broker";
import { type ConsentStores, type Evidence, FUEL_APP, WALLET_APP, checkSubmit, denied, readAutoFill } from "./consent";
import { readVerifiers } from "./verifiers";
import { type EventSocket, type EventSocketDeps, PREPARED_MS, type SocketState, createEventSocket, failure } from "./events";
import type { Page, TableStore, Write } from "./tables";
import type { VouchStore } from "./vouches";
import type { SubscribedStore } from "./subscribed";
import { compilePlugin, startPlugin } from "./wasm-module";

// What a page is told. (The same shapes as common-lib's client-plugin.ts.)
export type HostStatus = "starting" | "live" | "stale" | "not live";
export type HostState = { status: HostStatus; reason: string; user: string; service: string; session: number };
export type HostErrorCode = "bad-arguments" | "no-method" | "timeout" | "session-ended" | "another-account" | "unavailable";
export type Payload =
    | { kind: "state"; state: HostState }
    | { kind: "reply"; id: number; ok: true; json: string }
    | { kind: "reply"; id: number; ok: false; source: "plugin" | "host"; code?: HostErrorCode; message: string }
    | { kind: "event"; session: number; name: string; json: string }
    /** The app's plugin asks for its view on `route`, for the request `request`. */
    | { kind: "present"; session: number; route: string; request: string; asker: string; origin: string }
    /** The frame's own answers (frame.ts): who the app is entered as and the accounts connected to it, read now. */
    | { kind: "session"; id: number; user: string | null; accounts: string[] }
    | { kind: "session"; id: number; unavailable: true }
    /** The frame's own answer (frame.ts, accounts-of.ts): the accounts the page's app has been entered as in this browser. */
    | { kind: "accounts"; id: number; accounts: string[] }
    /** The frame's own answer (frame.ts, sign-out.ts): whether the page's app was logged out here. */
    | { kind: "sign-out"; id: number; done: boolean }
    /** The frame's own answer (frame.ts, ../asked-list.ts): whether the page's switch was noted for the switching page. */
    | { kind: "switch-intent"; id: number; noted: boolean }
    | { kind: "session-changed" }
    /** The network's name as of `block` (0: the node did not say which). */
    | { kind: "network-name"; id: number; ok: true; name: string; block: number }
    | { kind: "network-name"; id: number; ok: false; message: string };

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
export type Channel = { app: string; send(payload: Payload): void };

/** An answer's bytes with the block the node says they are as of (`block` 0: it did not say; `id` "" where only the number is known). */
export type Stamped = { body: Uint8Array; block: number; id?: string };
/**
 * What became of a transaction that was applied: its id (the key store does
 * not say it: "") and the block it is IN, which is the node's own word
 * (`Psibase-In-Block` of the push's reply, which waits for application) or
 * is not said (0): a block is never guessed.
 */
export type Submitted = {
    id: string;
    block?: number;
    /**
     * The block the session reads from afterwards: `block`, or, where the
     * node named none, the reply's stamp: the write is in the state as of
     * that block.
     */
    floor?: number;
};
/** How often an answer of too early a block is asked for again, and how long apart: about 10 s in all (clpsi's `ASK_AGAIN`). Then it is given as it is. */
export const ASK_AGAIN = { times: 34, ms: 300 };

export type TxAction = { service: string; method: string; /** packed arguments */ data: Uint8Array };
export type SubmitRequest = {
    actions: TxAction[];
    /** The user is asked first (the broker's decision). */
    confirm: boolean;
    /** The plugin that submits, and the app whose view started it (the broker's word). */
    app: string;
    origin: string;
    /** The service whose plugin vouched with a standing permission (the broker's word); none: not under one. */
    under: string | undefined;
    /** How many leading actions the broker obtained from the fuel app's plugin (the broker's word). */
    fuel: number;
    /**
     * The evidence the plugin's `submit_with` carries (the broker's
     * `Submit.evidence`), in its order; absent: none. The plugin's bytes:
     * nothing here reads a claim or a proof.
     */
    evidence?: Evidence[];
    /**
     * The page whose call this transaction answers, as THE HOST knows it
     * (not the broker): the one channel of `origin`'s app with a call open.
     * Whoever signs, signs for this page and for no other.
     */
    channel: Channel;
};

export type HostDeps = {
    /** "": nobody is signed in; plugins then answer what is public. */
    user: string;
    /** The chain's id, hex. */
    chain: string;
    /** The user's token as it is now (it is replaced when the node refuses it). */
    token(): string | undefined;
    /** Numbers this host among those a page may have talked to. */
    session: number;
    /** `supervisor.wasm`, compiled. Asked for when the first plugin is (or before), so that both are on their way at once. */
    broker(): Promise<WebAssembly.Module>;
    /** The app's `/client-plugin.wasm`; nothing if it has none. */
    loadPlugin(app: string): Promise<WebAssembly.Module | Response | undefined>;
    /** POSTs `body` to the app's query endpoint as the user: the answer's bytes. Rejects with a failure's text. */
    query(app: string, contentType: string, body: Uint8Array): Promise<Uint8Array>;
    /**
     * The same as the user, with the block the node says the answer is as
     * of (`Psibase-Block`, `Psibase-Block-Id`): what a plugin's `read` and
     * `read_at` are answered from. A refusal of the sign-in is told as for
     * `query`.
     */
    read(app: string, contentType: string, body: Uint8Array): Promise<Stamped>;
    /** The host's OWN question, stamped the same way; a refusal of it does not put the user's sign-in in doubt. */
    stamped(app: string, contentType: string, body: Uint8Array): Promise<Stamped>;
    /** The block the node's head is at now: the stamp of the cheapest answer there is. 0: it could not be learned. */
    headStamp(): Promise<number>;
    /** Signs and pushes; resolves when APPLIED, with the block it was applied in where the node said. Rejects with a failure's text. */
    submit(request: SubmitRequest): Promise<Submitted>;
    socket: Omit<EventSocketDeps, "token" | "setTimeout">;
    tables: TableStore;
    /** The host's record of standing permissions it saw the user give. */
    vouches: VouchStore;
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
/** `psibase_client_plugin::stamp::Stamped` as the broker reads it: the bytes in hex, the block if the node said one. */
const stampedJson = (answer: Stamped) => ({ body: toHex(answer.body), block: answer.block > 0 ? { number: answer.block, id: answer.id ?? "" } : null });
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
 * single hyphens, not ending with a hyphen, 10 at most. Above all it has no "/":
 * a module's address is its app's name, or that with "/view", and nothing
 * else may read as either. A name beginning "x-" is a node-local service
 * (one operator's node, not the chain): no client plugin is loaded from one.
 */
export const validApp = (name: string) => name.length <= 10 && /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/.test(name) && !name.startsWith("x-");

/**
 * The page a transaction is signed for: the one whose OWN call, still open,
 * is at the root of the chain the broker says the transaction belongs to
 * (`root`: the number the host itself got when that page's call entered the
 * broker). Or why there is none (a sentence): no page's call is at its root
 * (a plugin acting of its own accord, from an event or a timer), that call
 * is no longer open, or its page is not of the app the broker names as the
 * origin. The host knows which page made which call without the broker.
 */
export const pageThatAsked = (open: ReadonlyMap<number, { channel: Channel }>, root: number, origin: string): Channel | string => {
    if (!root) return `no page asked for this transaction`;
    const asked = open.get(root);
    if (!asked) return `the call this transaction answers is no longer open`;
    if (asked.channel.app !== origin) return `a page of ${asked.channel.app} asked, and the transaction is said to start at ${origin}`;
    return asked.channel;
};

type Sub = { call: number; app: string; answered: number | undefined; head: boolean };
type Open = { channel: Channel; id: number };

export class ClientHost {
    private broker: Broker | undefined;
    private starting: Promise<void> | undefined;
    private plugins = new Map<string, Promise<boolean>>();
    private channels = new Set<Channel>();
    /** A page's open calls, by the broker's request number. */
    private open = new Map<number, Open>();
    private subs = new Map<number, Sub>();
    private nextSub = 0;
    private socket: EventSocket | undefined;
    private socketState: SocketState | undefined;
    private head = 0;
    private timer: unknown;
    private timerAt = 0;
    private ended = false;
    /** The apps whose list of verify services is being read for the broker now (the host call `verifiers`). */
    private listing = new Set<string>();
    /** The apps whose plugin has subscribed to its service in this host. */
    private subscribers = new Set<string>();
    /** Subscriptions that came to nothing, by app: how many, and when last. */
    private failedSubs = new Map<string, { count: number; at: number }>();
    /** The network's name and the block it is as of: asked once, and again after the socket is made again. */
    private network: Promise<{ name: string; block: number }> | undefined;
    private deps: HostDeps;

    constructor(deps: HostDeps) {
        this.deps = deps;
    }

    // ----------------------------------------------------------- pages

    /** A page of `channel.app` is there: its plugin is started if it is not. */
    attach(channel: Channel) {
        this.channels.add(channel);
        this.serve(channel);
    }

    /** How often each attached page has been served: what an earlier serving of a page finds out is not told after a later one began. */
    private served = new Map<Channel, number>();

    /** Starts the plugin of an attached page's app, if it is not started, and tells the page what came of it. */
    private serve(channel: Channel) {
        const turn = (this.served.get(channel) ?? 0) + 1;
        this.served.set(channel, turn);
        const mine = () => this.channels.has(channel) && this.served.get(channel) === turn;
        channel.send({ kind: "state", state: this.stateFor(channel.app, false) });
        void this.plugin(channel.app).then((there) => {
            if (!mine()) return;
            if (!there)
                return channel.send({
                    kind: "state",
                    state: { ...this.stateFor(channel.app, false), status: "stale", reason: `${channel.app} has no client plugin` },
                });
            this.broker!.listen(channel.app);
            channel.send({ kind: "state", state: this.stateFor(channel.app, true) });
        }, (e) => {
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
        for (const [request, open] of this.open) if (open.channel === channel) this.open.delete(request);
    }

    /** A page calls its own app's plugin. Answered by a `reply` with `id`. */
    call(channel: Channel, id: number, method: string, args: string) {
        const fail = (code: HostErrorCode, message: string) =>
            channel.send({ kind: "reply", id, ok: false, source: "host", code, message });
        void this.plugin(channel.app).then(
            (there) => {
                if (this.ended) return fail("session-ended", "the session ended");
                if (!there) return fail("unavailable", `${channel.app} has no client plugin`);
                const outcome = this.broker!.call(channel.app, method, args, this.deps.now());
                if (outcome.error !== null) {
                    const none = /no method|has no method|unknown method/i.test(outcome.error);
                    fail(none ? "no-method" : "bad-arguments", outcome.error);
                } else this.open.set(outcome.request, { channel, id });
                this.process(outcome);
            },
            (e) => fail("unavailable", String((e as Error)?.message ?? e)),
        );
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
            .stamped(BRANDING, GRAPHQL, new TextEncoder().encode(NETWORK_NAME_QUERY))
            .then(({ body, block }) => {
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
        this.socket?.stop();
        this.deps.clearTimeout(this.timer);
        for (const { channel, id } of this.open.values())
            channel.send({ kind: "reply", id, ok: false, source: "host", code: "session-ended", message: "the session ended" });
        this.open.clear();
        this.channels.clear();
        this.served.clear();
    }

    // --------------------------------------------------------- plugins

    private start(): Promise<void> {
        return (this.starting ??= this.deps
            .broker()
            .then((module) => Broker.start(module, this.deps.user, this.deps.chain, (line) => this.deps.log(`[broker] ${line}`)))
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
            }));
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
                const [source] = await Promise.all([this.deps.loadPlugin(app), this.start()]);
                if (!source) return false;
                const module = source instanceof WebAssembly.Module ? source : await compilePlugin(app, source);
                const running = await startPlugin(app, module, (line) => this.deps.log(`[${app}] ${line}`), this.deps.now);
                this.process(this.broker!.addPlugin(app, running, this.deps.now()));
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
        }
        return started;
    }

    // ------------------------------------------------- what comes out

    private stateFor(app: string, loaded: boolean): HostState {
        const base = { user: this.deps.user, service: app, session: this.deps.session };
        if (!loaded) return { ...base, status: "starting", reason: "" };
        const s = this.socketState;
        if (!s || s.status === "live") return { ...base, status: "live", reason: "" };
        if (s.status === "connecting") return { ...base, status: "starting", reason: "" };
        return { ...base, status: s.status, reason: s.reason };
    }

    private process(outcome: Outcome) {
        for (const line of outcome.log) this.deps.log(`[broker] ${line}`);
        for (const message of outcome.outside) {
            const app = message.to.split("/")[0];
            if (message.inReplyTo !== null) {
                const asked = this.open.get(message.inReplyTo);
                if (!asked) continue;
                this.open.delete(message.inReplyTo);
                if (message.method === "error") {
                    let text: string;
                    try {
                        text = String(JSON.parse(message.json));
                    } catch {
                        text = message.json;
                    }
                    const timeout = text === "timeout" || text.startsWith("unknown-outcome");
                    asked.channel.send({
                        kind: "reply",
                        id: asked.id,
                        ok: false,
                        source: "plugin",
                        ...(timeout ? { code: "timeout" as const } : {}),
                        message: text,
                    });
                } else asked.channel.send({ kind: "reply", id: asked.id, ok: true, json: message.json });
            } else if (message.method.startsWith(HOST_EVENT)) {
                // A name of the HOST's own events (`REQUEST_WAITING`): not a plugin's to emit.
                this.deps.log(`${app}: its plugin emitted ${JSON.stringify(message.method.slice(0, 40))}, a name of the host's own events: not passed on`);
            } else
                for (const channel of this.channels)
                    if (channel.app === app)
                        channel.send({ kind: "event", session: this.deps.session, name: message.method, json: message.json });
        }
        for (const call of outcome.hostCalls) this.hostCall(call);
        if (outcome.nextDeadline) this.wake(outcome.nextDeadline);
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
    private answer(id: number, method: "ok" | "next" | "error", json: string) {
        const give = () => {
            if (!this.ended) this.process(this.broker!.hostReply(id, method, json, this.deps.now()));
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
        this.answer(id, method, JSON.stringify(value));
    }
    private fail(id: number, text: string) {
        this.answer(id, "error", JSON.stringify(text));
    }

    // ---------------------------------------------- the host's services

    private hostCall(call: HostCall) {
        const id = call.id;
        if ((globalThis as any).HOST_TRACE) this.deps.log(`host call ${id} ${call.app} ${call.method} ${call.json.slice(0, 200)}`);
        let args: any;
        try {
            args = JSON.parse(call.json);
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
            case "query":
                return void settle(this.readAtLeast(call.app, args.request, this.floor).then((answer) => toHex(answer.body)));
            case "read":
                return void settle(this.readAtLeast(call.app, args.request, this.floor).then(stampedJson));
            case "read_at":
                // Of block `at_least` or later: an event of that block, or the plugin's own write in it.
                return void settle(this.readAtLeast(call.app, args.request, Math.max(Number(args.at_least) || 0, this.floor)).then(stampedJson));
            case "subscribe":
                return this.subscribe(call, args.request);
            case "cancelled": {
                for (const [sub, entry] of this.subs)
                    if (entry.call === id) {
                        this.subs.delete(sub);
                        if (!entry.head) this.socket?.unsubscribe(sub);
                    }
                return;
            }
            case "submit": {
                // WHICH PAGE asked is established here: the broker says which
                // of the calls the host started this transaction answers
                // (`root`), and the host knows which page made that call.
                // A transaction no page's open call accounts for (one a
                // plugin starts from an event or a timer) is refused.
                const channel = pageThatAsked(this.open, call.root, call.origin);
                if (typeof channel === "string") return this.fail(id, failure("host", channel));
                // The broker's own record: its bytes are hex text or a list of numbers.
                const actions = (args.actions as { service: string; method: string; data: string | number[] }[]).map((a) => ({
                    service: a.service,
                    method: a.method,
                    data: typeof a.data === "string" ? fromHex(a.data) : Uint8Array.from(a.data),
                }));
                // The evidence, if the plugin's `submit_with` carries any: the broker's record again, in its order.
                let evidence: Evidence[] | undefined;
                if (args.evidence !== undefined && args.evidence !== null) {
                    const bytes = (b: unknown) => (typeof b === "string" ? fromHex(b) : Array.isArray(b) ? Uint8Array.from(b as number[]) : undefined);
                    const read = Array.isArray(args.evidence)
                        ? (args.evidence as { verify_service: unknown; claim: unknown; proof: unknown }[]).map((piece) => ({
                              verifyService: piece?.verify_service,
                              claim: bytes(piece?.claim),
                              proof: bytes(piece?.proof),
                          }))
                        : undefined;
                    // What cannot be read is refused here, not signed without it.
                    if (!read || read.some((piece) => typeof piece.verifyService !== "string" || !piece.claim || !piece.proof))
                        return this.fail(id, failure("host", "evidence: the broker's evidence cannot be read"));
                    if (read.length > 0) evidence = read as Evidence[];
                }
                const request: SubmitRequest = {
                    actions,
                    confirm: call.confirm,
                    app: call.app,
                    origin: call.origin,
                    under: call.under ?? undefined,
                    fuel: call.fuel ?? 0,
                    ...(evidence ? { evidence } : {}),
                    channel,
                };
                // THE CHECK, on the bytes: consent.ts. It is made again by
                // the frame that signs and by the key store's side.
                return void settle(
                    // The floor holds for a WRITE as for a read: not sent while the node's head is below it.
                    this.reachedFloor()
                        .then(() => checkSubmit({ ...request, opener: call.app }, channel.app, this.deps.user, this.deps.chain, this.stores()))
                        .then(() => this.deps.submit(request))
                        .then(({ id, block, floor }) => {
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
                            // (A reply that names no block gave its own stamp: the node's head was there.)
                            if (!number) this.saw(from);
                            // `Applied { id, block }`: the block has no id yet (it is not finished when the node answers).
                            return { id, block: number ? { number, id: "" } : null };
                        }),
                );
            }
            case "vouch":
            case "unvouch": {
                // The broker has checked who says it (a plugin, of the
                // service `args.service`) and, for `vouch`, that the chain
                // started at a view of that service. The host checks the
                // PAGE: a grant counts only when a call from a page of the
                // service itself, still open, is at its root. Taking one
                // back needs no page (it only lowers what is allowed).
                const { service, app } = args as { service: string; app: string };
                if (service !== call.app || !validApp(service) || !validApp(app) || !this.deps.user)
                    return call.notification || this.fail(id, failure("host", `${call.method}: not a permission of ${call.app}'s to speak of`));
                if (call.method === "vouch") {
                    // No record is kept for an account-control service: nothing is ever signed under one
                    // (consent.ts, DENYLIST), so a record of one would only be something to get wrong later.
                    if (denied(service))
                        return call.notification || this.fail(id, failure("host", `no standing permission of ${service} is recorded: its actions are sent from its own pages only`));
                    const page = pageThatAsked(this.open, call.root, call.origin);
                    if (typeof page === "string" || page.app !== service)
                        return (
                            call.notification ||
                            this.fail(id, failure("host", `a standing permission of ${service} is given in a page of ${service}: ${typeof page === "string" ? page : `a page of ${page.app} asked`}`))
                        );
                }
                const { chain, user, vouches } = this.deps;
                const done = call.method === "vouch" ? vouches.put(chain, user, service, app) : vouches.remove(chain, user, service, app);
                return void (call.notification ? done.catch((e) => this.deps.log(`${call.method}: ${e}`)) : settle(done.then(() => null)));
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
            case "sleep":
                return void this.deps.setTimeout(() => this.reply(id, "ok", null), Math.min(60_000, Number(args.ms) || 0));
            case "table_get":
                return void settle(this.deps.tables.get(call.app, args.table, args.key));
            case "table_range":
                return void settle(this.deps.tables.range(call.app, args.table, args.page as Page));
            case "table_apply":
                return void settle(this.deps.tables.apply(call.app, args.writes as Write[]));
            case "present": {
                // WHOSE CHAIN: the broker's stamps on the call itself, never a word of the
                // plugin's. `call.app` is the app whose plugin asks for its view; `call.origin`
                // is the app whose PAGE made the call at the root of this chain of requests.
                const pages = [...this.channels].filter((c) => c.app === call.app);
                if (call.origin !== call.app) {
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
                    for (const channel of pages)
                        channel.send({ kind: "event", session: this.deps.session, name: REQUEST_WAITING, json: JSON.stringify(hint) });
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
            case "dismiss":
                return call.notification || this.reply(id, "ok", null);
            case "ask":
                // The host's own question to the user: this host has no
                // surface of its own to ask on yet, and never asks through
                // a page. Unanswered is declined.
                return this.fail(id, failure("declined", "this client cannot ask that question yet"));
            default:
                // A service this host does not have: said in the ONE form a plugin recognises
                // (`psibase_client_plugin::Error::is_unknown_method`), with no kind before it, so
                // that a plugin written for a newer host falls back instead of failing.
                return call.notification || this.fail(id, `${UNKNOWN_METHOD}${call.method}`);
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
        if (Number.isSafeInteger(block) && block > this.floor && block <= 0xffff_ffff) this.floor = block;
    }

    /**
     * A query's answer of block `atLeast` or later: an answer the node stamps
     * with an earlier block is asked for again, a bounded number of times
     * (`ASK_AGAIN`); then it is given as it is, and its stamp says so. An
     * answer with no stamp is taken as it is. (clpsi's `read_at_least`.)
     */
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
     * awaited as `read_at` awaits a block (`ASK_AGAIN`): while the event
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

    private async readAtLeast(app: string, request: { content_type: string; body: string }, atLeast: number): Promise<Stamped> {
        const body = fromHex(request.body);
        let answer = await this.deps.read(app, request.content_type, body);
        for (let asked = 0; asked < ASK_AGAIN.times && !this.ended && answer.block > 0 && answer.block < atLeast; ++asked) {
            this.deps.log(`${app}: a read for block ${atLeast} was answered as of block ${answer.block}: asked again`);
            await new Promise<void>((resolve) => this.deps.setTimeout(resolve, ASK_AGAIN.ms));
            answer = await this.deps.read(app, request.content_type, body);
        }
        this.saw(answer.block);
        return answer;
    }

    /** The verify services `app`'s plugin may name in evidence, as the chain says now; undefined: it could not be read. */
    private verifiers(app: string): Promise<string[] | undefined> {
        if (!validApp(app)) return Promise.resolve(undefined);
        return readVerifiers(app, async (service, query) => new TextDecoder().decode(await this.deps.query(service, GRAPHQL, new TextEncoder().encode(query))));
    }

    /** The check's stores as this host has them. */
    private stores(): ConsentStores {
        const { deps } = this;
        return {
            verifiers: (app) => this.verifiers(app),
            // Only a document reads the key store: where this host cannot, the user it was
            // started for stands (the frame said who that is), and the frame that signs reads it.
            enteredAs: (app) => (deps.enteredAs ? deps.enteredAs(app) : Promise.resolve(deps.user)),
            vouched: (chain, user, service, app) => deps.vouches.has(chain, user, service, app),
            autoFill: (user) =>
                readAutoFill(user, async (service, query) => new TextDecoder().decode(await deps.query(service, GRAPHQL, new TextEncoder().encode(query)))),
        };
    }

    private events(): EventSocket {
        return (this.socket ??= createEventSocket(
            { ...this.deps.socket, token: this.deps.token, setTimeout: this.deps.setTimeout },
            {
                state: (state) => {
                    // The socket was lost and is being made again: the name is asked again by whoever asks next.
                    if (state.status !== "live" && this.socketState?.status === "live") this.network = undefined;
                    this.socketState = state;
                    if (state.status !== "live") this.head = 0;
                    for (const channel of this.channels)
                        if (this.plugins.has(channel.app))
                            channel.send({ kind: "state", state: this.stateFor(channel.app, true) });
                },
                head: (block) => {
                    this.head = block;
                    this.saw(block);
                    // The block moved on for everybody, also for those it held nothing for.
                    for (const sub of [...this.subs.values()])
                        if (sub.answered !== undefined && block > sub.answered)
                            this.reply(sub.call, "next", { block, answer: null, events: [] });
                },
                answer: (number, block, status, body) => {
                    const sub = this.subs.get(number);
                    if (!sub) return;
                    if (status !== 200) {
                        this.subs.delete(number);
                        this.socket?.unsubscribe(number);
                        this.subFailed(sub.app);
                        const text = new TextDecoder().decode(body).slice(0, 200);
                        return this.fail(sub.call, failure("refused", `the node refused the query (${status}): ${text}`));
                    }
                    sub.answered = block;
                    this.saw(block);
                    this.failedSubs.delete(sub.app);
                    this.reply(sub.call, "next", { block, answer: toHex(body), events: [] });
                },
                events: (number, block, bodies) => {
                    const sub = this.subs.get(number);
                    if (sub?.answered !== undefined) this.reply(sub.call, "next", { block, answer: null, events: bodies.map(toHex) });
                },
                ended: (number, reason) => {
                    const sub = this.subs.get(number);
                    if (!sub) return;
                    this.subs.delete(number);
                    this.fail(sub.call, reason);
                },
            },
        ));
    }

    private subFailed(app: string) {
        const before = this.failedSubs.get(app);
        this.failedSubs.set(app, { count: (before?.count ?? 0) + 1, at: this.deps.now() });
    }
    /** How long before an app whose subscriptions keep failing is asked for again. */
    private retryAfter(app: string) {
        const failed = this.failedSubs.get(app);
        if (!failed) return 0;
        const wait = Math.min(60_000, 1000 * 2 ** Math.min(failed.count, 6));
        return Math.max(0, wait - (this.deps.now() - failed.at));
    }

    private subscribe(call: HostCall, request: { content_type: string; body: string }) {
        const sub = ++this.nextSub;
        if (request.content_type === HEAD) {
            // The chain's head, which is on the socket for everybody:
            // nothing is asked of the node for it.
            this.events().start();
            this.subs.set(sub, { call: call.id, app: call.app, answered: this.head, head: true });
            return this.reply(call.id, "next", { block: this.head, answer: "", events: [] });
        }
        if (!this.deps.user) {
            // The node tells a guest of blocks only, and closes the socket
            // of one that asks a service's query. So it is not sent.
            this.subFailed(call.app);
            return void this.deps.setTimeout(
                () => this.fail(call.id, failure("not-signed-in", "sign in to follow this live: the network tells a guest of blocks only")),
                Math.max(1000, this.retryAfter(call.app)),
            );
        }
        if (request.content_type !== GRAPHQL)
            return this.fail(call.id, failure("host", `the event socket does not carry ${request.content_type} yet`));
        const query = new TextDecoder().decode(fromHex(request.body));
        // Remembered for the next time this app's plugin is started (see `plugin`).
        if (this.deps.user && !this.subscribers.has(call.app)) {
            this.subscribers.add(call.app);
            void this.deps.subscribed.set(call.app, true);
        }
        const send = () => {
            if (this.ended) return;
            this.subs.set(sub, { call: call.id, app: call.app, answered: undefined, head: false });
            this.events().subscribe(sub, call.app, query);
        };
        const begin = () => {
            const wait = this.retryAfter(call.app);
            if (wait) this.deps.setTimeout(send, wait);
            else send();
        };
        // The floor holds for a subscription as for a read: its first answer is the state as of the node's
        // head, so it is not asked for while the head is below the block of the user's last transaction
        // (a host started right after one: the answer would be the state before the user's own write, and
        // a plugin that fills what it shows from it would show that). At most about a block, once; nothing
        // is waited for when the head was already seen there. At the bound it is asked for as it is.
        if (this.floor > this.seen) void this.reachedFloor().then(begin, begin);
        else begin();
    }
}
