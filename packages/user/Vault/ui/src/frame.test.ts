// @vitest-environment node
// THE MESSAGE DOOR OF THE VAULT'S FRAME (frame.ts), RUN: who is answered, which requests the frame's page answers
// itself, which it refuses, and what it does before its worker is told.
//
// frame.ts is the page's own script: loading it makes the worker and takes up the window's messages. Here it is loaded
// with stand-ins for what a browser gives a frame (its window and the windows above it, where it is, the cookies, a
// worker that records what it is told), and messages are handed to the listener it registered, as a browser hands them.
// What the passkey door itself does with a request is held where that door is run (passkey/*.test.ts); here it is a
// stand-in that records what reached it.
//
// THE COOKIES are the jar of browser.testkit.ts, which takes a cookie out where a script asks it to and can be made to
// refuse a write: the dock's sign-out removes cookies (the hold secrets, enter/epoch.ts) and writes one.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { type Jar, fakeJar } from "./browser.testkit";

const SUPERVISOR = "https://supervisor.net.test";
const HOME = "https://home.net.test";
const NOTES = "https://notes.net.test";

type Reply = { type?: string; id?: string; ok?: boolean; code?: string; message?: string; value?: unknown };

/** The window directly above the frame: what it is told, and to which origin. */
let said: { reply: Reply; to: string }[];
/** What the frame's worker is told, each with the cookies as they stood at that moment. */
let told: { message: Record<string, unknown>; cookies: string }[];
/** What reached the passkey door. */
let door: unknown[];
/**
 * How often the frame's page LOOKED FOR the passkey door. It does so at once, in the turn the message is handed in,
 * and asks the door only later: so "the door was not asked" is read here, where it can be read without waiting.
 */
let sought: number;
/** What the passkey door does with a request, in this test. */
let doorAnswers: (request: unknown) => Promise<unknown>;
/** The cookies of the vault's host. */
let jar: Jar;
/** The frame's worker answers: what it says is handed to the frame's page as the browser hands it. */
let workerAnswers: (event: { data: Record<string, unknown> }) => void;
let parent: { postMessage: (reply: Reply, to: string) => void };
let listener: (event: { origin: string; source: unknown; data: unknown }) => void;
/** Called with each reply as it is said: for one that comes after the door's own answer. */
let onReply: ((reply: Reply) => void) | undefined;

class DoorError extends Error {
    constructor(
        public code: string,
        message: string,
    ) {
        super(message);
    }
}

/**
 * The frame's page, loaded. `top`: whether the window directly above it is the page at the top (the supervisor's own
 * page), or a frame itself (the supervisor inside an app's page). `ancestors`: what the browser lists above the frame,
 * nearest first; none where it gives no such list.
 */
const load = async ({ top = true, ancestors }: { top?: boolean; ancestors?: string[] } = {}) => {
    const window: Record<string, unknown> = {
        addEventListener: (kind: string, fn: typeof listener) => {
            if (kind === "message") listener = fn;
        },
    };
    window.parent = parent;
    window.top = top ? parent : {};
    vi.stubGlobal("window", window);
    vi.stubGlobal("location", { protocol: "https:", host: "vault.net.test", ancestorOrigins: ancestors });
    vi.resetModules();
    await import("./frame");
};

/** A request as the window above hands it to the frame. */
const hand = (id: string, service: string, request: Record<string, unknown>, from: { origin?: string; source?: unknown } = {}) =>
    listener({ origin: from.origin ?? SUPERVISOR, source: "source" in from ? from.source : parent, data: { type: "vault-request", id, service, account: "bob", request } });
/** The reply to the request `id`, once it is said. */
const replyTo = (id: string): Promise<Reply> =>
    new Promise((done) => {
        const found = said.find((s) => s.reply.id === id);
        if (found) return done(found.reply);
        onReply = (reply) => reply.id === id && done(reply);
    });
/** What the worker was told of requests (not of where the frame is, which it is told once as it is made). */
const forwarded = () => told.filter((t) => typeof t.message.id === "string");

beforeEach(() => {
    said = [];
    told = [];
    door = [];
    onReply = undefined;
    doorAnswers = async (request) => ({ answered: (request as { op: string }).op });
    jar = fakeJar();
    parent = {
        postMessage: (reply, to) => {
            said.push({ reply, to });
            onReply?.(reply);
        },
    };
    const document = jar.document();
    vi.stubGlobal("document", document);
    vi.stubGlobal(
        "Worker",
        class {
            // (What the frame's page takes the worker's answers with: kept, so that a test can have the worker answer.)
            set onmessage(taken: (event: { data: Record<string, unknown> }) => void) {
                workerAnswers = taken;
            }
            postMessage(message: Record<string, unknown>) {
                told.push({ message, cookies: document.cookie });
            }
        },
    );
    // (What frame.ts loads by its address when the passkey door is first asked: passkey/ops-entry.ts.)
    sought = 0;
    const ops = {
        PasskeyError: DoorError,
        passkeyOp: (request: unknown) => {
            door.push(request);
            return doorAnswers(request);
        },
    };
    Object.defineProperty(globalThis, "vaultPasskeyOps", {
        configurable: true,
        get: () => {
            sought += 1;
            return ops;
        },
    });
});
afterEach(() => {
    delete (globalThis as { vaultPasskeyOps?: unknown }).vaultPasskeyOps;
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

// The door as it answers today (`pk/keeps-account-key`), and the two requests that carry a key a person brought in
// and take its name off again (gofractally/psibase#3409): each is the passkey door's, and is held to its one asker.
const PASSKEY_DOOR: [string, Record<string, unknown>][] = [
    ["pk/keeps-account-key", { op: "pk/keeps-account-key", account: "bob" }],
    ["pk/keep-brought", { op: "pk/keep-brought", account: "bob", privateKey: "(the key's text)" }],
    ["pk/drop-brought", { op: "pk/drop-brought", account: "bob", publicKey: "k1:02aa" }],
];

describe("THE PASSKEY DOOR (what begins `pk/`): answered in the frame's own page, and ONLY to the supervisor's own page at the top", () => {
    for (const [op, request] of PASSKEY_DOOR) {
        it(`${op}, asked by the supervisor's own page at the top: the door is handed the request as it came, its answer goes back to the supervisor, and the worker is told nothing`, async () => {
            await load();
            hand("1", "supervisor", request);
            expect(await replyTo("1")).toEqual({ type: "vault-reply", id: "1", ok: true, value: { answered: op } });
            expect(said.find((s) => s.reply.id === "1")?.to).toBe(SUPERVISOR);
            expect(door).toEqual([request]);
            expect(forwarded()).toEqual([]);
        });

        it(`${op}, asked IN AN APP'S NAME (the supervisor passing on an app's call): refused, the door is not looked for, and the worker is not told`, async () => {
            await load();
            hand("2", "notes", request);
            expect(said.map((s) => s.reply).filter((r) => r.id === "2")).toEqual([{ type: "vault-reply", id: "2", ok: false, code: "invalid-input", message: "not a request an app can make" }]);
            expect(sought).toBe(0);
            expect(forwarded()).toEqual([]);
        });

        it(`${op}, asked by the supervisor's frame INSIDE AN APP'S PAGE (it is not the page at the top), in the supervisor's own name: refused the same`, async () => {
            await load({ top: false, ancestors: [SUPERVISOR, NOTES] });
            hand("3", "supervisor", request);
            expect(said.map((s) => s.reply).filter((r) => r.id === "3")).toEqual([{ type: "vault-reply", id: "3", ok: false, code: "invalid-input", message: "not a request an app can make" }]);
            expect(sought).toBe(0);
            expect(forwarded()).toEqual([]);
        });

        it(`${op}, from another origin, and from a window that is not the one directly above: the door is not looked for`, async () => {
            await load();
            hand("4", "supervisor", request, { origin: NOTES });
            expect(sought).toBe(0);
            hand("5", "supervisor", request, { source: {} });
            expect(sought).toBe(0);
        });
    }

    it("WHAT IS THE WORKER'S, from another origin, and from a window that is not the one directly above: the worker is not told", async () => {
        await load();
        const request = { op: "ks/sign", digest: "11", publicKey: "22" };
        hand("4", "host", request, { origin: NOTES });
        expect(forwarded()).toEqual([]);
        hand("5", "host", request, { source: {} });
        expect(forwarded()).toEqual([]);
    });

    it("THE DOOR'S REFUSAL GOES BACK WITH ITS OWN CODE AND WORDS, and nothing else of it; a failure that is not the door's own goes back as `failed`", async () => {
        await load();
        doorAnswers = async () => {
            throw new DoorError("not-kept", "the door's own words");
        };
        hand("6", "supervisor", PASSKEY_DOOR[1][1]);
        expect(await replyTo("6")).toEqual({ type: "vault-reply", id: "6", ok: false, code: "not-kept", message: "the door's own words" });
        doorAnswers = async () => {
            throw new Error("something else");
        };
        hand("7", "supervisor", PASSKEY_DOOR[1][1]);
        expect(await replyTo("7")).toEqual({ type: "vault-reply", id: "7", ok: false, code: "failed", message: "something else" });
    });

    it("what does not begin `pk/` is the worker's: it is told the request, who asked, and the accounts' epochs as the page reads them; the door is not looked for", async () => {
        jar.rewrite("__Host-VE-bob", "3");
        await load();
        const request = { op: "ks/sign", digest: "11", publicKey: "22" };
        hand("8", "host", request);
        expect(forwarded().map((t) => t.message)).toEqual([{ id: "8", service: "host", account: "bob", request, epochs: { bob: 3 } }]);
        expect(sought).toBe(0);
    });
});

describe("WHO AN APP IS ENTERED AS, AND THAT IT WAS LEFT (`ks/entered`, `ks/arrived`, `ks/left`): taken only for the app whose page is at the top, by the browser's own list of what is above the frame", () => {
    for (const op of ["ks/entered", "ks/arrived", "ks/left"]) {
        it(`${op} for THE APP AT THE TOP is the worker's; for ANOTHER app it is refused, and the worker is not told`, async () => {
            await load({ top: false, ancestors: [SUPERVISOR, NOTES] });
            hand("1", "host", { op, app: "notes" });
            expect(forwarded().map((t) => t.message.id)).toEqual(["1"]);
            hand("2", "host", { op, app: "home" });
            expect(said.map((s) => s.reply).filter((r) => r.id === "2")).toEqual([{ type: "vault-reply", id: "2", ok: false, code: "invalid-input", message: "not the app this frame is under" }]);
            expect(forwarded().map((t) => t.message.id)).toEqual(["1"]);
        });
    }

    it("WHERE THE BROWSER GIVES NO SUCH LIST the supervisor's word for the app is taken, as for every other request", async () => {
        await load({ top: false });
        hand("1", "host", { op: "ks/left", app: "home" });
        expect(forwarded().map((t) => t.message.id)).toEqual(["1"]);
    });
});

describe("THE PERSON SIGNED OUT OF THE DOCK as an account (`ks/left` for the dock, with the account): the account's epoch is raised BEFORE the worker is told, and for nothing else", () => {
    /** The secrets of two holds of what a passkey unlocked, as the vault keeps them among the host's cookies (enter/epoch.ts): made here as a script of the vault's writes one. */
    const HOLDS = { "__Host-VH-AAAAAAAAAAA": "a".repeat(43), "__Host-VH-BBBBBBBBBBB": "b".repeat(43) };
    /** The hold secrets in the jar now, by their cookies' names and values. */
    const holds = () => Object.fromEntries(jar.names().filter((name) => name.startsWith("__Host-VH-")).map((name) => [name, jar.value(name)]));
    const twoHolds = () => {
        for (const [name, value] of Object.entries(HOLDS)) jar.document().cookie = `${name}=${value}; Path=/; Secure; SameSite=Strict; Max-Age=660`;
        expect(holds()).toEqual(HOLDS);
    };

    it("the dock at the top: the worker is told with the raised number, so what it drops is judged by it too", async () => {
        jar.rewrite("__Host-VE-bob", "3");
        await load({ top: false, ancestors: [SUPERVISOR, HOME] });
        hand("1", "host", { op: "ks/left", app: "home", account: "bob" });
        expect(forwarded().map((t) => ({ epochs: t.message.epochs, cookies: t.cookies }))).toEqual([{ epochs: { bob: 4 }, cookies: "__Host-VE-bob=4" }]);
    });

    it("AND EVERYTHING A PASSKEY UNLOCKED BEFORE STOPS BEING HELD (gofractally/psibase#3451): every hold secret is out of the host's cookies BEFORE the worker is told", async () => {
        jar.rewrite("__Host-VE-bob", "3");
        twoHolds();
        await load({ top: false, ancestors: [SUPERVISOR, HOME] });
        hand("1", "host", { op: "ks/left", app: "home", account: "bob" });
        expect(forwarded().map((t) => t.cookies)).toEqual(["__Host-VE-bob=4"]);
    });

    it("A BROWSER THAT REFUSES A COOKIE'S WRITE WITH AN ERROR: the worker is told of the sign-out all the same, with the number as it stands, and its answer is posted to the supervisor", async () => {
        jar.rewrite("__Host-VE-bob", "3");
        await load({ top: false, ancestors: [SUPERVISOR, HOME] });
        jar.refuses = "throws";
        hand("1", "host", { op: "ks/left", app: "home", account: "bob" });
        expect(forwarded().map((t) => [t.message.id, t.message.epochs])).toEqual([["1", { bob: 3 }]]);
        // (The worker answers, as it does when it has dropped what it keeps for the account.)
        workerAnswers({ data: { id: "1", ok: true, value: {} } });
        expect(said.map((s) => s.reply).filter((r) => r.id === "1")).toEqual([{ type: "vault-reply", id: "1", ok: true, value: {} }]);
    });

    it("REFUSED FOR THE APP IT NAMES (the frame is under another app's page): nothing is raised, and what a passkey unlocked stays held", async () => {
        jar.rewrite("__Host-VE-bob", "3");
        twoHolds();
        await load({ top: false, ancestors: [SUPERVISOR, NOTES] });
        hand("1", "host", { op: "ks/left", app: "home", account: "bob" });
        expect(said.map((s) => s.reply.message)).toContain("not the app this frame is under");
        expect(jar.value("__Host-VE-bob")).toBe("3");
        expect(holds()).toEqual(HOLDS);
    });

    it("ANOTHER APP'S Log out that names an account, the dock's that names nobody, and any other request: the worker is told with the epoch as it was, and what a passkey unlocked stays held", async () => {
        jar.rewrite("__Host-VE-bob", "3");
        twoHolds();
        await load({ top: false, ancestors: [SUPERVISOR, NOTES] });
        hand("1", "host", { op: "ks/left", app: "notes", account: "bob" });
        await load({ top: false, ancestors: [SUPERVISOR, HOME] });
        hand("2", "host", { op: "ks/left", app: "home" });
        hand("3", "host", { op: "ks/held", app: "home", account: "bob" });
        expect(forwarded().map((t) => [t.message.id, t.message.epochs])).toEqual([
            ["1", { bob: 3 }],
            ["2", { bob: 3 }],
            ["3", { bob: 3 }],
        ]);
        expect(holds()).toEqual(HOLDS);
    });
});
