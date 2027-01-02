// THE HOST-ONLY FRAME HEARS THE DOCK'S FOUR QUESTIONS OF AN ENROLLMENT (host-entry.ts), FROM THE REAL FILE: who is
// answered at all (the dock's top page, with one port, and nobody else), and what the frame asks with its own hands
// for an answer: the sign-up service's `/status` with no token, and the auth service's record as this browser's
// guest. THE VAULT'S FRAME IS ASKED NOTHING, which is held here by the stand-in for it: every request to it is
// counted, and there is none. What each answer is made of is held in host/enroll.test.ts; the host of client plugins
// is stood in for, and the node is the test's.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { recordRequest } from "../../../Vault/ui/src/auth-record";
import { activationDigest } from "./activation-digest";
import { type EnrollOutcome, endOutcomeFor, keepOutcome, outcomeOf, takeActivationNote, takeNote } from "./enroll-note";
import { enrollStep } from "./sign-in/enroll-round";
import type { Unlocked } from "./sign-in/passkey";

const stood = vi.hoisted(() => ({ request: vi.fn() }));
vi.mock("./vault-client", () => ({ shareVaultFrame: () => undefined, warmVault: () => undefined, vaultRequest: stood.request }));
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
/** The outcome the sign-in page keeps where a vault was made for alice in this round: the two keys as text. */
const MADE: EnrollOutcome<string> = { word: WORD, name: "alice", is: "made", app: "shop", owner: hexOf(OWNER), active: hexOf(ACTIVE) };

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

    it("dock/enroll-begin: the note is left in this origin's storage, where the sign-in page takes it, naming the app the dock says it begins the round for; the node and the vault are asked nothing", async () => {
        expect(await answered({ type: "dock/enroll-begin", word: WORD, name: "alice", path: "/@shop/new", app: "shop" })).toEqual({ ok: true });
        expect([takeNote(window.localStorage, Date.now()), asked, stood.request.mock.calls]).toEqual([{ word: WORD, name: "alice", path: "/@shop/new", app: "shop" }, [], []]);
    });

    it("dock/enroll-begin that names no app: the round is not begun, and nothing is left in this origin's storage", async () => {
        expect(await answered({ type: "dock/enroll-begin", word: WORD, name: "alice", path: "/@shop/new" })).toEqual({ ok: false });
        expect(window.localStorage.length).toBe(0);
    });

    it("dock/activate-begin, for a round whose outcome in this origin's storage says a vault was made for the app: the note is left in that storage, where the sign-in page's step of a first transaction takes it, with the digest of the app, the action and its arguments as they crossed the port; the node and the vault are asked nothing", async () => {
        const data = new Uint8Array(16).fill(0x5a);
        keepOutcome(window.localStorage, MADE);
        expect(await answered({ type: "dock/activate-begin", word: WORD, name: "alice", path: "/@shop/new", app: "shop", method: "confirm", data })).toEqual({ ok: true });
        expect([takeActivationNote(window.localStorage, Date.now()), asked, stood.request.mock.calls]).toEqual([
            { word: WORD, name: "alice", path: "/@shop/new", app: "shop", digest: activationDigest({ app: "shop", method: "confirm", data }) },
            [],
            [],
        ]);
    });

    it("dock/enrollment, the sign-in page kept an outcome that says no vault was made: handed out with its cause, ONCE; the vault's frame and the chain are asked nothing", async () => {
        keepOutcome(window.localStorage, { word: WORD, name: "alice", is: "cancelled", cause: "held" });
        expect(await answered({ type: "dock/enrollment", word: WORD, name: "alice" })).toEqual({ is: "cancelled", cause: "held" });
        expect([outcomeOf(window.localStorage, WORD, "alice"), stood.request.mock.calls, asked]).toEqual([undefined, [], []]);
    });

    it("dock/enrollment, no outcome and the frame's own note still there: whether nobody took it is told by the one rule of this origin (signed-mark.ts: the mark a page of this origin leaves in this storage). No mark: kept apart. The mark: no vault was made", async () => {
        const said = [];
        for (const mark of [false, true]) {
            await answered({ type: "dock/enroll-begin", word: WORD, name: "alice", path: "/@shop/new", app: "shop" });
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

    it("dock/enrollment, a vault was made, and the dock does not say that the first transaction was begun: the two keys are the outcome's own and cross the port as bytes, AND NOTHING ELSE OF THE OUTCOME CROSSES (the app it names is not said to the dock); THE NODE AND THE VAULT'S FRAME ARE ASKED NOTHING, also where this browser holds a guest session", async () => {
        guestHere();
        keepOutcome(window.localStorage, MADE);
        const said = (await answered({ type: "dock/enrollment", word: WORD, name: "alice" })) as { is: string; owner: unknown; active: unknown };
        expect({ is: said.is, owner: said.owner instanceof Uint8Array && hexOf(said.owner), active: said.active instanceof Uint8Array && hexOf(said.active) }).toEqual({ is: "made", owner: hexOf(OWNER), active: hexOf(ACTIVE) });
        expect(Object.keys(said).sort()).toEqual(["active", "is", "owner"]);
        expect([stood.request.mock.calls, asked]).toEqual([[], []]);
    });

    it("dock/enrollment, a vault was made, and the dock says that the first transaction was begun: the auth service is asked for the name's record AS THIS BROWSER'S GUEST, now, and it holds none: sent, with the two keys as bytes and nothing else; AND THE VAULT'S FRAME IS ASKED NOTHING", async () => {
        guestHere();
        keepOutcome(window.localStorage, MADE);
        const said = (await answered({ type: "dock/enrollment", word: WORD, name: "alice", begun: true })) as { is: string; owner: unknown; active: unknown };
        expect({ is: said.is, owner: said.owner instanceof Uint8Array && hexOf(said.owner), active: said.active instanceof Uint8Array && hexOf(said.active) }).toEqual({ is: "sent", owner: hexOf(OWNER), active: hexOf(ACTIVE) });
        expect(Object.keys(said).sort()).toEqual(["active", "is", "owner"]);
        expect(stood.request.mock.calls).toEqual([]);
        expect(asked).toEqual([["auth-sig /pql", "POST", { "Content-Type": "application/x-pql", Authorization: "Bearer a-token" }, hexOf(recordRequest("alice")), "no-store"]]);
    });

    it("FROM THE VAULT'S WORD TO THE DOCK'S ANSWER, through the sign-in page's own step, the outcome it keeps in this storage and this frame's listener: OWNER AS OWNER AND ACTIVE AS ACTIVE, each the bytes the vault's text says", async () => {
        // (What the vault's frame in the sign-in page says of a passkey just made for alice: Vault ui passkey/wire.ts `Described.made`.)
        const unlocked = { made: { account: "alice", owner: { key: hexOf(OWNER), seq: "0" }, active: { key: hexOf(ACTIVE), seq: "0" } }, wipe: () => undefined } as unknown as Unlocked;
        await enrollStep({ word: WORD, name: "alice" }, { resume: { kind: "enroll", name: "alice", word: WORD, app: "shop" }, unlocked }, {
            going: { app: "home", path: "/@shop/new" },
            note: () => undefined,
            end: (name) => endOutcomeFor(window.localStorage, name),
            make: () => new Promise<never>(() => undefined),
            session: async () => undefined,
            keep: (outcome) => keepOutcome(window.localStorage, outcome),
            home: () => undefined,
        });
        const said = (await answered({ type: "dock/enrollment", word: WORD, name: "alice" })) as { is: string; owner: unknown; active: unknown };
        expect({ is: said.is, owner: said.owner instanceof Uint8Array && hexOf(said.owner), active: said.active instanceof Uint8Array && hexOf(said.active) }).toEqual({ is: "made", owner: hexOf(OWNER), active: hexOf(ACTIVE) });
        expect(stood.request.mock.calls).toEqual([]);
    });

    /**
     * A SECOND TAB BEGINS A ROUND FOR alice AND ITS NOTE IS TAKEN: the frame is asked to begin, and the sign-in page's
     * own step runs with the real note and outcome functions on this storage, as far as sending the visitor on. (The
     * page is left there: the visit answers nothing here, and the second round keeps no outcome.)
     */
    const secondTabGoesOn = async () => {
        const SECOND = "b".repeat(32);
        await answered({ type: "dock/enroll-begin", word: SECOND, name: "alice", path: "/@shop/new", app: "shop" });
        const sent: string[] = [];
        void enrollStep({ word: SECOND, name: "alice" }, undefined, {
            going: { app: "home", path: "/@shop/new" },
            note: () => takeNote(window.localStorage, Date.now()),
            end: (name) => endOutcomeFor(window.localStorage, name),
            make: (round) => {
                sent.push(round.name);
                return new Promise<never>(() => undefined);
            },
            session: async () => undefined,
            keep: (outcome) => keepOutcome(window.localStorage, outcome),
            home: () => undefined,
        });
        await vi.waitFor(() => expect(sent).toEqual(["alice"]));
    };

    it("A NEW ROUND FOR THE SAME NAME, BEGUN IN ANOTHER TAB, HAS ITS NOTE TAKEN BY THE SIGN-IN PAGE: the outcome that says a vault was made for the name is ended before the visitor is sent on, and the first tab's question is answered from then on as a round that made no vault, WITH NO KEY; the chain and the vault's frame are asked nothing", async () => {
        keepOutcome(window.localStorage, MADE);
        await secondTabGoesOn();
        expect([await answered({ type: "dock/enrollment", word: WORD, name: "alice" }), asked, stood.request.mock.calls]).toEqual([{ is: "cancelled", cause: "not-made" }, [], []]);
    });

    it("THE SAME, WHERE THE FIRST TAB'S ROUND MADE NO VAULT AND WAS NOT TOLD WHY YET: its outcome is left as it lies, and the first tab's question is answered WITH ITS OWN CAUSE, once; then as a round that made no vault", async () => {
        keepOutcome(window.localStorage, { word: WORD, name: "alice", is: "cancelled", cause: "taken" });
        await secondTabGoesOn();
        const ask = () => answered({ type: "dock/enrollment", word: WORD, name: "alice" });
        expect([await ask(), await ask()]).toEqual([
            { is: "cancelled", cause: "taken" },
            { is: "cancelled", cause: "not-made" },
        ]);
    });

    it("A NEW ROUND FOR THE SAME NAME HAS ITS NOTE TAKEN, AND THE FIRST TAB'S ROUND IS KEPT AS CANCELLED BECAUSE THE CHAIN'S RECORD HOLDS OTHER KEYS (`other-keys`): that outcome is left as it lies, and the first tab's question, which says that the first transaction was begun, is answered `cancelled` WITH THAT CAUSE; the chain is asked nothing", async () => {
        const OTHER_KEYS: EnrollOutcome<string> = { word: WORD, name: "alice", is: "cancelled", cause: "other-keys" };
        keepOutcome(window.localStorage, OTHER_KEYS);
        await secondTabGoesOn();
        const left = outcomeOf(window.localStorage, WORD, "alice");
        expect([left, await answered({ type: "dock/enrollment", word: WORD, name: "alice", begun: true }), asked]).toEqual([OTHER_KEYS, { is: "cancelled", cause: "other-keys" }, []]);
    });

    it("A NEW ROUND FOR THE SAME NAME HAS ITS NOTE TAKEN, AND THE FIRST TAB'S QUESTION SAYS THAT THE FIRST TRANSACTION WAS BEGUN: the outcome that said a vault was made for the name is ended, and the question is answered `cancelled`, `not-made`, WITH NO KEY; THE NAME'S RECORD IS NOT ASKED FOR, and the vault's frame is asked nothing", async () => {
        keepOutcome(window.localStorage, MADE);
        await secondTabGoesOn();
        expect([await answered({ type: "dock/enrollment", word: WORD, name: "alice", begun: true }), asked, stood.request.mock.calls]).toEqual([{ is: "cancelled", cause: "not-made" }, [], []]);
    });

    it("dock/enrollment, a vault was made, the first transaction was begun, and this browser holds no guest session: the record is asked with no token (a node that asks who reads refuses it, which is \"not read\")", async () => {
        keepOutcome(window.localStorage, MADE);
        recordSaid = { status: 401, body: new TextEncoder().encode("sign-in required") };
        expect(await answered({ type: "dock/enrollment", word: WORD, name: "alice", begun: true })).toEqual({ is: "not-read" });
        expect(asked).toEqual([["auth-sig /pql", "POST", { "Content-Type": "application/x-pql" }, hexOf(recordRequest("alice")), "no-store"]]);
    });

    it.each([
        ["the chain holds another record of the name (the service's own answer for an account with keys)", () => ({ status: 200, body: answerFor("alice") }), "sent"],
        ["the service's answer is cut short", () => ({ status: 200, body: answerFor("alice").subarray(0, 40) }), "not-read"],
        ["the node fails", () => ({ status: 503, body: answerFor("nobody") }), "not-read"],
    ])("dock/enrollment, a vault was made, the first transaction was begun, and %s: read by the pages' one reader of the record, a failed read is never \"sent\"", async (_what, says, is) => {
        keepOutcome(window.localStorage, MADE);
        recordSaid = says();
        expect(((await answered({ type: "dock/enrollment", word: WORD, name: "alice", begun: true })) as { is: string }).is).toBe(is);
    });

    it("WHAT THE FRAME COULD NOT ANSWER (its asking of the node throws where it is made): answered with nothing in it, and the port is closed", async () => {
        vi.stubGlobal("fetch", () => {
            throw new Error("no network");
        });
        const heard = put({ type: "dock/sign-up-app" });
        await vi.waitFor(() => expect(heard).toEqual({ said: {}, closed: true }));
    });
});
