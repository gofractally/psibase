// `supervisor.wasm`, driven: the broker of rust/psibase_broker, the SAME
// policy code a terminal client links natively. Who may talk to whom, the
// origin of a chain of requests, timeouts, transactions across plugins and
// when the user is asked are decided in there and nowhere in this
// directory. What is left here is mechanics: copy bytes in, read the outcome.
//
// One instance is one broker: one user on one network. Another account is
// another instance (rust/psibase_broker/src/wasm.rs has the whole interface).
import type { Beside } from "./beside";
import type { PluginModule } from "./wasm-module";

/**
 * Something the host must do for a plugin. `json` is the arguments by name, for every call but `submit`, `show` and
 * the table calls: A TRANSACTION IS HANDED OUT PACKED AND AS NOTHING ELSE (`packed`), and of such a call the members
 * here are for the host's routing and its words. Nothing is signed by them. A TABLE CALL (`table_get`, `table_scan`,
 * `table_apply`) IS HANDED OUT PACKED AND AS NOTHING ELSE too, and is answered packed (`Broker.tableReply`). SO IS A
 * SHOW OF STORED ACTIONS (`show`), which is answered by where it was taken (`Broker.showTaken`).
 */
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
    /** The empty text for `submit`, for `show` and for a table call. */
    json: string;
    /** Nothing is to be answered. */
    notification: boolean;
    /**
     * ONE PACKED RECORD, copied out of the broker's memory as it is. Nothing here reads it.
     * `submit`: the broker's `SubmitCall` (rust/psibase_broker/src/broker.rs). All a host decides a transaction by is
     * in it and nowhere beside it: whether the user is asked, under whose standing permission it goes, who joined,
     * the words of a `submit_under`, the transaction itself (./transaction.ts `callOf` reads it).
     * A table call: the call's record, in which a key, a row and a cursor are bytes (./table-wire.ts reads it); none
     * where the broker could not hand the call on, which this host then refuses.
     * `show`: the broker's `Show` (rust/psibase_broker/src/show.rs): a ticket, an app and one word for each stored
     * action, and nothing of an action's own bytes (shared-ui/lib/show-record.ts `showOf` reads it).
     * None for every other call.
     */
    packed?: Uint8Array | null;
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
};
/** Where bytes are in the broker's memory, until the next call. */
type BytesAt = { ptr: number; len: number };
type BesideAt = { marker: string; bytes: BytesAt[] };
/** An answer of a live query as the broker's outcome names it: where its bytes are in the broker's memory, until the next call. */
type LiveAt = { block: number; pending: boolean; followed: boolean; ptr: number; len: number };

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
    /** (A broker built before evidence has neither.) `packed`: one packed `Verifiers`, from `alloc`: the broker's from here on. */
    host_lists_verifiers?(): void;
    set_verifiers?(app: number, appLen: number, packed: number, packedLen: number, now: bigint): bigint;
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
    host_reply(id: bigint, method: number, methodLen: number, json: number, jsonLen: number, now: bigint): bigint;
    /** The result of the transaction of the host call `id`: one packed `Applied`, from `alloc`: the broker's from here on. */
    host_applied(id: bigint, applied: number, appliedLen: number, now: bigint): bigint;
    /** The answer to the table call `id`: one packed record, from `alloc`: the broker's from here on. `failed` 1: the packed words of why. */
    table_reply(id: bigint, failed: number, body: number, bodyLen: number, now: bigint): bigint;
    /** A call that only reads, by this host's word: `call` (`markerLen` 0) or `call_beside`; and `live` the same way. */
    call_reads(app: number, appLen: number, method: number, methodLen: number, json: number, jsonLen: number, marker: number, markerLen: number, now: bigint): bigint;
    live_reads(app: number, appLen: number, query: number, queryLen: number, now: bigint): bigint;
    /** The call that shows one stored action: `call` (`markerLen` 0) or `call_beside`, under a ticket of a show; and `live` the same way. */
    call_ticket(app: number, appLen: number, method: number, methodLen: number, json: number, jsonLen: number, marker: number, markerLen: number, ticket: bigint, now: bigint): bigint;
    live_ticket(app: number, appLen: number, query: number, queryLen: number, ticket: bigint, now: bigint): bigint;
    /** The answer to the host call `show` numbered `id`: where it was taken. And: that place is gone. */
    show_taken(id: bigint, place: bigint, now: bigint): bigint;
    place_gone(place: bigint, now: bigint): bigint;
    tick(now: bigint, pausedMs: bigint): bigint;
};

/**
 * WHY A HOST DOES NOT START ON A BROKER THAT HAS NO `table_reply`: such a broker hands a plugin's table calls out as
 * JSON with hex text, which nothing here reads, so every table call of every plugin would be refused one by one.
 * The broker and this host are built together; one without the other is said at the start.
 */
export const BROKER_WITHOUT_TABLES = "this supervisor.wasm does not hand a plugin's table calls out packed: it is not the one this host is built with";

export class Broker {
    private encoder = new TextEncoder();
    private decoder = new TextDecoder();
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
            new Uint8Array(exportsOf().memory.buffer).slice(ptr >>> 0, (ptr >>> 0) + (len >>> 0));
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
        if (typeof exports.table_reply !== "function") throw new Error(BROKER_WITHOUT_TABLES);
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
        const outcome = JSON.parse(this.decoder.decode(memory.subarray(ptr, ptr + len))) as Outcome;
        // AN ANSWER OF A LIVE QUERY IS BYTES: copied out here, once, before the broker is called again (they are
        // its memory until then), and handed on as a `Uint8Array`. They are never text.
        for (const message of outcome.outside) {
            const at = message.live as unknown as LiveAt | null | undefined;
            if (at) message.live = { block: at.block, pending: at.pending, followed: at.followed, answer: memory.slice(at.ptr >>> 0, (at.ptr >>> 0) + (at.len >>> 0)) };
            // A REPLY'S BYTE VALUES ARE BYTES, the same way: copied out once, each a `Uint8Array` of its own.
            const beside = message.beside as unknown as BesideAt | null | undefined;
            if (beside) message.beside = { marker: beside.marker, bytes: beside.bytes.map((b) => memory.slice(b.ptr >>> 0, (b.ptr >>> 0) + (b.len >>> 0))) };
        }
        // A TRANSACTION'S ONE PACKED RECORD IS BYTES, the same way, AND SO IS A TABLE CALL'S: copied out once, here,
        // before the broker is called again, and handed on as a `Uint8Array` of its own.
        for (const call of outcome.hostCalls) {
            const at = call.packed as unknown as BytesAt | null | undefined;
            call.packed = at ? memory.slice(at.ptr >>> 0, (at.ptr >>> 0) + (at.len >>> 0)) : null;
        }
        return outcome;
    }

    /** `app`'s client plugin was started as `module`: it is delivered its login. */
    addPlugin(app: string, module: PluginModule, now: number): Outcome {
        const schema = module.schema();
        const member = this.members.push(module) - 1;
        // (Before it is added: the broker carries more than one answer only between modules that said contract 6.)
        this.exports.member_contract(member, module.contract);
        const [a, al] = this.put(app);
        const [s, sl] = this.put(schema);
        return this.outcome(this.exports.add_plugin(a, al, member, s, sl, BigInt(Math.floor(now))));
    }

    /** A view of `app` is attached: its plugin's events come out. */
    listen(app: string) {
        const [a, al] = this.put(app);
        this.exports.listen(a, al);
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
     * The answer to `verifiers` for `app`: `packed` is one packed `Verifiers` (./transaction.ts `packVerifiers`),
     * the list as the chain says it (verifiers.ts), each account by its number, or the record that says it could
     * not be read (what waited is refused, and the broker asks again the next time). Copied into the broker's
     * memory as it is.
     */
    setVerifiers(app: string, packed: Uint8Array, now: number): Outcome {
        const [a, al] = this.put(app);
        const [p, pl] = this.put(packed);
        return this.outcome(this.exports.set_verifiers!(a, al, p, pl, BigInt(Math.floor(now))));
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
     * opened (the plugin is not of contract 6, the query is over the size taken).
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

    /**
     * The answer to a host call: `method` is "ok", "error" (json: a string) or "next". A TRANSACTION (`submit`) is
     * answered so only where it FAILED ("error"): what became of one that was applied goes by `hostApplied`, and the
     * broker refuses an "ok" or a "next" for one (the plugin is failed, and the outcome's `error` says why).
     */
    hostReply(id: number, method: "ok" | "error" | "next", json: string, now: number): Outcome {
        const [m, ml] = this.put(method);
        const [j, jl] = this.put(json);
        return this.outcome(this.exports.host_reply(BigInt(id), m, ml, j, jl, BigInt(Math.floor(now))));
    }

    /**
     * WHAT BECAME OF THE TRANSACTION of the host call `id`, which was applied: `applied` is one packed `Applied`
     * (./transaction.ts `packApplied`), copied into the broker's memory as it is. The plugin that submitted is
     * handed it as it came. Bytes that are not exactly that record, or an `id` that is a host call but no
     * transaction, fail that call's plugin, and the outcome's `error` says why.
     */
    hostApplied(id: number, applied: Uint8Array, now: number): Outcome {
        const [a, al] = this.put(applied);
        return this.outcome(this.exports.host_applied(BigInt(id), a, al, BigInt(Math.floor(now))));
    }

    /**
     * THE ANSWER TO THE TABLE CALL `id` (`table_get`, `table_scan`, `table_apply`), and the only way one is given:
     * `body` is one packed record (./table-wire.ts `tableWire`), copied into the broker's memory as it is. Not
     * `failed`: the call's result. `failed`: the packed words of why. Bytes that are not exactly that record, or an
     * `id` that is a host call but no table call, fail that call's plugin, and the outcome's `error` says why; so
     * does `hostReply` for a table call.
     */
    tableReply(id: number, failed: boolean, body: Uint8Array, now: number): Outcome {
        const [b, bl] = this.put(body);
        return this.outcome(this.exports.table_reply(BigInt(id), failed ? 1 : 0, b, bl, BigInt(Math.floor(now))));
    }

    /**
     * A CALL THAT ONLY READS: `call` (with `beside`: `callBeside`) by the view of `app`, with this host's word that
     * nobody pressed anything to have it made (the dock asked an app's plugin for itself: ./frame.ts `onlyReads`).
     * THE RULE IS THE BROKER'S (rust/psibase_broker/src/show.rs): every host call a plugin makes in the chain under
     * it, the asked plugin and every plugin that one calls, which would sign, use the person's keys, reach an outside
     * host or put something before the person is refused there in words, and this host is never handed it. WHICH
     * CALLS ARE IN THE CHAIN is the broker's own record, kept by value with every request the call caused: what a
     * module sends while it is entered for a request of the chain, or for the one answer to a call it sent there,
     * unless it names another open request of its own; and so for as long as what the call caused lives, also once
     * the call itself is over. NOT HELD, THOUGH A READ MAY STAND BEHIND IT: what a plugin does at an item of a stream
     * (also of a subscription a read opened) and at a notification it sent itself (also from inside a read). And what
     * is no read's doing: its page's next call.
     */
    callReads(app: string, method: string, json: string, beside: Beside | undefined, now: number): Outcome {
        for (const bytes of beside?.bytes ?? []) this.exports.beside(...this.put(bytes));
        const [a, al] = this.put(app);
        const [m, ml] = this.put(method);
        const [j, jl] = this.put(json);
        const [k, kl] = this.put(beside?.marker ?? "");
        return this.outcome(this.exports.call_reads(a, al, m, ml, j, jl, k, kl, BigInt(Math.floor(now))));
    }

    /** `live`, for a query that only reads: with the same word, for as long as the query is open. */
    liveReads(app: string, query: Uint8Array, now: number): Outcome {
        const [a, al] = this.put(app);
        const [q, ql] = this.put(query);
        return this.outcome(this.exports.live_reads(a, al, q, ql, BigInt(Math.floor(now))));
    }

    /**
     * THE CALL THAT SHOWS ONE STORED ACTION: `call` (with `beside`: `callBeside`) by the view of `app`, under the
     * `ticket` this host was handed for that action in a host call `show` (shared-ui/lib/show-record.ts). The broker enters it only
     * with an open ticket of `app`'s own: for any other number the outcome's `request` is answered an error
     * (`Outside`), and no plugin is handed anything. The chain under it ONLY READS (which calls are in it is the
     * broker's own record, as for `callReads`), and in it `app`'s plugin is answered the stored action.
     */
    callTicket(app: string, method: string, json: string, beside: Beside | undefined, ticket: bigint, now: number): Outcome {
        for (const bytes of beside?.bytes ?? []) this.exports.beside(...this.put(bytes));
        const [a, al] = this.put(app);
        const [m, ml] = this.put(method);
        const [j, jl] = this.put(json);
        const [k, kl] = this.put(beside?.marker ?? "");
        return this.outcome(this.exports.call_ticket(a, al, m, ml, j, jl, k, kl, ticket, BigInt(Math.floor(now))));
    }

    /** `live`, in the call that shows one stored action: under a `ticket`, as `callTicket` is. */
    liveTicket(app: string, query: Uint8Array, ticket: bigint, now: number): Outcome {
        const [a, al] = this.put(app);
        const [q, ql] = this.put(query);
        return this.outcome(this.exports.live_ticket(a, al, q, ql, ticket, BigInt(Math.floor(now))));
    }

    /**
     * THE ANSWER TO THE HOST CALL `show` numbered `id`, and the only way one is given: its stored actions are shown
     * at `place`, this host's own number for where. What that place held ends, the show's tickets are open there,
     * and only then is the plugin that asked answered. A show is REFUSED by `hostReply` with "error"; an "ok" or a
     * "next" by it is refused (the plugin is failed, and the outcome's `error` says why).
     * WHETHER THE TAKING STOOD is the outcome's `error`: null where the show's tickets are open at `place` now; one
     * sentence where nothing was taken (the show's call is over, it was taken before, or `id` is no open show).
     */
    showTaken(id: number, place: number, now: number): Outcome {
        return this.outcome(this.exports.show_taken(BigInt(id), BigInt(place), BigInt(Math.floor(now))));
    }

    /** The place shows were taken at is gone (its page closed): the tickets of what it held end. */
    placeGone(place: number, now: number): Outcome {
        return this.outcome(this.exports.place_gone(BigInt(place), BigInt(Math.floor(now))));
    }

    /** Time passed: requests whose time is up fail. */
    tick(now: number, pausedMs = 0): Outcome {
        return this.outcome(this.exports.tick(BigInt(Math.floor(now)), BigInt(Math.floor(pausedMs))));
    }
}
