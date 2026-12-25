// @vitest-environment node
// A PAGE'S LIVE QUERY THROUGH THE REAL `supervisor.wasm` AND A REAL CLIENT PLUGIN OF CONTRACT 2, driven by the host
// (host.ts) as a page's frame drives it. No node and no chain: the plugin (rust/psibase_broker/tests/live-plugin)
// keeps one text in memory and answers a live query with the query's bytes and that text.
//
// It runs where both modules are built, and is skipped where they are not:
//
//   (cd rust && cargo build --release -p psibase_broker --target wasm32-unknown-unknown)
//   (cd rust/psibase_broker/tests/live-plugin && cargo build --release --target wasm32-unknown-unknown \
//      && cargo build --release --target wasm32-unknown-unknown --features contract-1 --target-dir target/contract-1)
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { accountName, accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { memoryBackground } from "./background-store";
import { type Channel, ClientHost, type HostDeps, type Payload } from "./host";
import type { SubmitRequest } from "./host";
import { createPql } from "./pql";
import { memorySubscribed } from "./subscribed";
import { type TableChannel, createTableStore, memoryBackend } from "./tables";

const ROOT = resolve(import.meta.dirname, "../../../../../..");
// A build names its own files (the ctest entry `Supervisor-live-wasm-test` of rust/CMakeLists.txt: the
// `supervisor.wasm` the build ships, and the plugin as that entry's two set-up entries build it). Where a file
// is named, nothing is skipped: a named file that is not there fails the test.
const NAMED = [process.env.LIVE_WASM_SUPERVISOR, process.env.LIVE_WASM_PLUGIN, process.env.LIVE_WASM_PLUGIN_OF_CONTRACT_1];
const SUPERVISOR = NAMED[0] ?? `${ROOT}/rust/target/wasm32-unknown-unknown/release/psibase_broker.wasm`;
const PLUGIN = NAMED[1] ?? `${ROOT}/rust/psibase_broker/tests/live-plugin/target/wasm32-unknown-unknown/release/live_plugin.wasm`;
const PLUGIN_OF_CONTRACT_1 =
    NAMED[2] ?? `${ROOT}/rust/psibase_broker/tests/live-plugin/target/contract-1/wasm32-unknown-unknown/release/live_plugin.wasm`;
const built = NAMED.some((file) => file !== undefined) || [SUPERVISOR, PLUGIN, PLUGIN_OF_CONTRACT_1].every((file) => existsSync(file));

const turns = (ms = 30) => new Promise((r) => setTimeout(r, ms));
/** A query that is no text, and what the board answers it with while its text is `text`. */
const QUERY = new Uint8Array([0, 0xff, 0x80, 0xc3, 0x28]);
const answerOf = (text: string) => new Uint8Array([...QUERY, ...new TextEncoder().encode(text)]);

/** A host for nobody (no fuel, no socket) whose app `board` has the plugin at `plugin`. `more`: what a test's host has besides. */
const made = (plugin: string, more: Partial<HostDeps> = {}) => {
    const host = new ClientHost({
        user: "",
        chain: "c0ffee",
        token: () => undefined,
        session: 1,
        broker: () => WebAssembly.compile(readFileSync(SUPERVISOR)),
        loadPlugin: async (app: string) => (app === "board" ? WebAssembly.compile(readFileSync(plugin)) : undefined),
        subscribed: memorySubscribed(),
        now: () => Date.now(),
        setTimeout: (run: () => void, ms: number) => setTimeout(run, ms),
        clearTimeout: (handle: unknown) => clearTimeout(handle as ReturnType<typeof setTimeout>),
        log: () => undefined,
        ...more,
    } as unknown as HostDeps);
    const page = async () => {
        const got: Payload[] = [];
        const channel: Channel = { app: "board", send: (payload) => void got.push(payload) };
        host.attach(channel);
        for (let i = 0; i < 100 && !got.some((p) => p.kind === "state" && p.state.status === "live"); ++i) await turns();
        const of = <K extends Payload["kind"]>(kind: K) => got.filter((p): p is Extract<Payload, { kind: K }> => p.kind === kind);
        let last = 100;
        /** A plain call of the page's, answered. */
        const call = async (method: string, args: object = {}) => {
            const id = ++last;
            host.call(channel, id, method, JSON.stringify(args));
            await turns();
            const reply = of("reply").find((r) => r.id === id);
            if (!reply?.ok) throw new Error(`${method}: ${JSON.stringify(reply)}`);
            return JSON.parse(reply.json) as unknown;
        };
        return { channel, got, of, call };
    };
    return { host, page };
};

describe.skipIf(!built)("a page's live query through the real supervisor.wasm and a plugin of contract 2", () => {
    it("is answered at once and again after a change, in the plugin's own bytes; stopped, the plugin evaluates no more; a page that goes is stopped at the plugin too", async () => {
        const h = made(PLUGIN);
        const board = await h.page();
        h.host.live(board.channel, 1, QUERY);
        await turns();
        expect(board.of("live")).toEqual([{ kind: "live", id: 1, block: 1, pending: false, followed: true, answer: answerOf("first") }]);
        expect(board.of("live")[0].answer).toBeInstanceOf(Uint8Array);
        // What the plugin reads changes: the next answer, unasked. (`pending`: the board says so of a text that ends in `?`.)
        await board.call("write", { text: "second?" });
        expect(board.of("live")).toHaveLength(2);
        expect(board.of("live")[1]).toEqual({ kind: "live", id: 1, block: 2, pending: true, followed: true, answer: answerOf("second?") });
        expect(await board.call("evaluated")).toBe(2);
        // The page stops it: nothing more comes, and the plugin evaluates for nobody.
        h.host.liveStop(board.channel, 1);
        await board.call("write", { text: "third" });
        expect(board.of("live")).toHaveLength(2);
        expect(board.of("live-end")).toEqual([]);
        expect(await board.call("evaluated")).toBe(2);
        // Opened again it is answered as of now; then the page goes away.
        h.host.live(board.channel, 2, QUERY);
        await turns();
        expect(board.of("live")[2]).toEqual({ kind: "live", id: 2, block: 3, pending: false, followed: true, answer: answerOf("third") });
        h.host.detach(board.channel);
        const next = await h.page();
        expect(await next.call("evaluated")).toBe(3);
        await next.call("write", { text: "fourth" });
        expect(await next.call("evaluated")).toBe(3);
        expect(board.of("live")).toHaveLength(3);
        h.host.end();
    });

    it("stays open, with nothing said, for as long as what it reads does not change: past the time a request has", async () => {
        let now = 1_000_000;
        const h = made(PLUGIN);
        (h.host as unknown as { deps: { now(): number } }).deps.now = () => now;
        const board = await h.page();
        h.host.live(board.channel, 1, QUERY);
        await turns();
        expect(board.of("live")).toHaveLength(1);
        // Ten times a request's time later the broker is told the time, and the query is as it was.
        now += 10 * 120_000;
        const inner = h.host as unknown as { broker: { tick(now: number): unknown }; process(outcome: unknown): void };
        inner.process(inner.broker.tick(now));
        expect(board.of("live-end")).toEqual([]);
        await board.call("write", { text: "later" });
        expect(board.of("live").at(-1)).toEqual({ kind: "live", id: 1, block: 2, pending: false, followed: true, answer: answerOf("later") });
        // (`followed`: the board says it is not of a text that ends in `~`; the plugin's word reaches the page as it is.)
        await board.call("write", { text: "away~" });
        expect(board.of("live").at(-1)).toEqual({ kind: "live", id: 1, block: 3, pending: false, followed: false, answer: answerOf("away~") });
        h.host.end();
    });

    it("ends in words when the plugin's answer is more than a stream carries", async () => {
        const h = made(PLUGIN);
        const board = await h.page();
        h.host.live(board.channel, 1, new TextEncoder().encode("big"));
        await turns(200);
        expect(board.of("live")).toEqual([]);
        const ends = board.of("live-end");
        expect(ends).toHaveLength(1);
        expect(ends[0].message).toMatch(/ bytes is more than a stream carries \(8388608 bytes\)$/);
        h.host.end();
    });

    it("of a plugin exported without a contract is refused in words, and the plugin is not asked; its calls are answered as ever", async () => {
        const h = made(PLUGIN_OF_CONTRACT_1);
        const board = await h.page();
        h.host.live(board.channel, 1, QUERY);
        await turns();
        expect(board.of("live-end")).toEqual([
            { kind: "live-end", id: 1, message: "board's client plugin answers no live query: it is of contract 1, and only a module of contract 2 answers more than once" },
        ]);
        expect(await board.call("evaluated")).toBe(0);
        h.host.end();
    });
});

// THE BYTE VALUES OF A PAGE'S CALL THROUGH THE SAME TWO REAL MODULES (host.ts `call`, broker.ts `callBeside`,
// rust/psibase_broker/src/wasm.rs `beside`, `call_beside`): the plugin's `turned(image, name)` answers with the
// bytes it was given, last first, and how many they were. Packed and unpacked as a page's library does
// (common-lib `packBeside`, `unpackBeside`).
describe.skipIf(!built)("the byte values of a page's call through the real supervisor.wasm and a real plugin", () => {
    /** Every byte value there is, and some that are no text in any encoding: a hop that made text or numbers of them would not give them back. */
    const IMAGE = new Uint8Array([...Array(256).keys(), 0xff, 0xfe, 0, 0xc3, 0x28, 0x0a]);
    /** A page's call with byte values, as its library makes it; the reply as the page is sent it. */
    const call = async (h: ReturnType<typeof made>, board: Awaited<ReturnType<ReturnType<typeof made>["page"]>>, id: number, method: string, args: object, how: { marker?: string; alter?: (json: string) => string } = {}) => {
        const { packBeside } = await import("@psibase/common-lib/messaging");
        const packed = packBeside(args, how.marker);
        h.host.call(board.channel, id, method, how.alter ? how.alter(packed.json) : packed.json, packed.beside);
        await turns();
        return { reply: board.of("reply").find((r) => r.id === id), packed };
    };

    for (const [name, plugin] of [
        ["of contract 2", PLUGIN],
        ["exported without a contract", PLUGIN_OF_CONTRACT_1],
    ] as const)
        it(`a plugin ${name} is given the bytes the page gave and its answer's bytes come back as bytes, each one as it is`, async () => {
            const { unpackBeside } = await import("@psibase/common-lib/messaging");
            const h = made(plugin);
            const board = await h.page();
            const { reply, packed } = await call(h, board, 1, "turned", { image: IMAGE, name: "me" });
            // (What went in held no text and no number of the image.)
            expect(packed.json).toBe(`{"image":"${packed.beside.marker}00000000","name":"me"}`);
            if (!reply?.ok) throw new Error(JSON.stringify(reply));
            expect(reply.beside!.bytes).toHaveLength(1);
            expect(reply.beside!.bytes[0]).toBeInstanceOf(Uint8Array);
            expect(reply.json).toBe(`{"name":"me","count":${IMAGE.length},"image":"${reply.beside!.marker}00000000"}`);
            const got = unpackBeside(reply.json, reply.beside!) as { name: string; count: number; image: Uint8Array };
            expect(got.image).toBeInstanceOf(Uint8Array);
            expect([...got.image]).toEqual([...IMAGE].reverse());
            expect([got.name, got.count]).toEqual(["me", IMAGE.length]);
            h.host.end();
        });

    it("an empty byte value, and one of a megabyte, are carried as they are", async () => {
        const { unpackBeside } = await import("@psibase/common-lib/messaging");
        const h = made(PLUGIN);
        const board = await h.page();
        const none = await call(h, board, 1, "turned", { image: new Uint8Array(0), name: "" });
        if (!none.reply?.ok) throw new Error(JSON.stringify(none.reply));
        expect(unpackBeside(none.reply.json, none.reply.beside!)).toEqual({ name: "", count: 0, image: new Uint8Array(0) });
        const big = Uint8Array.from({ length: 1024 * 1024 }, (_, i) => (i * 31 + (i >> 8)) & 0xff);
        const sent = await call(h, board, 2, "turned", { image: big, name: "big" });
        if (!sent.reply?.ok) throw new Error(JSON.stringify(sent.reply));
        const got = unpackBeside(sent.reply.json, sent.reply.beside!) as { count: number; image: Uint8Array };
        expect(got.count).toBe(big.length);
        expect(Buffer.from(got.image).equals(Buffer.from(big).reverse())).toBe(true);
        // And many calls leave the module able to take the next (what was given is let go of).
        for (let i = 0; i < 20; ++i) expect((await call(h, board, 10 + i, "turned", { image: big, name: "again" })).reply?.ok).toBe(true);
        h.host.end();
    });

    it("a byte value where the method takes text, or where it takes nothing of that name, is refused in words and the plugin is not called", async () => {
        const h = made(PLUGIN);
        const board = await h.page();
        const asText = await call(h, board, 1, "write", { text: IMAGE });
        expect(asText.reply).toMatchObject({ ok: false, source: "host", code: "bad-arguments", message: "the arguments of write(text: string): a byte value was sent where text is taken" });
        const unknown = await call(h, board, 2, "turned", { image: IMAGE, name: "x", other: new Uint8Array([1]) });
        expect(unknown.reply).toMatchObject({ ok: false, source: "host", code: "bad-arguments" });
        expect((unknown.reply as { message: string }).message).toMatch(/the byte value 1 was sent where the method takes no bytes$/);
        const none = await call(h, board, 3, "evaluated", { image: IMAGE });
        expect((none.reply as { message: string }).message).toMatch(/the byte value 0 was sent where the method takes no bytes$/);
        // (The text the board holds is the one it began with: nothing was written.)
        h.host.live(board.channel, 9, QUERY);
        await turns();
        expect(board.of("live")[0].answer).toEqual(answerOf("first"));
        h.host.end();
    });

    it("more than 8 MiB of byte values is refused by the host in words; hex text in a call with byte values, and a call without any, are read as before", async () => {
        const h = made(PLUGIN);
        const board = await h.page();
        h.host.call(board.channel, 1, "turned", "{}", { marker: "0".repeat(32), bytes: [new Uint8Array(8 * 1024 * 1024 + 1)] });
        await turns();
        expect(board.of("reply").find((r) => r.id === 1)).toMatchObject({ ok: false, code: "bad-arguments", message: "the byte values of a call are bytes, at most 8388608 of them together (8 MiB)" });
        // A call without byte values: hex text in, hex text out, nothing beside (the form it had).
        h.host.call(board.channel, 2, "turned", JSON.stringify({ image: "0001FF", name: "hex" }));
        await turns();
        expect(board.of("reply").find((r) => r.id === 2)).toEqual({ kind: "reply", id: 2, ok: true, json: `{"name":"hex","count":3,"image":"FF0100"}` });
        // A list of numbers was never bytes to the plugin's schema, and is not now.
        h.host.call(board.channel, 3, "turned", JSON.stringify({ image: [0, 1, 255], name: "numbers" }));
        await turns();
        expect(board.of("reply").find((r) => r.id === 3)).toMatchObject({ ok: false, code: "bad-arguments" });
        h.host.end();
    });
});

// SENDING IN THE BACKGROUND THROUGH THE SAME TWO REAL MODULES (../../../BACKGROUND-SEND.md). The board's plugin asks
// the person once (`host::background_ask`), asks for one wake (`host::wake_at`) and, when the wake comes, sends its
// own action under its words with nobody's call behind it (`submit_under`). What the broker stamps on that
// transaction and hands on beside it (`permission`: rust/psibase_broker/src/wasm.rs, `host_call`) is the real one
// here, and so is the JSON of the three calls and of their answers. The dock is told of what was sent, once, in the
// words the real plugin gave and the real broker handed on.
// The clock and every wait of a second or more are the test's own; each wait here is for the thing itself.
describe.skipIf(!built)("sending in the background through the real supervisor.wasm and a real plugin", () => {
    /** The host's clock at the start (ms), and the board's time: an hour on (unix seconds). */
    const T0 = 1_800_000_000_000;
    const AT = T0 / 1000 + 3600;
    const WORDS = "stamp the board at its time";
    const REASON = "Stamp the board when its time comes";
    const OFF = `host: no page asked for this transaction: "Background transactions" is not switched on for board as alice on this device`;
    type Timer = { run: () => void; ms: number; cleared: boolean; real?: ReturnType<typeof setTimeout> };

    /** A host for alice (no fuel app, no node) whose app `board` has the plugin, with a page of it open in the dock. */
    const signedIn = async () => {
        const clock = { now: T0 };
        const timers: Timer[] = [];
        const submitted: SubmitRequest[] = [];
        const store = memoryBackground();
        /** Looked at again each time the host says, sets or sends something. */
        const looks: (() => void)[] = [];
        const happened = () => looks.splice(0).forEach((look) => look());
        const until = <T>(look: () => T | undefined | false) =>
            new Promise<T>((resolve) => {
                const again = () => {
                    const found = look();
                    if (found) resolve(found);
                    else looks.push(again);
                };
                again();
            });
        const host = new ClientHost({
            user: "alice",
            chain: "c0ffee",
            token: () => undefined,
            session: 1,
            broker: () => WebAssembly.compile(readFileSync(SUPERVISOR)),
            loadPlugin: async (app: string) => (app === "board" ? WebAssembly.compile(readFileSync(PLUGIN)) : undefined),
            subscribed: memorySubscribed(),
            backgroundStore: store,
            submit: async (request: SubmitRequest) => (submitted.push(request), happened(), { id: "tx1", block: 12 }),
            headStamp: async () => 12,
            query: async () => {
                throw new Error("no node is asked here");
            },
            now: () => clock.now,
            // A wait of a second or more is the test's to end (a wake); the host's own short turns run as they are.
            setTimeout: (run: () => void, ms: number) => {
                const timer: Timer = { run, ms, cleared: false };
                if (ms < 1000) timer.real = setTimeout(run, ms);
                timers.push(timer);
                happened();
                return timer;
            },
            clearTimeout: (handle: unknown) => {
                const timer = handle as Timer | undefined;
                if (!timer) return;
                timer.cleared = true;
                clearTimeout(timer.real);
            },
            log: () => undefined,
        } as unknown as HostDeps);
        const got: Payload[] = [];
        const channel: Channel = { app: "board", shell: "home", page: true, send: (payload) => (got.push(payload), happened()) };
        host.attach(channel);
        await until(() => got.some((p) => p.kind === "state" && p.state.status === "live"));
        const of = <K extends Payload["kind"]>(kind: K) => got.filter((p): p is Extract<Payload, { kind: K }> => p.kind === kind);
        let last = 100;
        /** A call of the board's page to the board's plugin, answered. */
        const call = async (method: string, args: object = {}) => {
            const id = ++last;
            host.call(channel, id, method, JSON.stringify(args));
            const reply = await until(() => of("reply").find((r) => r.id === id));
            if (!reply.ok) throw new Error(`${method}: ${JSON.stringify(reply)}`);
            return JSON.parse(reply.json) as unknown;
        };
        /** The waits of a second or more that are set and not ended. */
        const waits = () => timers.filter((t) => !t.cleared && t.ms >= 1000);
        return { host, clock, timers, waits, submitted, store, until, channel, of, call };
    };

    it("the board asks the person once, is woken at its time and not before, and what it then sends of its own accord is signed under its words; switched off, its next is refused and told why", async () => {
        const h = await signedIn();
        // Never asked: not on.
        expect(await h.call("may")).toBe(false);
        // The board's page has its plugin ask: the dock is asked on that page's channel, in the board's own words,
        // and the dock's answer is the call's.
        const asking = h.call("ask", { reason: REASON });
        const asked = await h.until(() => h.of("dock-background-ask")[0]);
        expect(asked).toEqual({ kind: "dock-background-ask", session: 1, ask: asked.ask, app: "board", reason: REASON });
        h.host.backgroundAnswered(h.channel, asked.ask, "allow");
        expect(await asking).toBe(true);
        expect(await h.store.get("c0ffee", "alice", "board")).toMatchObject({ on: true, reason: REASON });
        expect(await h.call("may")).toBe(true);
        // One wake, an hour on: the call that asked for it is answered at once, and the host waits the hour.
        await h.call("arm", { at: AT, words: WORDS });
        const hour = await h.until(() => h.waits().find((t) => t.ms === 3_600_000));
        expect(h.waits().filter((t) => t.ms === 3_600_000)).toEqual([hour]);
        // The timer comes a second early: the board is not woken; the host waits the second that is left.
        h.clock.now = AT * 1000 - 1000;
        const before = h.timers.length;
        hour.run();
        expect(h.timers.slice(before).map((t) => t.ms)).toEqual([1000]);
        expect(h.submitted).toEqual([]);
        // At its time the board is woken, and sends.
        const second = h.timers[before];
        h.clock.now = AT * 1000;
        second.run();
        expect(await h.call("sent", { count: 1 })).toEqual(["applied tx1"]);
        // THE DOCK IS TOLD, on the board's page's channel: the board, when, applied, no fuel figure, and the board's words as the board gave them.
        const told = [{ kind: "dock-background-acted", session: 1, app: "board", at: AT * 1000, fuel: "", applied: true, words: WORDS }];
        expect(h.of("dock-background-acted")).toEqual(told);
        // What was signed: the board's own action, as the board's own (nobody's call at its root, nothing to
        // confirm, no other app's part), through the board's open page, marked with the words it was sent under.
        expect(h.submitted).toEqual([
            {
                actions: [{ service: "board", method: "stamp", data: new Uint8Array([1, 2, 3]) }],
                confirm: false,
                app: "board",
                origin: "board",
                under: "board",
                fuel: 0,
                background: { words: WORDS },
                channel: h.channel,
            },
        ]);
        // The person switches it off: the board's next (its time is past: woken at once) is refused, and is told why.
        await h.store.set("c0ffee", "alice", "board", false);
        expect(await h.call("may")).toBe(false);
        await h.call("arm", { at: AT - 60, words: WORDS });
        expect(await h.call("sent", { count: 2 })).toEqual(["applied tx1", OFF]);
        expect(h.submitted).toHaveLength(1);
        // (Nothing was sent for it, and nothing more is told.)
        expect(h.of("dock-background-acted")).toEqual(told);
        h.host.end();
    });

    it("a wake that a later one replaces ends in words; and what the board sends without words is refused in words", async () => {
        const h = await signedIn();
        await h.store.set("c0ffee", "alice", "board", true, REASON);
        await h.call("arm", { at: AT, words: WORDS });
        const first = await h.until(() => h.waits().find((t) => t.ms === 3_600_000));
        // A second wake, for a time that is past: the first ends, told so; the second comes at once, and its
        // transaction (no words) is refused.
        await h.call("arm", { at: AT - 7200, words: "" });
        expect(await h.call("sent", { count: 2 })).toEqual([
            "wake: host: wake_at: replaced by a later wake",
            "host: no page asked for this transaction: the words it is sent under: no words",
        ]);
        expect(first.cleared).toBe(true);
        expect([h.submitted, h.of("dock-background-acted")]).toEqual([[], []]);
        h.host.end();
    });
});

// WHAT ACCOUNTS ARE CALLED, THROUGH THE SAME TWO REAL MODULES: the plugin's `named(numbers)` asks the host
// `account_names` and its `account(spelling)` asks `account_of` (psibase_client_plugin::host), as any plugin
// does. The real broker stamps the asking app and writes 64-bit numbers as strings of digits both ways
// (rust/psibase_broker/src/wasm.rs); the host (host.ts) answers from a played Accounts, through its own
// resolver (pql.ts). The rule itself is account-names.test.ts's: here it is the wire between the two.
describe.skipIf(!built)("a plugin's account_names and account_of through the real supervisor.wasm and a real plugin", () => {
    const long = accountNumberFromString("a-very-long-account-name");
    const alice = accountNumberFromString("alice");
    const unregistered = accountNumberFromString("another-long-name-12345");
    /** A host (of `user`; none: nobody's) whose Accounts has the one long name; every request to it, as the texts of the numbers asked. */
    const named = (plugin: string, user = "") => {
        const asked: string[][] = [];
        const pql = createPql({
            schema: async () => undefined,
            post: async (app, _contentType, body) => {
                expect(app).toBe("accounts");
                const query = new TextDecoder().decode(body);
                const list = JSON.parse(query.slice(query.indexOf("["), query.lastIndexOf("]") + 1)) as string[];
                asked.push(list);
                const said = list.map((text) => (text === accountName(long) ? "a-very-long-account-name" : null));
                return { body: new TextEncoder().encode(JSON.stringify({ data: { accountNames: said } })), block: 0 };
            },
        });
        return { ...made(plugin, { pql, user }), asked };
    };

    for (const [name, plugin] of [
        ["of contract 2", PLUGIN],
        ["exported without a contract", PLUGIN_OF_CONTRACT_1],
    ] as const)
        it(`a plugin ${name} is answered the names in the order it asked, and the number of a typed name, each 64 bits whole`, async () => {
            const h = named(plugin);
            const board = await h.page();
            // (The numbers are above what a JSON number holds: a hop that made numbers of them would not give them back.)
            expect(long > BigInt(Number.MAX_SAFE_INTEGER)).toBe(true);
            expect(await board.call("named", { numbers: [String(long | 2n), String(alice), String(unregistered)] })).toEqual([
                "a-very-long-account-name+2",
                "alice",
                accountName(unregistered),
            ]);
            // One request for the two that are not readable, asked as the app the broker says: the same again asks only for the miss.
            expect(h.asked).toEqual([[accountName(long), accountName(unregistered)]]);
            expect(await board.call("named", { numbers: [String(long)] })).toEqual(["a-very-long-account-name"]);
            expect(h.asked).toHaveLength(1);
            // A number that fits a JSON number is written as one by the broker (`e` is 2^52, and nobody is 0): read all the same.
            expect(await board.call("named", { numbers: [String(accountNumberFromString("e")), "0"] })).toEqual(["e", ""]);
            expect(h.asked).toHaveLength(1);
            // A typed name: its number in digits, whole; none where nobody registered it. Nobody is signed in: the user's number is 0
            // (which the broker writes a page as the JSON number it fits).
            expect(await board.call("account", { spelling: "a-very-long-account-name" })).toEqual({ number: String(long), me: 0, mine: false });
            expect(await board.call("account", { spelling: "another-long-name-12345" })).toEqual({ number: null, me: 0, mine: false });
            expect(await board.call("account", { spelling: "Not A Name" })).toEqual({ number: null, me: 0, mine: false });
            expect(h.asked.slice(1)).toEqual([[accountName(long)], [accountName(unregistered)]]);
            // More than the host names at once: the host's refusal is the plugin's call's failure, in the host's words.
            h.asked.length = 0;
            const crowd = Array.from({ length: 65 }, (_, i) => String(long + (BigInt(i + 1) << 8n)));
            await expect(board.call("named", { numbers: crowd })).rejects.toThrow(/at most 64 accounts are named at once: 65 were asked/);
            expect(h.asked).toEqual([]);
            h.host.end();
        });

    it("the signed-in user's number is the number of the name signed in with, where that name is not readable from it", async () => {
        const h = named(PLUGIN, "a-very-long-account-name");
        const board = await h.page();
        expect(await board.call("account", { spelling: "a-very-long-account-name" })).toEqual({ number: String(long), me: String(long), mine: true });
        expect(await board.call("account", { spelling: "alice" })).toEqual({ number: null, me: String(long), mine: false });
        h.host.end();
    });
});

// A ROW OF A KEPT TABLE CHANGED UNDER A PLUGIN (tables.ts `watch`; host.ts `plugin`; the broker's export
// `table_changed`; the runtime's `export!`). Where each page has its own host (Safari's engine), two tabs are two
// hosts, two brokers and two instances of one plugin over the same rows. Here: two hosts, each with its own real
// `supervisor.wasm` and its own instance of the real board plugin, whose stores are over ONE set of rows and one
// stand-in for this origin's BroadcastChannel. The board has the host keep a row in each bucket (`Pinned`: shared;
// `Jotted`: local) and does not announce its own writes to its live queries: what answers a query again here is
// the host's word alone.
describe.skipIf(!built)("a row a plugin kept through one host shows in another host's live query (the real supervisor.wasm, two instances of a real plugin)", () => {
    const hub = () => {
        const listeners = new Map<string, ((message: unknown) => void)[]>();
        const posted: unknown[] = [];
        const channel = (name: string): TableChannel => ({
            post: (message) => {
                posted.push(message);
                for (const heard of listeners.get(name) ?? []) heard(structuredClone(message));
            },
            listen: (heard) => void (listeners.get(name) ?? listeners.set(name, []).get(name)!).push(heard),
        });
        return { channel, posted };
    };
    const text = (payload: Payload | undefined) => (payload?.kind === "live" ? new TextDecoder().decode(payload.answer) : undefined);
    /** What a page was answered for its live query `id`, in order. (Which of two queries is answered first is not promised: one reads its rows through the host, the other answers from memory.) */
    const answered = (live: Payload[], id: number) => live.filter((payload) => payload.kind === "live" && payload.id === id).map(text);
    const KEPT = new TextEncoder().encode("kept");
    const HELD = new TextEncoder().encode("held");
    /** Two hosts of one user over the same rows; `user`: who the second is for. */
    const pair = (user = "") => {
        const kept = memoryBackend();
        const air = hub();
        const one = made(PLUGIN, { tables: createTableStore("", kept, undefined, { chain: "c0ffee", channel: air.channel }) });
        const two = made(PLUGIN, { user, tables: createTableStore(user, kept, undefined, { chain: "c0ffee", channel: air.channel }) });
        return { one, two, air };
    };

    it("with no call of that page and no reload: a table of each bucket, read each time or held in memory; the plugin is given the table and the key, never the row", async () => {
        const { one, two, air } = pair();
        const writer = await one.page();
        const reader = await two.page();
        two.host.live(reader.channel, 1, KEPT);
        two.host.live(reader.channel, 2, HELD);
        one.host.live(writer.channel, 1, KEPT);
        await turns();
        expect([answered(reader.of("live"), 1), answered(reader.of("live"), 2)]).toEqual([["pinned= jotted="], [""]]);
        const evaluated = (await writer.call("evaluated")) as number;
        // The first host's plugin pins a text (the table for all devices of the user).
        await writer.call("pin", { text: "milk" });
        await turns();
        expect([answered(reader.of("live"), 1), answered(reader.of("live"), 2)]).toEqual([
            ["pinned= jotted=", "pinned=milk jotted="],
            ["", "milk"],
        ]);
        // The second host's plugin was told the table and the key (the row's key is the number 0, one byte), as the host's word.
        expect(await reader.call("taken")).toEqual(["Pinned: 00"]);
        // What travelled between the hosts names the table and the key and holds no row.
        expect(air.posted.map((message) => (message as { changed: unknown }).changed)).toEqual([[["Pinned", ["00"]]]]);
        expect(JSON.stringify(air.posted)).not.toContain(Buffer.from("milk").toString("hex").toUpperCase());
        // THE WRITER IS NOT TOLD OF ITS OWN WRITE: its plugin was given no word, and its open query was not evaluated again.
        expect([await writer.call("taken"), await writer.call("evaluated"), writer.of("live").map(text)]).toEqual([[], evaluated, ["pinned= jotted="]]);
        // The table for this device, the same way (another tab is the same device).
        await writer.call("jot", { text: "eggs" });
        await turns();
        expect([answered(reader.of("live"), 1).at(-1), await reader.call("taken")]).toEqual(["pinned=milk jotted=eggs", ["Pinned: 00", "Jotted: 00"]]);
        // And back: what the second pins, the first's page is shown.
        await reader.call("pin", { text: "tea" });
        await turns();
        expect([writer.of("live").map(text), await writer.call("taken")]).toEqual([["pinned= jotted=", "pinned=tea jotted=eggs"], ["Pinned: 00"]]);
        one.host.end();
        two.host.end();
    });

    it("a host for another user, over the same rows' store and the same channel, is told nothing", async () => {
        const { one, two } = pair("bob");
        const writer = await one.page();
        const reader = await two.page();
        two.host.live(reader.channel, 1, KEPT);
        await turns();
        await writer.call("pin", { text: "milk" });
        await turns();
        // Its plugin was given no word, and its page no other answer.
        expect([await reader.call("taken"), reader.of("live").map(text)]).toEqual([[], ["pinned= jotted="]]);
        one.host.end();
        two.host.end();
    });

    it("the broker tells only the plugin of the app named: a word for an app that has no plugin here, or that is no app's name, reaches nobody", async () => {
        const { two } = pair();
        const reader = await two.page();
        two.host.live(reader.channel, 1, KEPT);
        await turns();
        const broker = (two.host as unknown as { broker: { tableChanged(app: string, table: string, keys: string[], now: number): { error: string | null } } }).broker;
        for (const app of ["chat", "board/view", "", "x-board"]) broker.tableChanged(app, "Pinned", ["00"], Date.now());
        // A word for the board that is not a table and its keys is refused by the broker, and tells nobody.
        expect(broker.tableChanged("board", "Pinned", ["zz"], Date.now()).error).toBe("table_changed: not a table and its keys");
        expect(await reader.call("taken")).toEqual([]);
        // The word proper, for the board: taken, with keys of either case of hex.
        expect(broker.tableChanged("board", "Pinned", ["0a", "0B"], Date.now()).error).toBe(null);
        expect(await reader.call("taken")).toEqual(["Pinned: 0A 0B"]);
        two.host.end();
    });
});
