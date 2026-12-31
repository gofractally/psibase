// @vitest-environment node
// A CALL THE DOCK MARKED AS A READ (host.ts `Open.reads`, `MAY_ONLY_READ`; ../../../DOCK-APPS.md, section 14).
// The dock's page asks an app's plugin for itself on a channel of its own (`dock/<app>`), which the host takes as
// that app's own view calling its plugin. A plugin that is merely asked for a figure must not, while it answers:
// have a transaction signed as the person (its own service's unasked, another plugin's under a standing permission,
// a joined one, a write into its folder), have the vault use the person's key in the app or the app's own keys,
// reach an outside host, or have anybody's approval page put up. The dock says which of its calls only read
// (`reads`), the host keeps that with the open call, and every one of those is refused for a call so marked, in the
// host's own words. What is not marked (a press of the person in the dock's own UI; a page's own call) is as it was.
//
// The broker here is a stand-in: it gives each call a request number and hands the host the host calls the PLAYED
// PLUGIN makes while it answers, stamped as the broker stamps them (the request at the root, whose chain it is).
// Everything else is the host's own code: the page that asked, the check of what is signed (consent.ts), the lists.
import { describe, expect, it, vi } from "vitest";

import { accountName, accountNumber } from "../../../../../shared-ui/lib/account-codec.ts";
import type { AppKeyRequest, AppKeySaid } from "./app-keys";
import { memoryBackground } from "./background-store";
import type { HostCall, Outcome } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload, type SubmitRequest } from "./host";
import type { OutsideRequest, OutsideResponse } from "./outside";
import { memoryOutside } from "./outside-store";
import { accountNumber as n, packSetAppPath } from "./transaction";
import { type WrittenHostCall, appliedOf, handedOut } from "../test/handed-out";
import { channelOf, spelt } from "../test/named";

const CHAIN = "c0ffee";
// WHO IS SIGNED IN: a name whose number reads back as the name, and one whose number is a hash of it (the tree's own
// coder says which is which; checked below and not assumed).
const READABLE = "tkaghnhqw";
const HASHED = "tkbznonku";
const PEOPLE = [
    ["a readable name", READABLE],
    ["a hashed name", HASHED],
] as const;
/** Each case, once for each kind of name the person may be signed in under. */
const forEachPerson = (name: string, run: (person: string) => Promise<void>) => {
    for (const [kind, person] of PEOPLE) it(`${name} (signed in under ${kind})`, () => run(person));
};

/** The refusal of a call that may only read, as a plugin is answered it. */
const READS = /^host: (?:[a-z_]+: |an outside host is contacted only for what a page asked: )?this call may only read/;
type Answer = { method: string; value: unknown };
/** The plugin was answered the refusal of a call that may only read. */
const refusedAsRead = (said: Answer) => {
    expect(said.method).toBe("error");
    expect(said.value).toMatch(READS);
};

/**
 * What a played plugin does while it answers: one host call, with what the broker stamps on it where that is not "the
 * app's own plugin, serving its own view". A transaction is handed over as the broker hands one out, ONE PACKED RECORD
 * (../test/handed-out.ts writes it from what is said here by name).
 */
type Does = { method: string; args?: unknown; stamps?: Partial<WrittenHostCall> };

const H = 0x80000000;
const KEY = { seed: "bitcoin", path: [(H | 84) >>> 0, (H | 1) >>> 0, H >>> 0, 0, 5], tweak: "" };
const DIGEST = "33".repeat(32);
const CONTEXT = "aa".repeat(8);
/** A vault that answers everything it is asked. */
const vault = (request: AppKeyRequest): AppKeySaid => {
    if (request.op === "ks/own") {
        const inner = request.request;
        if (inner.op === "status") return { ok: true, value: { state: "unlocked" } };
        if (inner.op === "extended-public") return { ok: true, value: { key: new Uint8Array(78).fill(0x55) } };
        if (inner.op === "sign") return { ok: true, value: { signatures: inner.items.map(() => new Uint8Array(64).fill(0xcd)) } };
        if (inner.op === "list-imported") return { ok: true, value: { names: ["imported/1"] } };
        return { ok: true, value: { ticket: "t1" } };
    }
    if (request.op === "ks/app-pub") return { ok: true, value: { key: Uint8Array.of(2, ...new Uint8Array(32).fill(0x11)) } };
    if (request.op === "ks/app-xpub") return { ok: true, value: { key: Uint8Array.of(2, ...new Uint8Array(64).fill(0x11)) } };
    if (request.op === "ks/app-sign") return { ok: true, value: { signatures: request.items.map(() => new Uint8Array(64).fill(0xcd)) } };
    if (request.op === "ks/app-decap") return { ok: true, value: { secrets: request.items.map(() => new Uint8Array(32).fill(0xee)) } };
    if (request.op === "ks/key-answer") return { ok: true, value: { answer: Uint8Array.of(...request.ask.subarray(0, 16), ...new Uint8Array(50).fill(0xab)) } };
    return { ok: false, code: "invalid-input" };
};

const made = (person: string) => {
    const store = memoryBackground();
    const outsideStore = memoryOutside();
    /** What was handed on to be signed, the outside requests that were made, what the vault was asked, the keys queued to be published. */
    const submitted: SubmitRequest[] = [];
    const outside: { host: string; page: Channel; via: string }[] = [];
    const keys: AppKeyRequest[] = [];
    const published: [string, number][] = [];
    const answers = new Map<number, Answer>();
    const waiting = new Map<number, (answer: Answer) => void>();
    const host = new ClientHost({
        user: person,
        chain: CHAIN,
        session: 3,
        submit: async (request: SubmitRequest) => (submitted.push(request), { block: 12 }),
        query: async () => {
            throw new Error("the node is asked nothing here");
        },
        headStamp: async () => 12,
        outsideStore,
        outside: async (request: OutsideRequest, page: Channel, via: string): Promise<OutsideResponse> => (outside.push({ host: request.host, page, via }), { status: 200, contentType: "text/plain", body: new Uint8Array([1]) }),
        appKeys: async (request: AppKeyRequest) => (keys.push(request), vault(request)),
        backgroundStore: store,
        now: () => 1_800_000_000_000,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as {
        broker: unknown;
        plugins: Map<string, Promise<boolean>>;
        channels: Set<Channel>;
        open: Map<number, unknown>;
        process(outcome: Outcome): void;
        answer(id: number, method: string, json: string): void;
        applied(id: number, packed: Uint8Array): void;
        pendingKeys: unknown;
    };
    // (No broker runs here: what the host would answer a plugin's host call is recorded.)
    const answered = (id: number, answer: Answer) => {
        answers.set(id, answer);
        waiting.get(id)?.(answer);
    };
    inner.answer = (id, method, json) => answered(id, { method, value: JSON.parse(json) as unknown });
    // (A transaction that was applied is answered by one packed `Applied`, and by nothing written as JSON: noted as `applied`, with the members the record has.)
    inner.applied = (id, packed) => answered(id, { method: "applied", value: appliedOf(packed) });
    // (The person's keys that wait to be published: none ride here; what a plugin asks to have published is noted.)
    inner.pendingKeys = {
        suffix: async () => ({ actions: [], account: false, carrier: "" }),
        applied: () => undefined,
        failed: async () => undefined,
        asked: async (app: string, kind: number) => (published.push([app, kind]), null),
        answerKind: async () => 1,
    };
    const none = (more: Partial<Outcome> = {}): Outcome => ({ error: null, request: 0, hostCalls: [], outside: [], log: [], nextDeadline: 0, ...more });
    /** What each app's plugin does while it answers a method (a live query: "live"): `app method` → the host calls, given the request at the root. */
    const plays = new Map<string, (root: number) => HostCall[]>();
    let lastRequest = 40;
    let lastCall = 100;
    /** The requests the broker was given, in turn: how each was asked and its number. */
    const requests: { how: "call" | "callShown" | "live"; app: string; method: string; request: number }[] = [];
    const taken = (how: "call" | "callShown" | "live", app: string, method: string) => {
        const request = ++lastRequest;
        requests.push({ how, app, method, request });
        return none({ request, hostCalls: plays.get(`${app} ${method}`)?.(request) ?? [] });
    };
    inner.broker = {
        call: (app: string, method: string) => taken("call", app, method),
        callShown: (app: string, method: string) => taken("callShown", app, method),
        live: (app: string) => taken("live", app, "live"),
        cancel: () => none(),
        listen: () => undefined,
    };
    /**
     * The plugin of `app` makes these host calls while it answers `method` ("live": a live query). Answers the host's
     * own number of each, in order, for `answerTo`.
     */
    const plays_ = (app: string, method: string, ...does: Does[]): number[] => {
        const ids = does.map(() => ++lastCall);
        plays.set(`${app} ${method}`, (root) =>
            does.map((one, i) => handedOut({ id: ids[i], from: app, app, origin: app, root, own: true, method: one.method, json: JSON.stringify(one.args ?? {}), notification: false, confirm: false, ...one.stamps })),
        );
        return ids;
    };
    /** A channel the host has attached, whose app's plugin is started; what it was sent. */
    const channel = (app: string, as: Partial<Channel>) => {
        const sent: Payload[] = [];
        const made: Channel = channelOf({ app, ...as, send: (payload) => void sent.push(payload) });
        inner.plugins.set(app, Promise.resolve(true));
        inner.channels.add(made);
        return { channel: made, sent };
    };
    /** THE DOCK'S OWN CHANNEL to `app`'s plugin (`dock/<app>`), as the frame makes it: the dock's, and no page of the app. */
    const dockOwn = (app: string) => channel(app, { shell: "home" });
    /** A PAGE of `app` that the dock carries; and one at the app's own address. */
    const carried = (app: string) => channel(app, { shell: "home", page: true });
    const ownAddress = (app: string) => channel(app, { page: true });
    let pageId = 0;
    /** The page behind `on` calls its app's plugin (`reads`: as the dock marks a call that only reads); resolves with the request's number once the plugin was given it. */
    const call = async (on: Channel, method: string, reads?: true): Promise<number> => {
        const before = requests.length;
        (host.call as (...given: unknown[]) => void)(on, ++pageId, method, "{}", undefined, reads);
        // (The plugin is started already: the broker is asked in the turn after.)
        await inner.plugins.get(on.app);
        await Promise.resolve();
        expect(requests.length).toBe(before + 1);
        return requests[before].request;
    };
    /** The same for a live query. */
    const live = async (on: Channel, reads?: true): Promise<number> => {
        const before = requests.length;
        (host.live as (...given: unknown[]) => void)(on, ++pageId, new Uint8Array([1, 2]), reads);
        await inner.plugins.get(on.app);
        await Promise.resolve();
        expect(requests.length).toBe(before + 1);
        return requests[before].request;
    };
    /** The plugin answered the page's call `request`: it is open no more. */
    const over = (request: number, app: string) => inner.process(none({ outside: [{ to: `${app}/view`, from: app, inReplyTo: request, method: "ok", json: "null" }] } as unknown as Partial<Outcome>));
    /** A host call the plugin makes later, in the chain of the request `root` (0: of its own accord). */
    const later = (app: string, root: number, does: Does): number => {
        const id = ++lastCall;
        inner.process(none({ hostCalls: [handedOut({ id, from: app, app, origin: app, root, own: root !== 0, method: does.method, json: JSON.stringify(does.args ?? {}), notification: false, confirm: false, ...does.stamps })] }));
        return id;
    };
    const answerTo = (id: number) => new Promise<Answer>((resolve) => (answers.has(id) ? resolve(answers.get(id)!) : void waiting.set(id, resolve)));
    return { host, inner, store, outsideStore, submitted, outside, keys, published, requests, answers, plays: plays_, dockOwn, carried, ownAddress, call, live, over, later, answerTo };
};

/** The broker's `submit` body: bytes in hex text. */
const tx = (...actions: [string, string, string?][]) => ({ actions: actions.map(([service, method, data]) => ({ service, method, data: data ?? "010203" })), evidence: null, evidence_by: null });
const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
/** A write into `app`'s own folder of the person's files, as the file store's plugin builds it. */
const folderWrite = (app: string) => tx(["ipfs", "setAppPath", hex(packSetAppPath({ app: n(app)!, path: "settings.dat", id: "bafkreihdwdcefgh4dqkjv67uzcmw7ojee6xedzdetojuzjevtenxquvyku" }))]);

/**
 * EVERY WAY A TRANSACTION IS SIGNED FOR A PAGE WITH NOBODY ASKED (consent.ts: the branches), each as the broker says
 * it of a chain a call to `shop`'s plugin began: [the branch, the plugin's host call].
 */
const SIGNED: [string, Does][] = [
    ["shop's own action, unasked (own)", { method: "submit", args: tx(["shop", "sell"]) }],
    ["another app's action under its plugin's standing permission (standing)", { method: "submit", args: tx(["tokens", "credit"]), stamps: { from: "tokens", app: "tokens", own: false, under: "tokens" } }],
    ["several apps' actions, the other's plugin having said the person allowed its own (joined)", { method: "submit", args: tx(["shop", "sell"], ["tokens", "credit"]), stamps: { joined: [{ service: "tokens", how: "once" }] } }],
    ["a write into shop's folder of the person's files (app-folder)", { method: "submit", args: folderWrite("shop"), stamps: { from: "ipfs", app: "ipfs", own: false, under: "ipfs" } }],
];
/** EVERY USE OF THE PERSON'S KEYS THE MEND NAMES, each as shop's plugin asks it: [the call, its arguments, what is used on head]. */
const OPENED: [string, object][] = [
    ["app_decap", { key: { kind: 0, label: "", child: 0 }, expected: "", items: [{ eph: "02" + "22".repeat(32), context: CONTEXT }] }],
    ["app_sign", { expected: "", items: [{ digest: DIGEST, context: CONTEXT }] }],
    ["vault_status", {}],
    ["vault_xpub", { key: { ...KEY, path: KEY.path.slice(0, 3) } }],
    ["vault_sign", { items: [{ kind: 0, key: KEY, digest: DIGEST }] }],
    ["vault_names", {}],
    ["vault_ticket", { kind: 1, seed: "bitcoin" }],
];
const PRESENTED = { app: "tokens", route: "request", request: "0123456789abcdef0123456789abcdef", asker: "shop", origin: "shop" };
/** Another app's plugin, called on the chain shop's plugin serves, asks for its approval page (the broker hands it out to be shown on a dock's channel). */
const PRESENT: Does = { method: "present", args: PRESENTED, stamps: { from: "tokens", app: "tokens", own: false } };
const OUTSIDE: Does = { method: "outside", args: { host: "api.example.com", request: { method: "GET", path: "/rate", content_type: "", body: "" } } };

describe("the names the cases sign in under", () => {
    it("are of the kinds they are said to be, by the tree's own coder", () => {
        expect(accountName(accountNumber(READABLE))).toBe(READABLE);
        expect(accountNumber(HASHED) >> 63n).toBe(1n);
        expect(accountName(accountNumber(HASHED))).toMatch(/^#[a-z2-7]{13}$/);
    });
});

describe("A CALL THE DOCK MARKED AS A READ, on its own channel to an app's plugin: the plugin that answers has nothing signed", () => {
    for (const [branch, submit] of SIGNED)
        forEachPerson(`a call: ${branch}: refused in the host's words, nothing handed on to be signed`, async (person) => {
            const h = made(person);
            const [id] = h.plays("shop", "badge", submit);
            await h.call(h.dockOwn("shop").channel, "badge", true);
            refusedAsRead(await h.answerTo(id));
            expect(h.submitted).toEqual([]);
        });

    for (const [branch, submit] of SIGNED)
        forEachPerson(`a live query: ${branch}: refused the same way, however long the query stays open`, async (person) => {
            const h = made(person);
            const [id] = h.plays("shop", "live", submit);
            const root = await h.live(h.dockOwn("shop").channel, true);
            refusedAsRead(await h.answerTo(id));
            // (And at a later answer of the same query, which is open for as long as the dock watches.)
            refusedAsRead(await h.answerTo(h.later("shop", root, submit)));
            expect(h.submitted).toEqual([]);
        });

    forEachPerson("THE MARK IS THE CALL'S, not the channel's: with a read and a press open at once on the one channel, what the plugin sends in the read's chain is refused and what it sends in the press's is signed", async (person) => {
        const h = made(person);
        const dock = h.dockOwn("shop");
        const [inRead] = h.plays("shop", "badge", { method: "submit", args: tx(["shop", "sell"]) });
        const [inPress] = h.plays("shop", "add", { method: "submit", args: tx(["shop", "add"]) });
        const read = await h.call(dock.channel, "badge", true);
        await h.call(dock.channel, "add");
        refusedAsRead(await h.answerTo(inRead));
        expect((await h.answerTo(inPress)).method).toBe("applied");
        expect(h.submitted.map((s) => s.actions.map((a) => spelt(a).method))).toEqual([["add"]]);
        // The read is still open, and still only reads.
        refusedAsRead(await h.answerTo(h.later("shop", read, { method: "submit", args: tx(["shop", "sell"]) })));
        expect(h.submitted).toHaveLength(1);
    });

    forEachPerson("once the read is answered its request is open no more: what the plugin sends for it afterwards is refused as for any call that is over", async (person) => {
        const h = made(person);
        const root = await h.call(h.dockOwn("shop").channel, "badge", true);
        h.over(root, "shop");
        const said = await h.answerTo(h.later("shop", root, { method: "submit", args: tx(["shop", "sell"]) }));
        expect(said).toEqual({ method: "error", value: "host: the call this transaction answers is no longer open" });
        expect(h.submitted).toEqual([]);
    });
});

describe("A CALL THE DOCK MARKED AS A READ: no key is opened, no outside host is reached, nobody is shown anything", () => {
    for (const [method, args] of OPENED)
        forEachPerson(`${method}: refused in the host's words, and the vault is not asked`, async (person) => {
            const h = made(person);
            const [id] = h.plays("shop", "badge", { method, args });
            await h.call(h.dockOwn("shop").channel, "badge", true);
            refusedAsRead(await h.answerTo(id));
            expect(h.keys).toEqual([]);
        });

    forEachPerson("app_publish: refused, and the person's key in the app is not queued to ride their next transaction", async (person) => {
        const h = made(person);
        const [id] = h.plays("shop", "badge", { method: "app_publish", args: { kind: 1 } });
        await h.call(h.dockOwn("shop").channel, "badge", true);
        refusedAsRead(await h.answerTo(id));
        expect(h.published).toEqual([]);
    });

    forEachPerson("key_answer (the key directory's plugin, called on the read's chain): no answer is made with the person's key in the app", async (person) => {
        const h = made(person);
        const [id] = h.plays("shop", "badge", { method: "key_answer", args: { from: "bobby2", app: "shop", ask: "00".repeat(49) }, stamps: { from: "key-roots", app: "key-roots", own: false } });
        await h.call(h.dockOwn("shop").channel, "badge", true);
        const said = await h.answerTo(id);
        expect(said.method).toBe("error");
        expect(h.keys).toEqual([]);
    });

    forEachPerson("outside: a host on the person's own list for this app is not contacted", async (person) => {
        const h = made(person);
        await h.outsideStore.set(CHAIN, person, "shop", "shop", "api.example.com", true);
        const [id] = h.plays("shop", "badge", OUTSIDE);
        await h.call(h.dockOwn("shop").channel, "badge", true);
        refusedAsRead(await h.answerTo(id));
        expect(h.outside).toEqual([]);
    });

    forEachPerson("present, by a second plugin on the read's chain: refused, not answered ok; the dock is sent no `dock-present`, and no page of that app is told a request waits", async (person) => {
        const h = made(person);
        const dock = h.dockOwn("shop");
        const wallet = h.carried("tokens");
        const [id] = h.plays("shop", "badge", PRESENT);
        await h.call(dock.channel, "badge", true);
        refusedAsRead(await h.answerTo(id));
        expect(dock.sent).toEqual([]);
        expect(wallet.sent).toEqual([]);
    });

    forEachPerson("present, by the asked plugin itself: refused, and no page of the app is told to show anything", async (person) => {
        const h = made(person);
        const dock = h.dockOwn("shop");
        const page = h.carried("shop");
        const [id] = h.plays("shop", "badge", { method: "present", args: { ...PRESENTED, app: "shop" } });
        await h.call(dock.channel, "badge", true);
        refusedAsRead(await h.answerTo(id));
        expect([...dock.sent, ...page.sent]).toEqual([]);
    });

    forEachPerson("A PLUGIN'S QUESTION RAISED INSIDE A READ IS REFUSED BEFORE ANYBODY IS TOLD: the host's own question (`ask`) and the app's question about sending in the background (`background_ask`), a page of the app being open in the dock", async (person) => {
        const h = made(person);
        const dock = h.dockOwn("shop");
        const page = h.carried("shop");
        const [question, background] = h.plays("shop", "badge", { method: "ask", args: { question: { title: "Sell it?", text: "yes or no" } } }, { method: "background_ask", args: { reason: "Restock when it runs out" } });
        await h.call(dock.channel, "badge", true);
        for (const id of [question, background]) refusedAsRead(await h.answerTo(id));
        expect([...dock.sent, ...page.sent]).toEqual([]);
        // (And nothing was kept of the question: the person's switch has no row.)
        expect(await h.store.get(CHAIN, person, "shop")).toBeUndefined();
    });

    forEachPerson("THE RULE IS THE HOST'S, WHATEVER THE CHANNEL: were a call on a page's channel marked, the questions it raises and the pages it would show are refused the same, and the dock is told nothing", async (person) => {
        const h = made(person);
        const page = h.carried("shop");
        const [submit, present, background] = h.plays("shop", "badge", { method: "submit", args: tx(["shop", "sell"]) }, PRESENT, { method: "background_ask", args: { reason: "Restock when it runs out" } });
        await h.call(page.channel, "badge", true);
        for (const id of [submit, present, background]) refusedAsRead(await h.answerTo(id));
        expect(page.sent).toEqual([]);
        expect(h.submitted).toEqual([]);
    });
});

describe("`dock-present` goes only to a channel that is a page (host.ts `Channel.page`)", () => {
    forEachPerson("a press on the dock's own channel (not marked): a second plugin's `present` is REFUSED at once, not answered ok with nobody shown", async (person) => {
        const h = made(person);
        const dock = h.dockOwn("shop");
        const [id] = h.plays("shop", "add", PRESENT);
        await h.call(dock.channel, "add");
        const said = await h.answerTo(id);
        expect(said.method).toBe("error");
        expect(said.value).toMatch(/^host: tokens's page is not brought to the front from a page of shop/);
        expect(dock.sent.filter((p) => p.kind === "dock-present")).toEqual([]);
    });

    forEachPerson("THE CONTROL: on the channel of a page the dock carries it is shown as today: the dock is told on that page's channel, and the plugin is answered ok", async (person) => {
        const h = made(person);
        const page = h.carried("shop");
        const [id] = h.plays("shop", "buy", PRESENT);
        await h.call(page.channel, "buy");
        expect(await h.answerTo(id)).toEqual({ method: "ok", value: null });
        expect(page.sent).toEqual([{ kind: "dock-present", session: 3, app: "tokens", request: PRESENTED.request }]);
    });
});

describe("THE CONTROLS: what is not marked is as it was", () => {
    for (const [branch, submit] of SIGNED)
        forEachPerson(`a press in the dock's own UI (the same call, not marked): ${branch}: signed, for the dock's channel`, async (person) => {
            const h = made(person);
            const dock = h.dockOwn("shop");
            const [id] = h.plays("shop", "add", submit);
            await h.call(dock.channel, "add");
            expect(await h.answerTo(id)).toEqual({ method: "applied", value: { block: { number: 12, id: "" } } });
            expect(h.submitted).toHaveLength(1);
            expect(h.submitted[0].channel).toBe(dock.channel);
        });

    forEachPerson("a page's own call signs as today: a page of the app that the dock carries, and one at the app's own address; and so does what its own live query's plugin sends", async (person) => {
        for (const where of ["carried", "ownAddress"] as const) {
            const h = made(person);
            const page = h[where]("shop");
            const [id] = h.plays("shop", "buy", { method: "submit", args: tx(["shop", "sell"]) });
            const [inLive] = h.plays("shop", "live", { method: "submit", args: tx(["shop", "sell"]) });
            await h.call(page.channel, "buy");
            expect((await h.answerTo(id)).method, where).toBe("applied");
            await h.live(page.channel);
            expect((await h.answerTo(inLive)).method, where).toBe("applied");
            expect(h.submitted.map((s) => s.channel), where).toEqual([page.channel, page.channel]);
        }
    });

    for (const [method, args] of OPENED)
        forEachPerson(`a press in the dock's own UI: ${method} reaches the vault as today`, async (person) => {
            const h = made(person);
            const [id] = h.plays("shop", "add", { method, args });
            await h.call(h.dockOwn("shop").channel, "add");
            expect((await h.answerTo(id)).method).toBe("ok");
            expect(h.keys).toHaveLength(1);
        });

    forEachPerson("a press in the dock's own UI: app_publish queues the key, key_answer is made, and a listed outside host is contacted, as today", async (person) => {
        const h = made(person);
        await h.outsideStore.set(CHAIN, person, "shop", "shop", "api.example.com", true);
        const dock = h.dockOwn("shop");
        const [publish, answer, outside] = h.plays(
            "shop",
            "add",
            { method: "app_publish", args: { kind: 1 } },
            { method: "key_answer", args: { from: "bobby2", app: "shop", ask: "00".repeat(49) }, stamps: { from: "key-roots", app: "key-roots", own: false } },
            OUTSIDE,
        );
        await h.call(dock.channel, "add");
        expect((await h.answerTo(publish)).method).toBe("ok");
        expect((await h.answerTo(answer)).method).toBe("ok");
        expect((await h.answerTo(outside)).method).toBe("ok");
        expect(h.published).toEqual([["shop", 1]]);
        expect(h.keys.map((k) => k.op)).toEqual(["ks/key-answer"]);
        expect(h.outside).toEqual([{ host: "api.example.com", page: dock.channel, via: "shop" }]);
    });

    forEachPerson("a page's own call, not marked: its plugin's question about sending in the background is put to the dock on that page's channel, as today", async (person) => {
        const h = made(person);
        const page = h.carried("shop");
        h.plays("shop", "buy", { method: "background_ask", args: { reason: "Restock when it runs out" } });
        await h.call(page.channel, "buy");
        await vi.waitFor(() => expect(page.sent).toEqual([{ kind: "dock-background-ask", session: 3, ask: 1, app: "shop", reason: "Restock when it runs out" }]));
    });

    forEachPerson("what a marked call MAY do is done: the plugin's reads of its own service are not refused for the mark", async (person) => {
        const h = made(person);
        const [id] = h.plays("shop", "badge", { method: "background" });
        await h.call(h.dockOwn("shop").channel, "badge", true);
        // (Whether the person's switch is on: a read of this host's own record, answered as for any call.)
        expect(await h.answerTo(id)).toEqual({ method: "ok", value: false });
    });
});

describe("THE BACKGROUND RULE IS AS IT WAS (../../../BACKGROUND-SEND.md): a transaction no call is at the root of", () => {
    const UNDER = { under: "shop", joined: [], permission: "restock at its time", root: 0, own: false };
    const own = { method: "submit", args: tx(["shop", "restock"]), stamps: UNDER };

    forEachPerson("with only the dock's channel to the app (a read open on it, the switch ON): refused, no page of the app is open", async (person) => {
        const h = made(person);
        await h.store.set(CHAIN, person, "shop", true, "Restock");
        await h.call(h.dockOwn("shop").channel, "badge", true);
        expect(await h.answerTo(h.later("shop", 0, own))).toEqual({ method: "error", value: "host: no page asked for this transaction: no page of shop is open" });
        expect(h.submitted).toEqual([]);
    });

    forEachPerson("with a page of the app that the dock carries and the switch OFF (a read open beside it): refused for the switch", async (person) => {
        const h = made(person);
        h.carried("shop");
        await h.call(h.dockOwn("shop").channel, "badge", true);
        const said = await h.answerTo(h.later("shop", 0, own));
        expect(said.method).toBe("error");
        expect(said.value).toBe(`host: no page asked for this transaction: "Background transactions" is not switched on for shop as ${person} on this device`);
        expect(h.submitted).toEqual([]);
    });

    forEachPerson("with such a page and the switch ON: signed through that page as today, a read being open or not", async (person) => {
        const h = made(person);
        await h.store.set(CHAIN, person, "shop", true, "Restock");
        const page = h.carried("shop");
        await h.call(h.dockOwn("shop").channel, "badge", true);
        expect((await h.answerTo(h.later("shop", 0, own))).method).toBe("applied");
        expect(h.submitted).toHaveLength(1);
        expect(h.submitted[0].channel).toBe(page.channel);
        expect(h.submitted[0].background).toEqual({ words: "restock at its time" });
    });
});
