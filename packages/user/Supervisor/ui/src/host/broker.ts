// `supervisor.wasm`, driven: the broker of rust/psibase_broker, the SAME
// policy code a terminal client links natively. Who may talk to whom, the
// origin of a chain of requests, timeouts, transactions across plugins and
// when the user is asked are decided in there and nowhere in this
// directory. What is left here is mechanics: copy bytes in, read the outcome.
//
// One instance is one broker: one user on one network. Another account is
// another instance (rust/psibase_broker/src/wasm.rs has the whole interface).
import { bool, list, optional, record, u32, u64, utf8 } from "../../../../../../external/psio/js/src/index";
import type { Beside } from "./beside";
import type { PluginModule } from "./wasm-module";

/** Something the host must do for a plugin. Table arguments are packed. */
export type HostCall = {
    id: number;
    /** The module that asked (`tokens`). */
    from: string;
    /** The app that module belongs to. */
    app: string;
    /** The app whose view started the chain of requests this belongs to. */
    origin: string;
    /**
     * The `request` of the page's call at the root of the chain this
     * belongs to; 0: no page's call is at its root (the plugin acts of its
     * own accord).
     */
    root: number;
    /**
     * The app's own view asks, directly (`Asker::OwnView` of `HostCall::asker`, the broker's word): the asking module is a view, or the
     * app's plugin while the request it serves was sent by its own view. False for a plugin that serves any other
     * module's request, whatever page began the chain (`origin`), and for one that serves none.
     */
    own: boolean;
    method: string;
    json: string;
    table?: Uint8Array;
    /** Validated PSSZ arguments for query, read, read_at and submit only. */
    packed?: Uint8Array;
    /** Nothing is to be answered. */
    notification: boolean;
    /** `submit` only: the user is asked first. */
    confirm: boolean;
    /** `submit` only: the service whose own plugin built the actions and said its standing permission covers them, when that is why nobody is asked. An older broker says none. */
    under?: string | null;
    /** `submit` only: the services whose own plugins added actions and said the user allowed them (`HostCall::joined`), when that is why nobody is asked. */
    joined?: { service: string; how: string }[] | null;
    /** `submit` only: how many leading actions the broker itself obtained from the fuel app's plugin. An older broker says none. */
    fuel?: number;
    /**
     * `submit` only: for a transaction a plugin sent by `submit_under`, the words it said it is sent under (its
     * `permission` argument: the plugin's text, and nothing a host decides by; `Broker::permission_of`). None for
     * every other transaction; an older broker says none.
     */
    permission?: string | null;
};

/** What goes to a page: a reply (`inReplyTo`) or an event. */
export type Outside = {
    /** `tokens/view`. */
    to: string;
    from: string;
    inReplyTo: number | null;
    /** A reply: "ok" or "error"; an answer with more to follow: "next". An event: its name. */
    method: string;
    json: string;
    /**
     * One answer of a LIVE QUERY (`Broker.live`): then `method` is "next". `answer` is the bytes the plugin
     * evaluated, copied out of the broker's memory as they are; nothing here reads them.
     */
    live?: { block: number; pending: boolean; followed: boolean; answer: Uint8Array } | null;
    /**
     * THE BYTE VALUES OF A REPLY to a call made with `Broker.callBeside`: each is the bytes the plugin answered,
     * copied out of the broker's memory as they are; `json` holds its marker at its place. Nothing here reads them.
     */
    beside?: Beside | null;
    packed?: Uint8Array;
};
// Keep the field order in sync with psibase_broker/src/wasm.rs. The offsets
// reference Wasm memory only until the next entry into the broker.
const at = record("BytesAt", { ptr: u32, len: u32 });
const live = record("LiveItemOut", { block: u32, pending: bool, followed: bool, ptr: u32, len: u32 });
const beside = record("BesideOut", { marker: utf8, bytes: list(at) });
const joined = record("JoinedOut", { service: utf8, how: utf8 });
const hostCall = record("HostCallOut", {
    id: u64, from: utf8, app: utf8, origin: utf8, root: u64, own: bool, method: utf8, json: utf8,
    table: optional(at), notification: bool, confirm: bool, under: optional(utf8), joined: list(joined),
    fuel: u32, permission: optional(utf8), packed: optional(at),
});
const outside = record("OutsideOut", {
    to: utf8,
    from: utf8,
    inReplyTo: optional(u64),
    method: utf8,
    json: utf8,
    live: optional(live),
    beside: optional(beside),
    packed: optional(at),
});
const outcomeWire = record("Outcome", {
    error: optional(utf8), request: u64, hostCalls: list(hostCall), outside: list(outside), log: list(utf8), nextDeadline: u64,
});

function safeNumber(value: bigint) {
    if (value > BigInt(Number.MAX_SAFE_INTEGER)) throw new RangeError("broker number exceeds safe integer range");
    return Number(value);
}

export type Outcome = {
    /** The call itself could not be made (bad arguments, ...). */
    error: string | null;
    request: number;
    hostCalls: HostCall[];
    outside: Outside[];
    log: string[];
    /** When `tick` is next needed (ms, the host's clock); 0: never. */
    nextDeadline: number;
};

type Exports = {
    memory: WebAssembly.Memory;
    alloc(len: number): number;
    sent(ptr: number, len: number): void;
    start(user: number, userLen: number, chain: number, chainLen: number): void;
    add_plugin(app: number, appLen: number, member: number, schema: number, schemaLen: number, now: bigint): bigint;
    listen(app: number, appLen: number): void;
    listen_packed?(app: number, appLen: number): void;
    event_json?(app: number, appLen: number, method: number, methodLen: number, ptr: number, len: number): bigint;
    page_call?(app: number, appLen: number, method: number, methodLen: number, ptr: number, len: number, shown: number, now: bigint): bigint;
    /** (A broker built before these has neither.) */
    set_fuel_app?(app: number, appLen: number): void;
    fuel_loaded?(added: number, now: bigint): bigint;
    /** (A broker built before evidence has neither.) */
    host_lists_verifiers?(): void;
    set_verifiers?(app: number, appLen: number, json: number, jsonLen: number, now: bigint): bigint;
    /** (A broker built before a plugin was loaded for being addressed has neither.) */
    host_loads_plugins?(): void;
    plugin_loaded?(app: number, appLen: number, added: number, now: bigint): bigint;
    call(app: number, appLen: number, method: number, methodLen: number, json: number, jsonLen: number, now: bigint): bigint;
    /** What the module numbered `member` said its contract is: before `add_plugin`. */
    member_contract(member: number, contract: number): void;
    /** One byte value of the call made next with `call_beside` (`ptr` from `alloc`: the broker's from here on), and that call. */
    beside(ptr: number, len: number): void;
    call_beside(app: number, appLen: number, method: number, methodLen: number, json: number, jsonLen: number, marker: number, markerLen: number, shown: number, now: bigint): bigint;
    /** A live query of `app`'s own view on its plugin: the query is BYTES. */
    live(app: number, appLen: number, query: number, queryLen: number, now: bigint): bigint;
    /** The view of `app` lets go of the request numbered `request`. */
    cancel(app: number, appLen: number, request: bigint, now: bigint): bigint;
    /** `call`, for a request made through the dock: another app's view is shown for it (gofractally/psibase#2444). */
    call_shown?(app: number, appLen: number, method: number, methodLen: number, json: number, jsonLen: number, now: bigint): bigint;
    presentation_undecided?(app: number, appLen: number, request: number, requestLen: number, now: bigint): bigint;
    peer_call?(app: number, appLen: number, method: number, methodLen: number, ptr: number, len: number, now: bigint): bigint;
    shared_changed(app: number, appLen: number, ptr: number, len: number, now: bigint): bigint;
    service_reply(id: bigint, failed: number, ptr: number, len: number, now: bigint): bigint;
    table_reply(id: bigint, failed: number, ptr: number, len: number, now: bigint): bigint;
    host_reply(id: bigint, method: number, methodLen: number, json: number, jsonLen: number, now: bigint): bigint;
    tick(now: bigint, pausedMs: bigint): bigint;
};

export class Broker {
    private encoder = new TextEncoder();
    private exports: Exports;
    private members: PluginModule[];

    private constructor(exports: Exports, members: PluginModule[]) {
        this.exports = exports;
        this.members = members;
    }

    /** One broker for `user` (""; nobody) on the chain `chain` (its id, hex). */
    static async start(
        module: WebAssembly.Module,
        user: string,
        chain: string,
        log: (line: string) => void,
    ): Promise<Broker> {
        const members: PluginModule[] = [];
        // Set once the module is instantiated; its imports run only after.
        const made: { exports?: Exports } = {};
        const exportsOf = () => made.exports!;
        const bytes = (ptr: number, len: number) =>
            new Uint8Array(exportsOf().memory.buffer, ptr >>> 0, len >>> 0);
        const instance = await WebAssembly.instantiate(module, {
            host: {
                // Deliver to the module numbered `member`; each envelope it
                // sends meanwhile is handed back through `sent`.
                deliver: (member: number, ptr: number, len: number): number => {
                    const target = members[member];
                    if (!target) return 1;
                    const { sent, trapped } = target.deliver(bytes(ptr, len));
                    for (const envelope of sent) {
                        const at = exportsOf().alloc(envelope.length);
                        new Uint8Array(exportsOf().memory.buffer).set(envelope, at);
                        exportsOf().sent(at, envelope.length);
                    }
                    return trapped ? 1 : 0;
                },
                log: (ptr: number, len: number) => log(new TextDecoder().decode(bytes(ptr, len))),
            },
        });
        const exports = (made.exports = instance.exports as unknown as Exports);
        if (!exports.table_reply || !exports.shared_changed || !exports.service_reply || !exports.page_call) throw new Error("Supervisor requires the matching binary broker");
        const broker = new Broker(exports, members);
        const [u, ul] = broker.put(user);
        const [c, cl] = broker.put(chain);
        exports.start(u, ul, c, cl);
        return broker;
    }

    private put(value: string | Uint8Array): [number, number] {
        const bytes = typeof value === "string" ? this.encoder.encode(value) : value;
        const ptr = this.exports.alloc(bytes.length);
        new Uint8Array(this.exports.memory.buffer).set(bytes, ptr);
        return [ptr, bytes.length];
    }

    private outcome(out: bigint): Outcome {
        const ptr = Number(out >> 32n);
        const len = Number(out & 0xffff_ffffn);
        const memory = new Uint8Array(this.exports.memory.buffer);
        const result = outcomeWire.view(new Uint8Array(memory.buffer, ptr, len));
        // Payloads that escape this synchronous call must survive re-entry and memory growth.
        const copy = (span: { get(field: "ptr" | "len"): number }) => {
            const ptr = span.get("ptr");
            const len = span.get("len");
            if (ptr + len > memory.length) throw new RangeError("broker payload outside memory");
            return memory.slice(ptr, ptr + len);
        };
        return {
            error: result.get("error"),
            request: safeNumber(result.get("request")),
            hostCalls: Array.from(result.get("hostCalls"), (call) => {
                const table = call.get("table");
                const packed = call.get("packed");
                return {
                    id: safeNumber(call.get("id")), root: safeNumber(call.get("root")),
                    from: call.get("from"), app: call.get("app"), origin: call.get("origin"),
                    own: call.get("own"), method: call.get("method"), json: call.get("json"),
                    table: table ? copy(table) : undefined,
                    ...(packed ? { packed: copy(packed) } : {}),
                    notification: call.get("notification"), confirm: call.get("confirm"), under: call.get("under"),
                    joined: Array.from(call.get("joined"), (j) => ({ service: j.get("service"), how: j.get("how") })),
                    fuel: call.get("fuel"), permission: call.get("permission"),
                };
            }),
            outside: Array.from(result.get("outside"), (message) => {
                const reply = message.get("inReplyTo");
                const live = message.get("live");
                const beside = message.get("beside");
                const packed = message.get("packed");
                return {
                    to: message.get("to"),
                    from: message.get("from"),
                    method: message.get("method"),
                    json: message.get("json"),
                    inReplyTo: reply === null ? null : safeNumber(reply),
                    live: live && {
                        block: live.get("block"), pending: live.get("pending"),
                        followed: live.get("followed"), answer: copy(live),
                    },
                    ...(packed ? { packed: copy(packed) } : {}),
                    beside: beside && { marker: beside.get("marker"), bytes: Array.from(beside.get("bytes"), copy) },
                };
            }),
            log: Array.from(result.get("log")),
            nextDeadline: safeNumber(result.get("nextDeadline")),
        };
    }

    /** Ordinary view authority, with schema-checked PSSZ bodies in both directions. */
    pageCall(app: string, method: string, data: Uint8Array, now: number, shown = false): Outcome {
        if (!this.exports.page_call) throw Error("Typed page calls need an updated broker");
        if (!(data instanceof Uint8Array) || data.length > 8 * 1024 * 1024) throw Error("Invalid page frame or exceeds 8 MiB");
        const [a, al] = this.put(app),
            [m, ml] = this.put(method),
            [b, bl] = this.put(data);
        return this.outcome(this.exports.page_call(a, al, m, ml, b, bl, Number(shown), BigInt(Math.floor(now))));
    }

    /** Only requested for a legacy listener. Typed event delivery never projects JSON. */
    eventJson(app: string, name: string, packed: Uint8Array): string {
        if (!this.exports.event_json) throw Error("Typed events need an updated broker");
        const [a, al] = this.put(app),
            [m, ml] = this.put(name),
            [b, bl] = this.put(packed);
        const span = this.exports.event_json(a, al, m, ml, b, bl);
        return new TextDecoder().decode(new Uint8Array(this.exports.memory.buffer, Number(span >> 32n), Number(span & 0xffff_ffffn)));
    }

    peerCall(app: string, method: string, data: Uint8Array, now: number): Outcome {
        if (!this.exports.peer_call) throw Error("Peer callbacks need an updated broker");
        const [a, al] = this.put(app),
            [m, ml] = this.put(method),
            [b, bl] = this.put(data);
        return this.outcome(this.exports.peer_call(a, al, m, ml, b, bl, BigInt(Math.floor(now))));
    }

    sharedChanged(app: string, body: Uint8Array, now: number): Outcome {
        const [a, al] = this.put(app);
        const [p, n] = this.put(body);
        return this.outcome(this.exports.shared_changed(a, al, p, n, BigInt(Math.floor(now))));
    }

    serviceReply(id: number, failed: boolean, body: Uint8Array, now: number): Outcome {
        const [p, n] = this.put(body);
        return this.outcome(this.exports.service_reply(BigInt(id), Number(failed), p, n, BigInt(Math.floor(now))));
    }

    tableReply(id: number, failed: boolean, body: Uint8Array, now: number): Outcome {
        const [p, n] = this.put(body);
        return this.outcome(this.exports.table_reply(BigInt(id), Number(failed), p, n, BigInt(Math.floor(now))));
    }

    /** `app`'s client plugin was started as `module`: it is delivered its login. */
    addPlugin(app: string, module: PluginModule, now: number): Outcome {
        const schema = module.schema();
        const member = this.members.push(module) - 1;
        // (Before it is added: the broker carries more than one answer only between modules that said contract 2.)
        this.exports.member_contract(member, module.contract);
        const [a, al] = this.put(app);
        const [s, sl] = this.put(schema);
        return this.outcome(this.exports.add_plugin(a, al, member, s, sl, BigInt(Math.floor(now))));
    }

    /** A view of `app` is attached: its plugin's events come out. */
    listen(app: string) {
        const [a, al] = this.put(app);
        (this.exports.listen_packed ?? this.exports.listen)(a, al);
    }

    /**
     * Names the app whose plugin keeps a payer's fuel up. The broker then
     * asks this host (`load_fuel`) to add that plugin when a transaction
     * first needs it. False: this broker cannot (an older one).
     */
    setFuelApp(app: string): boolean {
        if (!this.exports.set_fuel_app || !this.exports.fuel_loaded) return false;
        const [a, al] = this.put(app);
        this.exports.set_fuel_app(a, al);
        return true;
    }

    /** The answer to `load_fuel`: the fuel app's plugin (and those it calls) were added, or cannot be. */
    fuelLoaded(added: boolean, now: number): Outcome {
        return this.outcome(this.exports.fuel_loaded!(added ? 1 : 0, BigInt(Math.floor(now))));
    }

    /**
     * Says that this host answers the host call `verifiers`: which verify
     * services an app's plugin may name in EVIDENCE. A transaction with
     * evidence then waits for `setVerifiers`. False: this broker cannot
     * (an older one: it knows no evidence).
     */
    listsVerifiers(): boolean {
        if (!this.exports.host_lists_verifiers || !this.exports.set_verifiers) return false;
        this.exports.host_lists_verifiers();
        return true;
    }

    /**
     * The answer to `verifiers` for `app`: the list as the chain says
     * (verifiers.ts), or undefined: it could not be read (what waited is
     * refused, and the broker asks again the next time).
     */
    setVerifiers(app: string, list: string[] | undefined, now: number): Outcome {
        const [a, al] = this.put(app);
        const [j, jl] = this.put(JSON.stringify(list ?? null));
        return this.outcome(this.exports.set_verifiers!(a, al, j, jl, BigInt(Math.floor(now))));
    }

    /**
     * Says that this host answers the host call `load_plugin`: it adds the
     * client plugin of an app that a module ADDRESSED and that is not
     * started (no page of that app is open), and says so with
     * `pluginLoaded`. The calls to that app wait until then. False: this
     * broker cannot (an older one: such a call is refused at once).
     */
    loadsPlugins(): boolean {
        if (!this.exports.host_loads_plugins || !this.exports.plugin_loaded) return false;
        this.exports.host_loads_plugins();
        return true;
    }

    /** The answer to `load_plugin` for `app`: its plugin was added (`addPlugin`, before this), or it has none here. */
    pluginLoaded(app: string, added: boolean, now: number): Outcome {
        const [a, al] = this.put(app);
        return this.outcome(this.exports.plugin_loaded!(a, al, added ? 1 : 0, BigInt(Math.floor(now))));
    }

    /** A view of `app` calls its own app's plugin. `request` numbers its reply. */
    call(app: string, method: string, json: string, now: number): Outcome {
        const [a, al] = this.put(app);
        const [m, ml] = this.put(method);
        const [j, jl] = this.put(json);
        return this.outcome(this.exports.call(a, al, m, ml, j, jl, BigInt(Math.floor(now))));
    }

    /**
     * A view of `app` calls its own app's plugin WITH ITS BYTE VALUES BESIDE THE JSON: each of `beside.bytes` is
     * copied into the broker's memory as it is, and `json` holds its marker at its place (the broker says, by the
     * plugin's schema, where one may stand). The reply carries its own byte values so (`Outside.beside`).
     * `shown`: as `callShown`.
     */
    callBeside(app: string, method: string, json: string, beside: Beside, shown: boolean, now: number): Outcome {
        for (const bytes of beside.bytes) this.exports.beside(...this.put(bytes));
        const [a, al] = this.put(app);
        const [m, ml] = this.put(method);
        const [j, jl] = this.put(json);
        const [k, kl] = this.put(beside.marker);
        return this.outcome(this.exports.call_beside(a, al, m, ml, j, jl, k, kl, shown ? 1 : 0, BigInt(Math.floor(now))));
    }

    /**
     * A view of `app` opens a LIVE QUERY on its own app's plugin: `query` is the prepared query's bytes, passed as
     * they are. `request` numbers its answers (`Outside.live`, then its end: "ok" or "error"). `error`: it was not
     * opened (the plugin is not of contract 2, the query is over the size taken).
     */
    live(app: string, query: Uint8Array, now: number): Outcome {
        const [a, al] = this.put(app);
        const [q, ql] = this.put(query);
        return this.outcome(this.exports.live(a, al, q, ql, BigInt(Math.floor(now))));
    }

    /** The view of `app` lets go of the request `request` (a live query it stopped, or its page is gone): nothing more comes for it, and the plugin that serves it is told. */
    cancel(app: string, request: number, now: number): Outcome {
        const [a, al] = this.put(app);
        return this.outcome(this.exports.cancel(a, al, BigInt(request), BigInt(Math.floor(now))));
    }

    /**
     * `call`, for a request made through the dock, which can show ANOTHER app's view over the one that asked:
     * a plugin's `present` on its chain is handed to the host to show, and the caller is held for the decision.
     */
    callShown(app: string, method: string, json: string, now: number): Outcome {
        if (!this.exports.call_shown) return this.call(app, method, json, now);
        const [a, al] = this.put(app);
        const [m, ml] = this.put(method);
        const [j, jl] = this.put(json);
        return this.outcome(this.exports.call_shown(a, al, m, ml, j, jl, BigInt(Math.floor(now))));
    }

    /** A view that was shown for `app`'s `request` went away with nothing decided: what waited is answered as it was refused. */
    presentationUndecided(app: string, request: string, now: number): Outcome | undefined {
        if (!this.exports.presentation_undecided) return undefined;
        const [a, al] = this.put(app);
        const [r, rl] = this.put(request);
        return this.outcome(this.exports.presentation_undecided(a, al, r, rl, BigInt(Math.floor(now))));
    }

    /** The answer to a host call: `method` is "ok", "error" (json: a string) or "next". */
    hostReply(id: number, method: "ok" | "error" | "next", json: string, now: number): Outcome {
        const [m, ml] = this.put(method);
        const [j, jl] = this.put(json);
        return this.outcome(this.exports.host_reply(BigInt(id), m, ml, j, jl, BigInt(Math.floor(now))));
    }

    /** Time passed: requests whose time is up fail. */
    tick(now: number, pausedMs = 0): Outcome {
        return this.outcome(this.exports.tick(BigInt(Math.floor(now)), BigInt(Math.floor(pausedMs))));
    }
}
