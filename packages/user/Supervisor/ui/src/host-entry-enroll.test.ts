// THE HOST-ONLY FRAME HEARS THE DOCK'S THREE QUESTIONS OF AN ENROLLMENT (host-entry.ts), FROM THE REAL FILE: who is
// answered at all (the dock's top page, with one port, and nobody else), and what the frame asks with its own hands
// for an answer: the sign-up service's `/status` with no token, the vault's frame as Supervisor's own `host`, and the
// auth service's record as this browser's guest. What each answer is made of is held in host/enroll.test.ts; the
// host of client plugins and the vault's frame are stood in for, and the node is the test's.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { recordRequest } from "../../../Vault/ui/src/auth-record";
import { keepOutcome, outcomeOf, takeNote, takeWord } from "./enroll-note";
import { fakeIndexedDb } from "./host/idb-fake";

const stood = vi.hoisted(() => ({ request: vi.fn() }));
vi.mock("./vault-client", () => ({ vaultRequest: stood.request }));
vi.mock("./host/chain-id", () => ({ askChainId: async () => "c0ffee" }));
vi.mock("./host/frame", () => ({ createClientPluginHost: () => ({ handle: () => undefined, serves: () => false, reread: async () => false }) }));

const ROOT = "net.example";
const MINE = `https://supervisor.${ROOT}`;
const DOCK = `https://home.${ROOT}`;
/** A round's word, made up here. */
const WORD = "a".repeat(32);
const OWNER = new Uint8Array(56).fill(0x11);
const ACTIVE = new Uint8Array(56).fill(0x22);
/** The auth service's own answers for an account with a record and for one with none (packages/system/AuthSig/test/vectors/record-pql.json: read, not copied). */
const CASES = (JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../system/AuthSig/test/vectors/record-pql.json"), "utf8")) as { cases: { account: string; answer: string }[] }).cases;
const answerFor = (account: string) => Uint8Array.from(CASES.find((c) => c.account === account)!.answer.match(/../g) ?? [], (pair) => parseInt(pair, 16));
const hexOf = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");

/** THE DOCK'S PAGE: this frame's parent, and the top of the tab. */
const dock = { postMessage: () => undefined } as unknown as Window;
/** Another window than this frame's parent. */
const elsewhere = { postMessage: () => undefined } as unknown as Window;

/** What the node was asked, in order: the host's first label and the path, the method, what went with it, and whether the browser may answer from what it kept. */
let asked: unknown[][];
/** What the node's auth service answers a record's query with: its status and its bytes. */
let recordSaid: { status: number; body: Uint8Array };

/** A question posted to the frame as `from` posts it. What came back on its port, and whether the port was closed: nothing until something comes. */
const put = (data: unknown, from: { origin?: string; source?: Window; ports?: number } = {}) => {
    const channels = Array.from({ length: from.ports ?? 1 }, () => new MessageChannel());
    const heard: { said?: unknown; closed: boolean } = { closed: false };
    if (channels[0]) {
        channels[0].port1.onmessage = (event) => void (heard.said = event.data);
        channels[0].port1.addEventListener("close", () => void (heard.closed = true));
    }
    const event = new MessageEvent("message", { data, origin: from.origin ?? DOCK, source: from.source ?? dock });
    Object.defineProperty(event, "ports", { value: channels.map((channel) => channel.port2) });
    window.dispatchEvent(event);
    return heard;
};
/** The same, waited for: the answer. */
const answered = async (data: unknown) => {
    const heard = put(data);
    await vi.waitFor(() => expect(heard.said).toBeDefined());
    return heard.said;
};

beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`${MINE}/host.html`);
    Object.defineProperty(window, "origin", { configurable: true, value: MINE });
    Object.defineProperty(window, "parent", { configurable: true, value: dock });
    // (The frame is loaded in a tab whose top is a page of its own origin: its rule for every message then admits a
    // parent that is not the top of the tab (host-entry.ts `embedded`), so what refuses such a parent below is the
    // questions' own condition and nothing before it. The top is the dock's page from there on.)
    Object.defineProperty(window, "top", { configurable: true, value: { location: { origin: MINE } } });
    await import("./host-entry");
    Object.defineProperty(window, "top", { configurable: true, value: dock });
});
beforeEach(() => {
    asked = [];
    recordSaid = { status: 200, body: answerFor("nobody") };
    stood.request.mockReset();
    window.localStorage.clear();
    // (This origin's databases, as the frame sees them: the tests' stand-in for one, new for each case.)
    vi.stubGlobal("indexedDB", fakeIndexedDb().idb);
    vi.stubGlobal("fetch", async (input: RequestInfo | URL, init: RequestInit = {}) => {
        const url = new URL(String(input));
        asked.push([`${url.hostname.split(".")[0]} ${url.pathname}`, init.method ?? "GET", init.headers ?? {}, init.body instanceof Uint8Array ? hexOf(init.body) : undefined, init.cache]);
        if (url.pathname === "/status") return Response.json({ open: true, providers: [], invite_service: "shop" });
        return new Response(recordSaid.body as BodyInit, { status: recordSaid.status });
    });
});
afterEach(() => {
    vi.unstubAllGlobals();
    Object.defineProperty(window, "top", { configurable: true, value: dock });
});

/** This browser holds a guest session (as the sign-in page keeps one: guest-session.ts), whose token is made up here. */
const guestHere = () => window.localStorage.setItem("psibase.guest-session.v1", JSON.stringify({ token: "a-token", guest: "00", exp: Math.floor(Date.now() / 1000) + 3600, publicKey: "PUB", credentialId: "CRED" }));

describe("who the frame answers", () => {
    it("THE DOCK'S TOP PAGE, WITH ONE PORT: answered on that port, once, and the port is closed", async () => {
        const heard = put({ type: "dock/sign-up-app" });
        await vi.waitFor(() => expect(heard).toEqual({ said: { asked: true, app: "shop" }, closed: true }));
    });

    it.each([
        ["a page of another app of this network", { origin: `https://shop.${ROOT}` }],
        ["a page of another network", { origin: "https://home.elsewhere.example" }],
        ["another window than this frame's parent, at the dock's origin", { source: elsewhere }],
        ["the dock's page with no port", { ports: 0 }],
        ["the dock's page with two ports", { ports: 2 }],
    ])("NOT %s: nothing is asked of anybody and nothing is answered", async (_what, from) => {
        const refused = put({ type: "dock/sign-up-app" }, from);
        // (A question the frame does take, put after it, is answered: by then the first would have been.)
        expect(await answered({ type: "dock/sign-up-app" })).toEqual({ asked: true, app: "shop" });
        expect([refused.said, asked.length]).toEqual([undefined, 1]);
    });

    it("NOT THE DOCK'S PAGE WHERE IT IS NOT THE TOP OF THE TAB (this frame's parent is framed itself): nothing is asked and nothing is answered", async () => {
        Object.defineProperty(window, "top", { configurable: true, value: elsewhere });
        const refused = put({ type: "dock/sign-up-app" });
        Object.defineProperty(window, "top", { configurable: true, value: dock });
        expect(await answered({ type: "dock/sign-up-app" })).toEqual({ asked: true, app: "shop" });
        expect([refused.said, asked.length]).toEqual([undefined, 1]);
    });
});

describe("what the frame asks with its own hands", () => {
    it("dock/sign-up-app: the sign-up service's `/status`, ONCE, WITH NO TOKEN, also where this browser holds a guest session; and of the node, not of what the browser kept", async () => {
        guestHere();
        await answered({ type: "dock/sign-up-app" });
        expect(asked).toEqual([["x-signup /status", "GET", {}, undefined, "no-store"]]);
    });

    it("dock/enroll-begin: the note is left in this origin's storage, where the sign-in page takes it, AND THE ROUND'S WORD IN THIS ORIGIN'S DATABASE, where that page looks for it; the node and the vault are asked nothing", async () => {
        expect(await answered({ type: "dock/enroll-begin", word: WORD, name: "alice", path: "/@shop/new" })).toEqual({ ok: true });
        expect([takeNote(window.localStorage, Date.now()), await takeWord(window.indexedDB, WORD), asked, stood.request.mock.calls]).toEqual([{ word: WORD, name: "alice", path: "/@shop/new" }, true, [], []]);
    });

    it("dock/enrollment, the sign-in page took the note and did not find the round's word in its database (it kept that as the round's outcome): handed out as cancelled because this browser keeps them apart, ONCE; the vault's frame and the chain are asked nothing", async () => {
        keepOutcome(window.localStorage, { word: WORD, name: "alice", is: "cancelled", cause: "kept-apart" });
        expect(await answered({ type: "dock/enrollment", word: WORD, name: "alice" })).toEqual({ is: "cancelled", cause: "kept-apart" });
        expect([outcomeOf(window.localStorage, WORD, "alice"), stood.request.mock.calls, asked]).toEqual([undefined, [], []]);
    });

    it("dock/enrollment, no outcome and the frame's own note still there: whether nobody took it is told by the one rule of this origin (signed-mark.ts: the mark a page of this origin leaves in this storage). No mark: kept apart. The mark: no vault was made", async () => {
        const said = [];
        for (const mark of [false, true]) {
            await answered({ type: "dock/enroll-begin", word: WORD, name: "alice", path: "/@shop/new" });
            if (mark) window.localStorage.setItem("psibase.own-page.v1", "1");
            said.push(await answered({ type: "dock/enrollment", word: WORD, name: "alice" }));
        }
        expect([said, asked, stood.request.mock.calls]).toEqual([
            [
                { is: "cancelled", cause: "kept-apart" },
                { is: "cancelled", cause: "not-made" },
            ],
            [],
            [],
        ]);
    });

    it("dock/enrollment, a vault was made: the vault's frame is asked as Supervisor's own `host` for the name's two keys, the auth service for the name's record AS THIS BROWSER'S GUEST, now; and the two keys cross the port as bytes", async () => {
        guestHere();
        keepOutcome(window.localStorage, { word: WORD, name: "alice", is: "made" });
        stood.request.mockResolvedValueOnce({ ok: true, value: { owner: OWNER, active: ACTIVE } });
        const said = (await answered({ type: "dock/enrollment", word: WORD, name: "alice" })) as { is: string; owner: unknown; active: unknown };
        expect({ is: said.is, owner: said.owner instanceof Uint8Array && hexOf(said.owner), active: said.active instanceof Uint8Array && hexOf(said.active) }).toEqual({ is: "made", owner: hexOf(OWNER), active: hexOf(ACTIVE) });
        expect(stood.request.mock.calls).toEqual([["host", "host", { op: "ks/made-keys", account: "alice" }]]);
        expect(asked).toEqual([["auth-sig /pql", "POST", { "Content-Type": "application/x-pql", Authorization: "Bearer a-token" }, hexOf(recordRequest("alice")), "no-store"]]);
    });

    it("dock/enrollment, a vault was made, and this browser holds no guest session: the record is asked with no token (a node that asks who reads refuses it, which is \"not read\")", async () => {
        keepOutcome(window.localStorage, { word: WORD, name: "alice", is: "made" });
        stood.request.mockResolvedValueOnce({ ok: true, value: { owner: OWNER, active: ACTIVE } });
        recordSaid = { status: 401, body: new TextEncoder().encode("sign-in required") };
        expect(await answered({ type: "dock/enrollment", word: WORD, name: "alice" })).toEqual({ is: "not-read" });
        expect(asked).toEqual([["auth-sig /pql", "POST", { "Content-Type": "application/x-pql" }, hexOf(recordRequest("alice")), "no-store"]]);
    });

    it.each([
        ["the chain holds another record of the name (the service's own answer for an account with keys)", () => ({ status: 200, body: answerFor("alice") }), "made"],
        ["the service's answer is cut short", () => ({ status: 200, body: answerFor("alice").subarray(0, 40) }), "not-read"],
        ["the node fails", () => ({ status: 503, body: answerFor("nobody") }), "not-read"],
    ])("dock/enrollment, a vault was made, and %s: read by the pages' one reader of the record, a failed read is never \"made\"", async (_what, says, is) => {
        keepOutcome(window.localStorage, { word: WORD, name: "alice", is: "made" });
        stood.request.mockResolvedValueOnce({ ok: true, value: { owner: OWNER, active: ACTIVE } });
        recordSaid = says();
        expect(((await answered({ type: "dock/enrollment", word: WORD, name: "alice" })) as { is: string }).is).toBe(is);
    });

    it.each([
        ["says it sees the vault's own pages' storage", { ok: true, value: { partition: false, accounts: [], at: 0 } }, { is: "none" }],
        ["says it is kept apart from them", { ok: true, value: { partition: true, accounts: [], at: 0 } }, { is: "cancelled", cause: "kept-apart" }],
        ["says neither", { ok: true, value: {} }, { is: "cancelled", cause: "kept-apart" }],
        ["does not answer", { ok: false, code: "unavailable" }, { is: "cancelled", cause: "kept-apart" }],
    ])("dock/enrollment, a vault was made and no keys came: the vault's frame is asked, as `host`, whether it is kept apart (`ks/held`, for the dock), and it %s; the outcome is ended and the chain is not asked", async (_what, held, said) => {
        keepOutcome(window.localStorage, { word: WORD, name: "alice", is: "made" });
        stood.request.mockResolvedValueOnce({ ok: true, value: {} }).mockResolvedValueOnce(held);
        expect(await answered({ type: "dock/enrollment", word: WORD, name: "alice" })).toEqual(said);
        expect([stood.request.mock.calls, outcomeOf(window.localStorage, WORD, "alice"), asked]).toEqual([
            [
                ["host", "host", { op: "ks/made-keys", account: "alice" }],
                ["host", "host", { op: "ks/held", app: "home" }],
            ],
            undefined,
            [],
        ]);
    });

    it("WHAT THE FRAME COULD NOT ANSWER (its asking of the vault's frame throws): answered with nothing in it, and the port is closed", async () => {
        keepOutcome(window.localStorage, { word: WORD, name: "alice", is: "made" });
        stood.request.mockImplementationOnce(() => {
            throw new Error("no frame");
        });
        const heard = put({ type: "dock/enrollment", word: WORD, name: "alice" });
        await vi.waitFor(() => expect(heard).toEqual({ said: {}, closed: true }));
    });
});
