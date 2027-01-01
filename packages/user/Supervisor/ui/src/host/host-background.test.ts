// @vitest-environment node
// SENDING IN THE BACKGROUND, in the host (host.ts; ../../../BACKGROUND-SEND.md): a transaction no page asked for is
// signed only by the rule, and refused with which condition failed; a plugin can know whether the person's switch is
// on, its app can ask the person once, and it can be woken at a time. And every one that is signed and sent is told
// to the person in the dock, once, when the network's answer is known.
//
// No broker runs here: the host is handed the broker's host calls as records, and what it would answer is recorded.
// A transaction is handed to it as the broker hands one out, ONE PACKED RECORD (../test/handed-out.ts writes it from
// what a test says by name), and what the host answers one that was applied is read from the packed `Applied`.
// Nothing waits on a clock: the clock and the timers are the test's own, and every wait is for the thing itself.
import { describe, expect, it } from "vitest";

import { REASON_MAX, TIMER_MAX_MS, WORDS_MAX, notInBackground } from "./background";
import { type BackgroundStore, memoryBackground } from "./background-store";
import type { HostCall, Outcome } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload, type SubmitRequest, type Submitted, pageThatAsked } from "./host";
import { accountNumber, methodNumber } from "./transaction";
import { accountName } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { type Account, type WrittenHostCall, type WrittenSend, appliedOf, handedOut } from "../test/handed-out";
import { channelOf, spelt } from "../test/named";

const CHAIN = "c0ffee";
/** The host's clock at the start (ms). */
const T0 = 1_800_000_000_000;
const WORDS = "cancel order 7 at its time";
const REASON = "Cancel your orders when they expire";

type Timer = { run: () => void; ms: number; cleared: boolean };
type Answer = { method: string; value: unknown };

/** A store whose reads wait until they are let go: what happens between a read's start and its answer is the test's. */
const held = (store: BackgroundStore) => {
    let release!: () => void;
    const gate = new Promise<void>((r) => (release = r));
    return { store: { ...store, get: async (...a: Parameters<BackgroundStore["get"]>) => (await gate, store.get(...a)) } as BackgroundStore, release };
};

const made = (options: { user?: string; told?: string; store?: BackgroundStore | null } = {}) => {
    const store = options.store === null ? undefined : (options.store ?? memoryBackground());
    const clock = { now: T0 };
    const timers: Timer[] = [];
    const submitted: SubmitRequest[] = [];
    /** What becomes of each transaction handed on to be signed, in turn. None said: applied in block 12. */
    const fates: ((request: SubmitRequest) => Promise<Submitted>)[] = [];
    const logged: string[] = [];
    const answers = new Map<number, Answer>();
    const waiting = new Map<number, (answer: Answer) => void>();
    /** For each transaction, whether the person's waiting keys were allowed to ride it. */
    const publishedWith: boolean[] = [];
    const host = new ClientHost({
        user: options.user ?? "alice",
        ...(options.told ? { told: options.told } : {}),
        chain: CHAIN,
        session: 3,
        submit: async (request: SubmitRequest) => (submitted.push(request), (fates.shift() ?? (async () => ({ block: 12 })))(request)),
        query: async () => {
            throw new Error("the node is asked nothing here");
        },
        // (The node's head: the block the transactions here are applied in.)
        headStamp: async () => 12,
        now: () => clock.now,
        setTimeout: (run: () => void, ms: number) => {
            const timer = { run, ms, cleared: false };
            timers.push(timer);
            return timer;
        },
        clearTimeout: (handle: unknown) => {
            if (handle) (handle as Timer).cleared = true;
        },
        log: (line: string) => void logged.push(line),
        ...(store ? { backgroundStore: store } : {}),
    } as unknown as HostDeps);
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number }>;
        channels: Set<Channel>;
        plugins: Map<string, Promise<boolean>>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, json: string): void;
        applied(id: number, packed: Uint8Array): void;
        process(outcome: Outcome): void;
        pendingKeys: unknown;
    };
    const answered = (id: number, answer: Answer) => {
        answers.set(id, answer);
        waiting.get(id)?.(answer);
    };
    inner.answer = (id, method, json) => answered(id, { method, value: JSON.parse(json) as unknown });
    // (A transaction that was applied is answered by one packed `Applied`, and by nothing written as JSON: noted as `applied`, with the members the record has.)
    inner.applied = (id, packed) => answered(id, { method: "applied", value: appliedOf(packed) });
    inner.pendingKeys = {
        suffix: async (_app: string, _count: number, allowed: boolean) => (publishedWith.push(allowed), { actions: [], account: false, carrier: "" }),
        applied: () => undefined,
        failed: async () => undefined,
    };
    /**
     * A channel the host has attached. The default is a page of `app` that the dock carries. ONE THAT SHOWS A STORED
     * ACTION (`ticket`) is attached by the host itself, which alone says where it keeps one (its app has no plugin
     * here: nothing is started for it).
     */
    const page = (app: string, change: Partial<Channel> = {}, at: "dock" | "own address" = "dock") => {
        const sent: Payload[] = [];
        const told: (() => void)[] = [];
        const channel: Channel = channelOf({ app, ...(at === "dock" ? { shell: "home" } : {}), page: true, send: (p) => (sent.push(p), told.splice(0).forEach((run) => run())), ...change });
        if (channel.page !== true) delete channel.page;
        if (channel.ticket === undefined) inner.channels.add(channel);
        else {
            inner.plugins.set(app, Promise.resolve(false));
            host.attach(channel);
        }
        const of = <K extends Payload["kind"]>(kind: K) => sent.filter((p): p is Extract<Payload, { kind: K }> => p.kind === kind);
        /** The first payload of `kind` this channel is sent. */
        const first = <K extends Payload["kind"]>(kind: K) =>
            new Promise<Extract<Payload, { kind: K }>>((resolve) => {
                const look = () => (of(kind)[0] ? resolve(of(kind)[0]) : void told.push(look));
                look();
            });
        return { channel, sent, of, first };
    };
    let last = 100;
    /** A host call as the broker stamps one that `ex`'s plugin makes of its own accord (no page's call at its root). */
    const call = (method: string, args: unknown = {}, change: Partial<WrittenHostCall> = {}) => {
        const id = ++last;
        inner.hostCall(handedOut({ id, from: "ex", app: "ex", origin: "ex", root: 0, own: false, method, json: JSON.stringify(args), notification: false, confirm: false, ...change }));
        return id;
    };
    /** The same, made inside the call `root` that `channel`'s page made of its own app's plugin. */
    const callIn = (channel: Channel, root: number, method: string, args: unknown = {}, change: Partial<WrittenHostCall> = {}) => {
        inner.open.set(root, { channel, id: root });
        return call(method, args, { from: channel.app, app: channel.app, origin: channel.app, root, own: true, ...change });
    };
    /** The page's call `root` is answered by its plugin: it is open no more. */
    const over = (root: number) => inner.process({ error: null, request: 0, hostCalls: [], outside: [{ to: "x", from: "x", inReplyTo: root, method: "ok", json: "null" }], log: [], nextDeadline: 0 } as unknown as Outcome);
    const answerTo = (id: number) => new Promise<Answer>((resolve) => (answers.has(id) ? resolve(answers.get(id)!) : void waiting.set(id, resolve)));
    /** The timers that are set and not cleared. */
    const pending = () => timers.filter((t) => !t.cleared);
    return { host, store, clock, timers, pending, submitted, fates, logged, answers, publishedWith, page, call, callIn, over, answerTo };
};

/** The broker's `submit` body: bytes in hex text. */
const tx = (...services: string[]) => ({ actions: services.map((service) => ({ service, method: "cancel", data: "010203" })), evidence: null, evidence_by: null });
/** What the broker says of a `submit_under` that `ex`'s plugin sent of its own accord (rust/psibase_broker: `under` is the plugin's own app, `permission` its words). */
const UNDER = { under: "ex", joined: [], permission: WORDS };
const no = (why: string): Answer => ({ method: "error", value: `host: no page asked for this transaction: ${why}` });
const OFF = `"Background transactions" is not switched on for ex as alice on this device`;
/** Why it is not signed where the app is open at its own address only: the person could not be told of it. */
const NOT_TOLD = "no page of ex is open in Home, where the person is told of each transaction sent in the background";

/** A host for alice with a page of ex open in the dock and the switch as said. */
const ready = async (on: boolean | "never asked" = true, options: Parameters<typeof made>[0] = {}) => {
    const h = made(options);
    if (on !== "never asked") await h.store!.set(CHAIN, "alice", "ex", on, REASON);
    const p = h.page("ex");
    return { ...h, p };
};

describe("A TRANSACTION IS READ FROM ITS ONE PACKED RECORD, each account and method by its number (host.ts `handedOut`, `submit`; ./transaction.ts `callOf`)", () => {
    const send = (service: Account, method: string | bigint): WrittenSend => ({ actions: [{ service, method, data: "010203" }], evidence: null, evidence_by: null });
    /** An app's name that its number does not spell: it is numbered by a hash, as the tree's codec numbers a name of this length. */
    const LONG = "an-app-with-a-long-name";
    /** A method's number that spells no name (the broker's own case `hashed-service-and-hashed-method`). */
    const HASHED_METHOD = 12260055885296307062n;
    // THE FAULT: a number is made a double on the way (its low bits are lost), or a name is made of it and numbered again.
    it("what is handed on to be signed holds each action by the two numbers the record holds, whole: the service of an app numbered by a hash, and a method numbered by one", async () => {
        const h = made();
        const p = h.page(LONG);
        const service = accountNumber(LONG)!;
        // (The name is one its number does not give back, and the number is more than a double holds exactly.)
        expect([accountName(service).startsWith("#"), BigInt(Number(service)) === service, BigInt(Number(HASHED_METHOD)) === HASHED_METHOD]).toEqual([true, false, false]);
        expect((await h.answerTo(h.callIn(p.channel, 8, "submit", undefined, { send: send(service, HASHED_METHOD) }))).method).toBe("applied");
        expect(h.submitted.map((s) => s.actions.map((a) => [a.service, a.method, [...a.data]]))).toEqual([[[service, HASHED_METHOD, [1, 2, 3]]]]);
        // (And a name its number spells, as every other test here writes one: the same two numbers the tree's codec gives the names.)
        const ex = h.page("ex");
        expect((await h.answerTo(h.callIn(ex.channel, 9, "submit", send("ex", "setPrice")))).method).toBe("applied");
        expect(h.submitted[1].actions.map((a) => [a.service, a.method])).toEqual([[accountNumber("ex"), methodNumber("setprice")]]);
    });
    // THE FAULT: `under` is asked whether its number spells an app's name before it is compared with the page's own
    // number: an app numbered by a hash is then no app to the check, and what its own plugin sends in the background is refused.
    it("an app numbered by a hash sends in the background as any app does: `under` is its own number, compared with the page's and handed on as that number", async () => {
        const h = made();
        await h.store!.set(CHAIN, "alice", LONG, true, REASON);
        const p = h.page(LONG);
        const id = h.call("submit", undefined, { from: LONG, app: LONG, origin: LONG, under: LONG, joined: [], permission: WORDS, send: send(LONG, "cancel") });
        expect([await h.answerTo(id), h.submitted.map((s) => [s.channel === p.channel, s.under, s.background])]).toEqual([{ method: "applied", value: { block: { number: 12, id: "" } } }, [[true, accountNumber(LONG), { words: WORDS }]]]);
    });
    // THE FAULT: a method that is none is handed on to be signed; or it is refused in another place's words.
    it("a method that is none (the number 0) is refused in the host's words and nothing is handed on: for a page's send, and for one no page asked for (said as every refusal of such a one is)", async () => {
        const h = await ready();
        /** What the call was answered, and how many transactions were handed on by then. */
        const answered = async (id: number) => [await h.answerTo(id), h.submitted.length];
        expect(await answered(h.callIn(h.p.channel, 8, "submit", undefined, { send: send("ex", 0n) }))).toEqual([{ method: "error", value: "host: the transaction cannot be packed: Missing action method" }, 0]);
        // THE FAULT: the refusal of a send no page asked for is said as a page's is, and a plugin cannot tell which it was.
        expect(await answered(h.call("submit", undefined, { ...UNDER, send: send("ex", 0n) }))).toEqual([no("the transaction cannot be packed: Missing action method"), 0]);
        // (Every other number is a method's: 1 is handed on as 1.)
        expect(await answered(h.callIn(h.p.channel, 9, "submit", undefined, { send: send("ex", 1n) }))).toEqual([{ method: "applied", value: { block: { number: 12, id: "" } } }, 1]);
        expect(h.submitted[0].actions.map((a) => a.method)).toEqual([1n]);
    });
    // THE FAULT: bytes that are no such record are read as far as they go, or the call is left unanswered.
    it("bytes that are not exactly the broker's record are refused here, in the host's words, and nothing is handed on: none, a record cut short, a record with a byte after it", async () => {
        const h = await ready();
        /** One that ex's plugin sends of its own accord, as the broker hands it out: the routing, and the record's bytes. */
        const routing = { from: "ex", app: "ex", origin: "ex", root: 0, own: false, method: "submit", notification: false };
        const whole = handedOut({ id: 0, ...routing, json: JSON.stringify(tx("ex")), ...UNDER }).packed!;
        const handed = async (id: number, packed: Uint8Array | null) => {
            (h.host as unknown as { hostCall(call: HostCall): void }).hostCall({ id, ...routing, json: "", packed });
            return [await h.answerTo(id), h.submitted.length];
        };
        const NOT_ONE = expect.stringMatching(/^host: submit: not a transaction as the broker hands it out( in its one form)?$/);
        const refused = (value: unknown) => [{ method: "error", value }, 0];
        // (Compared together: a fault shows each row it turns.)
        expect([await handed(901, null), await handed(902, new Uint8Array(0)), await handed(903, whole.subarray(0, whole.length - 1)), await handed(904, Uint8Array.of(...whole, 0))]).toEqual([
            refused("host: submit: no packed record came with the call"),
            refused("host: submit: not a transaction as the broker hands it out"),
            refused(NOT_ONE),
            refused(NOT_ONE),
        ]);
        // (The same bytes whole are a transaction, and it is handed on.)
        expect(await handed(905, whole)).toEqual([{ method: "applied", value: { block: { number: 12, id: "" } } }, 1]);
    });
    // THE FAULT: the routing's name is taken for the app (its stores, its words) though the record names another.
    it("a call whose routing names another app than its record, or another origin, is refused and nothing is handed on", async () => {
        const h = await ready();
        const chat = h.page("chat");
        expect(await h.answerTo(h.callIn(h.p.channel, 7, "submit", tx("ex"), { record: { app: "chat" } }))).toEqual({ method: "error", value: "host: submit: the call names another app than its record does" });
        expect(await h.answerTo(h.callIn(chat.channel, 8, "submit", tx("ex"), { from: "ex", app: "ex", origin: "chat", own: false, record: { origin: "ex" } }))).toEqual({
            method: "error",
            value: "host: submit: the call names another app than its record does",
        });
        expect(h.submitted).toEqual([]);
    });
    // THE FAULT: the root is read as a double: one that is not the number of the page's open call is taken for it.
    it("THE ROOT IS COMPARED WHOLE: a root that differs from an open call's number only where a double cannot tell is the number of no call, and nothing is signed", async () => {
        const h = await ready();
        // (2^53 is a number a double holds, and 2^53 + 1 read as a double is that same number: the page's call is open under it.)
        const OPEN = 2 ** 53;
        expect(Number(BigInt(OPEN) + 1n)).toBe(OPEN);
        expect(await h.answerTo(h.callIn(h.p.channel, OPEN, "submit", tx("ex"), { record: { root: BigInt(OPEN) + 1n } }))).toEqual({ method: "error", value: "host: the call this transaction answers is no longer open" });
        expect(h.submitted).toEqual([]);
        // (A root that is the very number of an open call: signed for its page.)
        expect((await h.answerTo(h.callIn(h.p.channel, 7, "submit", tx("ex")))).method).toBe("applied");
        expect(h.submitted.map((s) => s.channel)).toEqual([h.p.channel]);
    });
});

describe("A TRANSACTION NO PAGE ASKED FOR: sent in the background only by the rule", () => {
    it("is signed when all holds: the switch is on for this account, a page of the app is open, the app's own plugin sent it with words, every action is the app's own", async () => {
        const h = await ready();
        const id = h.call("submit", tx("ex", "ex"), UNDER);
        expect(await h.answerTo(id)).toEqual({ method: "applied", value: { block: { number: 12, id: "" } } });
        expect(h.submitted).toHaveLength(1);
        const sent = h.submitted[0];
        // Signed through the app's open page, marked with the words, and as the broker said it: nobody is asked.
        expect(sent.channel).toBe(h.p.channel);
        expect(sent.background).toEqual({ words: WORDS });
        expect({ app: sent.app, origin: sent.origin, under: sent.under, confirm: sent.confirm }).toEqual({ app: "ex", origin: "ex", under: accountNumber("ex"), confirm: false });
        // (Each action is its two numbers by now: read here by what they spell.)
        expect(sent.actions.map((a) => [spelt(a).service, spelt(a).method, [...a.data]])).toEqual([["ex", "cancel", [1, 2, 3]], ["ex", "cancel", [1, 2, 3]]]);
    });

    it("says first what was always said of it, then which condition failed", () => {
        expect(notInBackground("x")).toBe(`host: ${pageThatAsked(new Map(), 0, "ex")}: x`);
        expect(notInBackground("host: x")).toBe(notInBackground("x"));
    });

    it("the limits are the stated ones: 120 characters of words, 160 of a reason; a browser's timer takes 2^31 - 1 ms", () => {
        expect([WORDS_MAX, REASON_MAX, TIMER_MAX_MS]).toEqual([120, 160, 2_147_483_647]);
    });

    it("REFUSED: THE SWITCH IS OFF (never asked; asked and not allowed; switched off since), and nothing was prepared for it", async () => {
        for (const on of ["never asked", false] as const) {
            const h = await ready(on);
            expect(await h.answerTo(h.call("submit", tx("ex"), UNDER))).toEqual(no(OFF));
            expect(h.submitted).toEqual([]);
            // (The switch is read before anything else is done for the transaction.)
            expect(h.publishedWith).toEqual([]);
        }
        // Read at each send: on, sent; switched off, the next is refused.
        const h = await ready();
        await h.answerTo(h.call("submit", tx("ex"), UNDER));
        await h.store!.set(CHAIN, "alice", "ex", false);
        expect(await h.answerTo(h.call("submit", tx("ex"), UNDER))).toEqual(no(OFF));
        expect(h.submitted).toHaveLength(1);
    });

    it("REFUSED: THE SWITCH IS ANOTHER ACCOUNT'S (who is signed in now is not who allowed it), another app's, or another network's", async () => {
        const store = memoryBackground();
        await store.set(CHAIN, "alice", "ex", true, REASON);
        await store.set(CHAIN, "bob", "chat", true, REASON);
        await store.set("another-chain", "bob", "ex", true, REASON);
        const h = made({ user: "bob", store });
        h.page("ex");
        expect(await h.answerTo(h.call("submit", tx("ex"), UNDER))).toEqual(no(`"Background transactions" is not switched on for ex as bob on this device`));
        expect(h.submitted).toEqual([]);
    });

    it("REFUSED: the switch was turned off between the host's read and the check's: the check reads it again", async () => {
        const kept = memoryBackground();
        await kept.set(CHAIN, "alice", "ex", true, REASON);
        let reads = 0;
        // (On at the first read; off from the second.)
        const store: BackgroundStore = { ...kept, get: async (...a) => (++reads > 1 ? { ...(await kept.get(...a))!, on: false } : kept.get(...a)) };
        const h = made({ store });
        h.page("ex");
        expect(await h.answerTo(h.call("submit", tx("ex"), UNDER))).toEqual(no(OFF));
        expect(reads).toBe(2);
        expect(h.submitted).toEqual([]);
    });

    it("REFUSED: NO PAGE OF THE APP IS OPEN: the dock's own channel to the app's plugin is not one, nor another app's page", async () => {
        const h = made();
        await h.store!.set(CHAIN, "alice", "ex", true, REASON);
        h.page("ex", { page: false }); // `dock/ex`: the dock speaks to ex's plugin with no page of ex
        h.page("chat");
        expect(await h.answerTo(h.call("submit", tx("ex"), UNDER))).toEqual(no("no page of ex is open"));
        expect(h.submitted).toEqual([]);
    });

    it("REFUSED: THE APP IS OPEN AT ITS OWN ADDRESS ONLY, with no Home above it to tell the person: not signed; with a page of it that Home carries, sent through that one", async () => {
        const h = made();
        await h.store!.set(CHAIN, "alice", "ex", true, REASON);
        const own = h.page("ex", {}, "own address");
        // (Home is open beside it, and carries another app's page: neither is a page of ex that Home carries.)
        h.page("home", {}, "own address");
        h.page("chat");
        expect(await h.answerTo(h.call("submit", tx("ex"), UNDER))).toEqual(no(NOT_TOLD));
        expect(h.submitted).toEqual([]);
        // (Refused before the switch's check prepared anything.)
        expect(h.publishedWith).toEqual([]);
        // A page of ex that Home carries, opened after the one at its own address: signed through that one, not the first.
        const docked = h.page("ex");
        expect((await h.answerTo(h.call("submit", tx("ex"), UNDER))).method).toBe("applied");
        expect(h.submitted.map((s) => s.channel)).toEqual([docked.channel]);
        expect(own.of("dock-background-acted")).toEqual([]);
    });

    it("REFUSED: the app's page closed while the switch was read", async () => {
        const kept = memoryBackground();
        await kept.set(CHAIN, "alice", "ex", true, REASON);
        const slow = held(kept);
        const h = made({ store: slow.store });
        const p = h.page("ex");
        const id = h.call("submit", tx("ex"), UNDER);
        h.host.detach(p.channel);
        slow.release();
        expect(await h.answerTo(id)).toEqual(no("no page of ex is open"));
        expect(h.submitted).toEqual([]);
    });

    it("REFUSED: ONE ACTION IS ANOTHER SERVICE'S", async () => {
        const h = await ready();
        expect(await h.answerTo(h.call("submit", tx("ex", "tokens"), UNDER))).toEqual(no("an action of another service is not sent in the background for ex"));
        expect(h.submitted).toEqual([]);
    });

    it("REFUSED: NO WORDS (none, blank, more than the limit, not plain text); at the limit it is sent", async () => {
        const h = await ready();
        const said = async (permission: unknown) => (await h.answerTo(h.call("submit", tx("ex"), { ...UNDER, permission: permission as string }))).value;
        expect(await said(undefined)).toBe(no("the words it is sent under: no words").value);
        expect(await said(null)).toBe(no("the words it is sent under: no words").value);
        expect(await said("   ")).toBe(no("the words it is sent under: no words").value);
        expect(await said("w".repeat(WORDS_MAX + 1))).toBe(no(`the words it is sent under: more than ${WORDS_MAX} characters`).value);
        expect(await said("cancel\norder")).toBe(no("the words it is sent under: not plain text (one line, no control characters)").value);
        expect(h.submitted).toEqual([]);
        expect(await said("w".repeat(WORDS_MAX))).toEqual({ block: { number: 12, id: "" } });
        expect(h.submitted[0].background).toEqual({ words: "w".repeat(WORDS_MAX) });
    });

    it("REFUSED: AN ACCOUNT-CONTROL SERVICE, though its switch were on and its page open", async () => {
        for (const app of ["accounts", "auth-sig", "staged-tx"]) {
            const h = made();
            await h.store!.set(CHAIN, "alice", app, true, REASON);
            h.page(app);
            const id = h.call("submit", tx(app), { from: app, app, origin: app, under: app, joined: [], permission: WORDS });
            expect(await h.answerTo(id), app).toEqual(no(`an action of ${app} is sent from its own page with the person there, never in the background`));
            expect(h.submitted).toEqual([]);
        }
    });

    it("REFUSED: EVIDENCE; a transaction the person would be asked about (a plain `submit`); a JOINED service", async () => {
        const h = await ready();
        const proof = [{ verify_service: "ex", claim: "01", proof: "02" }];
        expect(await h.answerTo(h.call("submit", { ...tx("ex"), evidence: proof, evidence_by: ["ex"] }, UNDER))).toEqual(no("a transaction with evidence is not sent in the background"));
        // (A plain `submit` of a plugin nobody's view asked comes with `confirm`, and under nothing.)
        expect((await h.answerTo(h.call("submit", tx("ex"), { ...UNDER, under: null, confirm: true }))).value).toMatch(
            /^host: no page asked for this transaction: ex's plugin sent it with `submit`, which would have the person asked/,
        );
        expect(await h.answerTo(h.call("submit", tx("ex"), { ...UNDER, under: null, joined: [{ service: "tokens", how: "standing" }] }))).toEqual(
            no("a transaction several apps' plugins built is not sent in the background"),
        );
        expect(h.submitted).toEqual([]);
        // (Each was refused on the broker's own word for it, before the switch was read or anything prepared.)
        expect(h.publishedWith).toEqual([]);
    });

    it("REFUSED: not the app's own plugin's alone, or not of its own accord: under nothing, under another app, asked of the host by another app's module, started by another app's plugin", async () => {
        const h = await ready();
        const own = "it is not ex's own plugin's alone: in the background a plugin sends its own service's actions, with `submit_under`";
        expect(await h.answerTo(h.call("submit", tx("ex"), { ...UNDER, under: null }))).toEqual(no(own));
        expect(await h.answerTo(h.call("submit", tx("ex"), { ...UNDER, under: "chat" }))).toEqual(no(own));
        const started = "chat started this: in the background an app sends only what its own plugin started";
        expect(await h.answerTo(h.call("submit", tx("ex"), { ...UNDER, origin: "chat" }))).toEqual(no(started));
        // (The record's `from` is the app of the module that asked the host, by its number: for a transaction the
        // broker writes the submitting plugin's own. One that is another app's is not that plugin's own accord.)
        expect(await h.answerTo(h.call("submit", tx("ex"), { ...UNDER, record: { from: "chat" } }))).toEqual(no("ex started this: in the background an app sends only what its own plugin started"));
        expect(h.submitted).toEqual([]);
    });

    it("REFUSED: while a role is in use", async () => {
        const h = await ready(true, { told: "team" });
        expect(await h.answerTo(h.call("submit", tx("ex"), UNDER))).toEqual(no("nothing is sent in the background while a role is in use"));
        expect(h.submitted).toEqual([]);
    });

    it("REFUSED: in a host that keeps no switches", async () => {
        const h = made({ store: null });
        h.page("ex");
        expect(await h.answerTo(h.call("submit", tx("ex"), UNDER))).toEqual(no(OFF));
        expect(h.submitted).toEqual([]);
    });

    it("nothing of the person's is published with it; with a page's own transaction it still is", async () => {
        const h = await ready();
        await h.answerTo(h.call("submit", tx("ex"), UNDER));
        expect(h.publishedWith).toEqual([false]);
        await h.answerTo(h.callIn(h.p.channel, 7, "submit", tx("ex")));
        expect(h.publishedWith).toEqual([false, true]);
    });
});

describe("EVERY TRANSACTION SENT IN THE BACKGROUND IS TOLD TO THE PERSON, ONCE, when the network's answer is known", () => {
    type H = Awaited<ReturnType<typeof ready>>;
    /** What the dock is told of one that ex sent under `WORDS`, answered while the host's clock says `T0`. */
    const acted = (applied: boolean, change: { at?: number; words?: string } = {}) => ({ kind: "dock-background-acted", session: 3, app: "ex", at: T0, fuel: "", applied, words: WORDS, ...change });
    /** The next transaction handed on to be signed is answered when the test says, and as it says. */
    const heldSubmit = (h: H) => {
        let settle!: { applied: (answer: Submitted) => void; failed: (why: unknown) => void };
        const reached = new Promise<void>((there) => h.fates.push(() => (there(), new Promise<Submitted>((applied, failed) => (settle = { applied, failed })))));
        return { reached, applied: () => settle.applied({ block: 12 }), failed: (why: unknown) => settle.failed(why) };
    };
    /** A failure of where it is signed that says the signed transaction had left for the node (failure.ts `markSent`). */
    const afterItWasSent = (text: string) => Object.assign(new Error(text), { sent: true });
    const failing = (h: H, why: unknown) =>
        void h.fates.push(async () => {
            throw why;
        });

    it("APPLIED: the dock is told on the channel of the page it was signed through, not before the answer, once, with the time the answer was known and no fuel figure; no other channel is told", async () => {
        const h = await ready();
        const rest = [h.page("ex"), h.page("ex", {}, "own address"), h.page("ex", { page: false }), h.page("chat"), h.page("home", {}, "own address")];
        const wait = heldSubmit(h);
        const id = h.call("submit", tx("ex"), UNDER);
        await wait.reached;
        // Signed and on its way: nobody is told yet.
        expect(h.p.of("dock-background-acted")).toEqual([]);
        h.clock.now = T0 + 4000;
        wait.applied();
        expect((await h.answerTo(id)).method).toBe("applied");
        expect(h.p.of("dock-background-acted")).toEqual([acted(true, { at: T0 + 4000 })]);
        for (const other of rest) expect(other.of("dock-background-acted"), `${other.channel.app} ${JSON.stringify({ shell: other.channel.shell, page: other.channel.page })}`).toEqual([]);
        // A second one is told as a second one.
        h.clock.now = T0 + 9000;
        await h.answerTo(h.call("submit", tx("ex"), UNDER));
        expect(h.p.of("dock-background-acted")).toEqual([acted(true, { at: T0 + 4000 }), acted(true, { at: T0 + 9000 })]);
    });

    it("A TRANSACTION A PAGE ASKED FOR (the person is there and pressed) is never told, applied or refused by the network, with the switch on", async () => {
        const h = await ready();
        expect((await h.answerTo(h.callIn(h.p.channel, 7, "submit", tx("ex")))).method).toBe("applied");
        failing(h, afterItWasSent("chain: the order is gone"));
        expect(await h.answerTo(h.callIn(h.p.channel, 8, "submit", tx("ex")))).toEqual({ method: "error", value: "chain: the order is gone" });
        expect(h.submitted).toHaveLength(2);
        expect(h.p.of("dock-background-acted")).toEqual([]);
    });

    it("REFUSED BEFORE IT WAS SIGNED: not told. By the rule in this host (the switch off, each other condition), where nothing is handed on; and by the check where it is signed, where nothing left this browser", async () => {
        // The switch is off, or was never asked for: nothing sent, nothing told.
        for (const on of ["never asked", false] as const) {
            const h = await ready(on);
            expect(await h.answerTo(h.call("submit", tx("ex"), UNDER))).toEqual(no(OFF));
            expect([h.submitted, h.p.of("dock-background-acted")]).toEqual([[], []]);
        }
        const h = await ready();
        // Another condition of the rule fails in this host.
        expect((await h.answerTo(h.call("submit", tx("ex", "tokens"), UNDER))).method).toBe("error");
        expect((await h.answerTo(h.call("submit", tx("ex"), { ...UNDER, permission: "" }))).method).toBe("error");
        expect(h.submitted).toEqual([]);
        // Handed on, and refused where it is signed before anything was sent: the check made again there (the switch
        // turned off in that moment), nobody entered, the vault; and a plugin that failed while the transaction was
        // made, which is said in the network's word though nothing left (only the mark says that something did).
        const refusals = [notInBackground(OFF), "not-signed-in: sign in first", "needs-user: the vault is locked", "host: the page that asked is gone", "chain: the action could not be added", "out-of-fuel: alice has no fuel left"];
        for (const refusal of refusals) {
            failing(h, new Error(refusal));
            expect(await h.answerTo(h.call("submit", tx("ex"), UNDER))).toEqual({ method: "error", value: refusal });
        }
        expect(h.submitted).toHaveLength(refusals.length);
        expect(h.p.of("dock-background-acted")).toEqual([]);
    });

    it("SENT AND NOT APPLIED: told `applied: false`, once: it left for the node (the mark of where it was sent) and the network refused it or its answer never came; or whoever was signing it went away and no answer will come", async () => {
        const fates = [
            afterItWasSent("chain: the order is gone"),
            afterItWasSent("out-of-fuel: alice has no fuel left"),
            // (The key store's side saw it leave, and what came back is none of the network's words.)
            afterItWasSent("host: the node's answer could not be read"),
            afterItWasSent("needs-user: this needs a question the supervisor cannot ask from here"),
            new Error("unknown-outcome: the page that was signing this closed"),
        ];
        for (const failed of fates) {
            const h = await ready();
            failing(h, failed);
            h.clock.now = T0 + 7;
            // (The plugin is answered as it always was: with the failure's own text.)
            expect(await h.answerTo(h.call("submit", tx("ex"), UNDER))).toEqual({ method: "error", value: failed.message });
            expect(h.p.of("dock-background-acted"), failed.message).toEqual([acted(false, { at: T0 + 7 })]);
        }
    });

    it("THE WORDS ARE THE APP'S, exactly as its plugin gave them: nothing added, nothing taken away, nothing cut", async () => {
        for (const words of ["  cancel order #7 <b>now</b> for “Ålice” & co  ", "w".repeat(WORDS_MAX)]) {
            const h = await ready();
            expect((await h.answerTo(h.call("submit", tx("ex"), { ...UNDER, permission: words }))).method).toBe("applied");
            expect(h.p.of("dock-background-acted")).toEqual([acted(true, { words })]);
        }
    });

    it("THE PAGE IT WAS SIGNED THROUGH CLOSED BEFORE THE ANSWER: told once all the same, on another channel the dock's top page has here (a page of the app it carries, else another it carries, else the dock's own); never on a page at its own address", async () => {
        /** One sent through `h.p`, which closes before the network answers. */
        const closedMeanwhile = async (h: H) => {
            const wait = heldSubmit(h);
            const id = h.call("submit", tx("ex"), UNDER);
            await wait.reached;
            h.host.detach(h.p.channel);
            wait.applied();
            await h.answerTo(id);
        };
        const told = (...pages: ReturnType<H["page"]>[]) => pages.map((page) => page.of("dock-background-acted"));
        {
            const h = await ready();
            const [own, chat, dock, second] = [h.page("ex", {}, "own address"), h.page("chat"), h.page("home", {}, "own address"), h.page("ex")];
            await closedMeanwhile(h);
            expect(told(second, h.p, own, chat, dock)).toEqual([[acted(true)], [], [], [], []]);
        }
        {
            const h = await ready();
            const [own, dock, chat] = [h.page("ex", {}, "own address"), h.page("home", {}, "own address"), h.page("chat")];
            await closedMeanwhile(h);
            expect(told(chat, h.p, own, dock)).toEqual([[acted(true)], [], [], []]);
        }
        {
            // A CHANNEL THAT SHOWS ONE STORED ACTION of the app is the dock's too, and attached before the other app's
            // page: it is no page, and the dock's top page is not told on it.
            const h = await ready();
            const [show, chat] = [h.page("ex", { page: false, ticket: 7n, session: 3 }), h.page("chat")];
            await closedMeanwhile(h);
            expect(told(chat, show, h.p)).toEqual([[acted(true)], [], []]);
        }
        {
            const h = await ready();
            const [own, dock] = [h.page("ex", {}, "own address"), h.page("home", {}, "own address")];
            await closedMeanwhile(h);
            expect(told(dock, h.p, own)).toEqual([[acted(true)], [], []]);
            expect(h.logged).toEqual([]);
        }
        {
            // The dock is not open here any more: nobody is told, and the host's log says so.
            const h = await ready();
            const [own, other] = [h.page("ex", {}, "own address"), h.page("chat", {}, "own address")];
            await closedMeanwhile(h);
            expect(told(h.p, own, other)).toEqual([[], [], []]);
            expect(h.logged).toEqual(["ex sent a transaction in the background (applied), and the dock is not open to be told"]);
        }
    });
});

describe("A TRANSACTION WITH A PAGE BEHIND IT is as it was", () => {
    it("the page's own: sent for the page that asked, with no mark, whatever the switch says", async () => {
        for (const on of ["never asked", false, true] as const) {
            const h = await ready(on);
            const second = h.page("ex");
            const id = h.callIn(second.channel, 7, "submit", tx("ex"));
            expect(await h.answerTo(id)).toEqual({ method: "applied", value: { block: { number: 12, id: "" } } });
            expect(h.submitted).toHaveLength(1);
            expect(h.submitted[0].channel).toBe(second.channel);
            expect("background" in h.submitted[0]).toBe(false);
        }
    });

    it("a call that has closed since is refused as before, though everything else were as for the background", async () => {
        const h = await ready();
        expect(await h.answerTo(h.call("submit", tx("ex"), { ...UNDER, root: 9 }))).toEqual({ method: "error", value: "host: the call this transaction answers is no longer open" });
        expect(h.submitted).toEqual([]);
    });

    it("another app's page at the root is refused as before", async () => {
        const h = await ready();
        const chat = h.page("chat");
        const id = h.callIn(chat.channel, 7, "submit", tx("ex"), { ...UNDER, from: "ex", app: "ex", origin: "ex", own: false });
        expect(await h.answerTo(id)).toEqual({ method: "error", value: "host: a page of chat asked, and the transaction is said to start at ex" });
        expect(h.submitted).toEqual([]);
    });
});

describe("`background`: a plugin can know whether the person's switch is on for its app", () => {
    it("true only when it is on for who is signed in, for the asking plugin's own app", async () => {
        const store = memoryBackground();
        await store.set(CHAIN, "alice", "ex", true, REASON);
        await store.set(CHAIN, "alice", "chat", false, REASON);
        const alice = made({ store });
        expect(await alice.answerTo(alice.call("background"))).toEqual({ method: "ok", value: true });
        // (Whose it is asked for is the broker's stamp of the asking module's app, and nothing in the arguments.)
        expect(await alice.answerTo(alice.call("background", { app: "ex" }, { from: "chat", app: "chat", origin: "chat" }))).toEqual({ method: "ok", value: false });
        expect(await alice.answerTo(alice.call("background", {}, { from: "tokens", app: "tokens", origin: "tokens" }))).toEqual({ method: "ok", value: false });
        const bob = made({ user: "bob", store });
        expect(await bob.answerTo(bob.call("background"))).toEqual({ method: "ok", value: false });
        // Nobody signed in, and a role in use: nothing is sent in the background, so it is not on.
        const nobody = made({ user: "", store });
        expect(await nobody.answerTo(nobody.call("background"))).toEqual({ method: "ok", value: false });
        const role = made({ told: "team", store });
        expect(await role.answerTo(role.call("background"))).toEqual({ method: "ok", value: false });
        // No page is told anything, and nothing is written.
        expect(await store.list(CHAIN, "alice")).toHaveLength(2);
    });

    it("a host that keeps no switches says the three calls are not there, in the form a plugin recognises", async () => {
        const h = made({ store: null });
        const p = h.page("ex");
        expect(await h.answerTo(h.call("background"))).toEqual({ method: "error", value: "no such method: background" });
        expect(await h.answerTo(h.callIn(p.channel, 7, "background_ask", { reason: REASON }))).toEqual({ method: "error", value: "no such method: background_ask" });
    });
});

describe("`background_ask`: the app asks the person, once", () => {
    const refusedOutside = "host: background_ask: ex asks this from its own open page, inside a call that page made: nobody is asked otherwise";

    it("REFUSED OUTSIDE A CALL THE APP'S OWN PAGE MADE, with a sentence: nobody is asked and nothing is kept", async () => {
        const h = await ready("never asked");
        const chat = h.page("chat");
        const dock = h.page("ex", { page: false });
        const asks = [
            // Of its own accord (an event, a timer, a wake): no page's call is at its root.
            h.call("background_ask", { reason: REASON }),
            // A call that has closed since.
            h.call("background_ask", { reason: REASON }, { root: 9, own: true }),
            // Another app's page began it, and ex's plugin serves that app's plugin.
            h.callIn(chat.channel, 7, "background_ask", { reason: REASON }, { from: "ex", app: "ex", origin: "chat", own: false }),
            // The app's own page began it, but the plugin serves another module's request now.
            h.callIn(h.p.channel, 8, "background_ask", { reason: REASON }, { own: false }),
            // The dock's own call to ex's plugin: no page of ex made it.
            h.callIn(dock.channel, 10, "background_ask", { reason: REASON }),
        ];
        for (const id of asks) expect(await h.answerTo(id), String(id)).toEqual({ method: "error", value: refusedOutside });
        for (const p of [h.p, chat, dock]) expect(p.of("dock-background-ask")).toEqual([]);
        expect(await h.store!.list(CHAIN, "alice")).toEqual([]);
    });

    it("ALREADY ON: true. ALREADY ANSWERED NO, or switched off: false. No question either way", async () => {
        for (const on of [true, false]) {
            const h = await ready(on);
            expect(await h.answerTo(h.callIn(h.p.channel, 7, "background_ask", { reason: "another reason" }))).toEqual({ method: "ok", value: on });
            expect(h.p.of("dock-background-ask")).toEqual([]);
            // (And the row is as it was: the reason first given, the switch.)
            expect((await h.store!.list(CHAIN, "alice")).map((r) => [r.app, r.on, r.reason])).toEqual([["ex", on, REASON]]);
        }
    });

    it("NEVER ASKED: the dock is told on the asking page's own channel, with the app and its reason; the call waits; ALLOW is kept as on and answers true", async () => {
        const h = await ready("never asked");
        const other = h.page("ex");
        const id = h.callIn(other.channel, 7, "background_ask", { reason: REASON });
        const asked = await other.first("dock-background-ask");
        expect(asked).toEqual({ kind: "dock-background-ask", session: 3, ask: 1, app: "ex", reason: REASON });
        expect(h.p.of("dock-background-ask")).toEqual([]);
        expect(h.answers.has(id)).toBe(false);
        expect(await h.store!.list(CHAIN, "alice")).toEqual([]);
        h.host.backgroundAnswered(other.channel, asked.ask, "allow");
        expect(await h.answerTo(id)).toEqual({ method: "ok", value: true });
        expect((await h.store!.list(CHAIN, "alice")).map((r) => [r.app, r.on, r.reason])).toEqual([["ex", true, REASON]]);
        // From now on a background transaction of ex is sent.
        expect((await h.answerTo(h.call("submit", tx("ex"), UNDER))).method).toBe("applied");
    });

    it("NOT NOW is kept as off and answers false; asked again, false with no question", async () => {
        const h = await ready("never asked");
        const id = h.callIn(h.p.channel, 7, "background_ask", { reason: REASON });
        const asked = await h.p.first("dock-background-ask");
        h.host.backgroundAnswered(h.p.channel, asked.ask, "not-now");
        expect(await h.answerTo(id)).toEqual({ method: "ok", value: false });
        expect((await h.store!.list(CHAIN, "alice")).map((r) => [r.app, r.on, r.reason])).toEqual([["ex", false, REASON]]);
        expect(await h.answerTo(h.callIn(h.p.channel, 8, "background_ask", { reason: REASON }))).toEqual({ method: "ok", value: false });
        expect(h.p.of("dock-background-ask")).toHaveLength(1);
        expect(await h.answerTo(h.call("submit", tx("ex"), UNDER))).toEqual(no(OFF));
    });

    it("CLOSED WITH NOTHING PRESSED: false and nothing kept; the next ask is put to the person again", async () => {
        const h = await ready("never asked");
        const id = h.callIn(h.p.channel, 7, "background_ask", { reason: REASON });
        const asked = await h.p.first("dock-background-ask");
        h.host.backgroundAnswered(h.p.channel, asked.ask, "undecided");
        expect(await h.answerTo(id)).toEqual({ method: "ok", value: false });
        expect(await h.store!.list(CHAIN, "alice")).toEqual([]);
        const again = h.callIn(h.p.channel, 8, "background_ask", { reason: REASON });
        await h.store!.list(CHAIN, "alice"); // (the host's read of the row, made before this one, has answered)
        expect(h.p.of("dock-background-ask").map((a) => a.ask)).toEqual([1, 2]);
        expect(h.answers.has(again)).toBe(false);
    });

    it("an answer is taken only for the question that is up, from the channel it was put on, and once", async () => {
        const h = await ready("never asked");
        const other = h.page("ex");
        const id = h.callIn(h.p.channel, 7, "background_ask", { reason: REASON });
        const asked = await h.p.first("dock-background-ask");
        h.host.backgroundAnswered(other.channel, asked.ask, "allow"); // another page's channel
        h.host.backgroundAnswered(h.p.channel, asked.ask + 1, "allow"); // another question's number
        h.host.backgroundAnswered(h.p.channel, asked.ask, "yes" as never); // no answer at all
        h.host.backgroundAnswered(h.p.channel, asked.ask, "not-now");
        h.host.backgroundAnswered(h.p.channel, asked.ask, "allow"); // over: changes nothing
        expect(await h.answerTo(id)).toEqual({ method: "ok", value: false });
        expect((await h.store!.list(CHAIN, "alice")).map((r) => [r.app, r.on])).toEqual([["ex", false]]);
    });

    it("a second ask while the question is up joins it: one question, both answered", async () => {
        const h = await ready("never asked");
        const first = h.callIn(h.p.channel, 7, "background_ask", { reason: REASON });
        const asked = await h.p.first("dock-background-ask");
        const second = h.callIn(h.p.channel, 8, "background_ask", { reason: REASON });
        await h.store!.list(CHAIN, "alice"); // (the host's read for the second has answered)
        expect(h.p.of("dock-background-ask")).toHaveLength(1);
        h.host.backgroundAnswered(h.p.channel, asked.ask, "allow");
        expect([await h.answerTo(first), await h.answerTo(second)]).toEqual([{ method: "ok", value: true }, { method: "ok", value: true }]);
    });

    it("THE CALL IT WAS ASKED IN ENDED before the person answered: refused, the dock is told the question is over, nothing kept, and a late answer changes nothing", async () => {
        const h = await ready("never asked");
        const id = h.callIn(h.p.channel, 7, "background_ask", { reason: REASON });
        const asked = await h.p.first("dock-background-ask");
        h.over(7);
        expect(await h.answerTo(id)).toEqual({ method: "error", value: "host: background_ask: the call this was asked in ended before the person answered" });
        expect(h.p.of("dock-background-over")).toEqual([{ kind: "dock-background-over", session: 3, ask: asked.ask }]);
        h.host.backgroundAnswered(h.p.channel, asked.ask, "allow");
        expect(await h.store!.list(CHAIN, "alice")).toEqual([]);
    });

    it("of two calls that wait, the one whose page's call ended is refused and the question stays up for the other", async () => {
        const h = await ready("never asked");
        const first = h.callIn(h.p.channel, 7, "background_ask", { reason: REASON });
        const asked = await h.p.first("dock-background-ask");
        const second = h.callIn(h.p.channel, 8, "background_ask", { reason: REASON });
        await h.store!.list(CHAIN, "alice");
        h.over(7);
        expect((await h.answerTo(first)).method).toBe("error");
        expect(h.p.of("dock-background-over")).toEqual([]);
        expect(h.answers.has(second)).toBe(false);
        h.host.backgroundAnswered(h.p.channel, asked.ask, "allow");
        expect(await h.answerTo(second)).toEqual({ method: "ok", value: true });
    });

    it("THE PAGE CLOSED before the person answered: refused, nothing kept", async () => {
        const h = await ready("never asked");
        const id = h.callIn(h.p.channel, 7, "background_ask", { reason: REASON });
        const asked = await h.p.first("dock-background-ask");
        h.host.detach(h.p.channel);
        expect(await h.answerTo(id)).toEqual({ method: "error", value: "host: background_ask: the call this was asked in ended before the person answered" });
        h.host.backgroundAnswered(h.p.channel, asked.ask, "allow");
        expect(await h.store!.list(CHAIN, "alice")).toEqual([]);
    });

    it("A PAGE AT ITS OWN ADDRESS has nobody to draw the question: refused with a sentence, nothing kept; the row, once there, is answered from", async () => {
        const h = made();
        const p = h.page("ex", {}, "own address");
        expect(await h.answerTo(h.callIn(p.channel, 7, "background_ask", { reason: REASON }))).toEqual({
            method: "error",
            value: "host: background_ask: this client has nowhere to put the question for a page at its own address: the switch is in Home's settings",
        });
        expect(p.of("dock-background-ask")).toEqual([]);
        expect(await h.store!.list(CHAIN, "alice")).toEqual([]);
        await h.store!.set(CHAIN, "alice", "ex", true, REASON);
        expect(await h.answerTo(h.callIn(p.channel, 8, "background_ask", { reason: REASON }))).toEqual({ method: "ok", value: true });
    });

    it("THE REASON is plain words of at most the stated length: otherwise refused, and nobody is asked", async () => {
        const h = await ready("never asked");
        const said = async (reason: unknown) => (await h.answerTo(h.callIn(h.p.channel, 7, "background_ask", { reason }))).value;
        expect(await said("")).toBe("host: background_ask: the reason: no words");
        expect(await said(undefined)).toBe("host: background_ask: the reason: no words");
        expect(await said("r".repeat(REASON_MAX + 1))).toBe(`host: background_ask: the reason: more than ${REASON_MAX} characters`);
        expect(await said("<b>Allow</b>‮etirw")).toBe("host: background_ask: the reason: not plain text (one line, no control characters)");
        expect(h.p.of("dock-background-ask")).toEqual([]);
        // At the limit it is asked, as it was written.
        h.callIn(h.p.channel, 8, "background_ask", { reason: "r".repeat(REASON_MAX) });
        expect((await h.p.first("dock-background-ask")).reason).toBe("r".repeat(REASON_MAX));
    });

    it("nobody signed in: said as that. A role in use: refused. Neither asks", async () => {
        const nobody = made({ user: "" });
        const p = nobody.page("ex");
        expect(await nobody.answerTo(nobody.callIn(p.channel, 7, "background_ask", { reason: REASON }))).toEqual({ method: "error", value: "not-signed-in: sign in first" });
        const role = made({ told: "team" });
        const q = role.page("ex");
        expect(await role.answerTo(role.callIn(q.channel, 7, "background_ask", { reason: REASON }))).toEqual({
            method: "error",
            value: "host: background_ask: nothing is sent in the background while a role is in use",
        });
        expect([...p.of("dock-background-ask"), ...q.of("dock-background-ask")]).toEqual([]);
    });
});

describe("`wake_at`: one wake, at a time", () => {
    const AT = T0 / 1000 + 100;
    const wake = (h: ReturnType<typeof made>, at: unknown, change: Partial<HostCall> = {}) => h.call("wake_at", { unix_seconds: at }, change);

    it("is answered AT the time and never before it, whenever the timer comes", async () => {
        const h = made();
        h.page("ex");
        const id = wake(h, AT);
        expect(h.pending().map((t) => t.ms)).toEqual([100_000]);
        // The timer comes early (the clock says 40 s are left): nothing is answered, and what is left is waited for.
        h.clock.now = T0 + 60_000;
        h.pending()[0].run();
        expect(h.answers.has(id)).toBe(false);
        expect(h.timers.map((t) => t.ms)).toEqual([100_000, 40_000]);
        // One millisecond before: not yet.
        h.clock.now = T0 + 99_999;
        h.timers[1].run();
        expect(h.answers.has(id)).toBe(false);
        expect(h.timers.map((t) => t.ms)).toEqual([100_000, 40_000, 1]);
        h.clock.now = T0 + 100_000;
        h.timers[2].run();
        expect(h.answers.get(id)).toEqual({ method: "ok", value: null });
        // ONE wake: nothing is set again.
        expect(h.timers).toHaveLength(3);
    });

    it("a time that has passed, or is now, is answered at once", async () => {
        const h = made();
        h.page("ex");
        expect(h.answers.get(wake(h, T0 / 1000 - 5))).toEqual({ method: "ok", value: null });
        expect(h.answers.get(wake(h, T0 / 1000))).toEqual({ method: "ok", value: null });
        expect(h.timers).toEqual([]);
    });

    it("A TIME FARTHER THAN A BROWSER'S TIMER REACHES does not come early: the timer is set for the most it takes, and again", async () => {
        const h = made();
        h.page("ex");
        const days40 = 40 * 86_400;
        const id = wake(h, T0 / 1000 + days40);
        expect(h.timers.map((t) => t.ms)).toEqual([TIMER_MAX_MS]);
        h.clock.now = T0 + TIMER_MAX_MS;
        h.timers[0].run();
        expect(h.answers.has(id)).toBe(false);
        expect(h.timers.map((t) => t.ms)).toEqual([TIMER_MAX_MS, days40 * 1000 - TIMER_MAX_MS]);
        h.clock.now = T0 + days40 * 1000;
        h.timers[1].run();
        expect(h.answers.get(id)).toEqual({ method: "ok", value: null });
    });

    it("ONE IS PENDING FOR AN APP: a later one replaces it, and the one replaced ends with a failure that says so; another app's is its own", async () => {
        const h = made();
        h.page("ex");
        h.page("chat");
        const first = wake(h, AT);
        const chat = wake(h, AT, { from: "chat", app: "chat", origin: "chat" });
        const second = wake(h, AT + 50);
        expect(h.answers.get(first)).toEqual({ method: "error", value: "host: wake_at: replaced by a later wake" });
        expect(h.answers.has(chat)).toBe(false);
        expect(h.timers.map((t) => [t.ms, t.cleared])).toEqual([[100_000, true], [100_000, false], [150_000, false]]);
        // The first one's timer, should it come all the same, answers nothing.
        h.clock.now = T0 + 100_000;
        h.timers[0].run();
        expect(h.answers.has(second)).toBe(false);
        h.timers[1].run();
        expect(h.answers.get(chat)).toEqual({ method: "ok", value: null });
        h.clock.now = T0 + 150_000;
        h.timers[2].run();
        expect(h.answers.get(second)).toEqual({ method: "ok", value: null });
    });

    it("IS KEPT WHILE A PAGE OF THE APP IS OPEN: refused with none; it ends when the last one closes, not when another does", async () => {
        const h = made();
        h.page("ex", { page: false });
        expect(h.answers.get(wake(h, AT))).toEqual({ method: "error", value: "host: wake_at: a wake is kept while a page of ex is open: none is" });
        expect(h.timers).toEqual([]);
        const a = h.page("ex");
        const b = h.page("ex");
        const id = wake(h, AT);
        h.host.detach(a.channel);
        expect(h.answers.has(id)).toBe(false);
        expect(h.pending()).toHaveLength(1);
        h.host.detach(b.channel);
        expect(h.answers.get(id)).toEqual({ method: "error", value: "host: wake_at: the last page of ex closed" });
        expect(h.pending()).toEqual([]);
    });

    it("the time is whole seconds since 1970, and the plugin's own to ask: anything else is refused and nothing is set", async () => {
        const h = made();
        h.page("ex");
        const pending = wake(h, AT);
        // (A number, as the broker gives the plugin's: the digits of one as text are no time either.)
        for (const at of [-1, 1.5, "soon", "-5", String(AT), null, undefined, 10_000_000_000, Number.NaN])
            expect(h.answers.get(wake(h, at)), String(at)).toEqual({ method: "error", value: "host: wake_at: the time is whole seconds since 1970" });
        expect(h.answers.get(wake(h, AT, { from: "ex/view" }))).toEqual({ method: "error", value: "host: wake_at: a plugin asks for its own wake" });
        // (What was refused replaced nothing.)
        expect(h.answers.has(pending)).toBe(false);
        expect(h.timers.map((t) => [t.ms, t.cleared])).toEqual([[100_000, false]]);
    });

    it("a host that ends sets nothing more and lets its timers go", async () => {
        const h = made();
        h.page("ex");
        const id = wake(h, AT);
        h.host.end();
        expect(h.pending()).toEqual([]);
        h.clock.now = T0 + 100_000;
        h.timers[0].run();
        expect(h.answers.has(id)).toBe(false);
    });
});
