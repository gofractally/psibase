// @vitest-environment node
// THE MESSAGE DOOR OF THE VAULT'S FRAME (frame.ts), RUN: who is answered, which requests the frame's page answers
// itself, which it refuses, what it does before its worker is told, and that no request is left without an answer
// where the worker fails or the passkey operations do not load.
//
// frame.ts is the page's own script: loading it makes the worker and takes up the window's messages. Here it is loaded
// with stand-ins for what a browser gives a frame (its window and the windows above it, where it is, the cookies, a
// worker that records what it is told), and messages are handed to the listener it registered, as a browser hands them.
// What the passkey door itself does with a request is held where that door is run (passkey/*.test.ts); here it is a
// stand-in that records what reached it. So is what the dock's sign-out as an account takes away from this place
// (keystore.ts `leftDockHere`; what signs the account out is held in sign-out-locks.test.ts): a stand-in that records
// who it was asked for. THE LAST CASES run the operations' own script (passkey/ops-entry.ts): over a store that keeps
// a key, and over stores that keep grants; and, at the file's end, for a key file's keep that fails with the longest
// sentence it has.
//
// THE OPERATIONS' SCRIPT, where a case has the page load it, is a stand-in at each address the page may ask for it by
// (`SCRIPT`, `again`): what it does is the case's own.
//
// THE COOKIES are the jar of browser.testkit.ts, which takes a cookie out where a script asks it to and can be made to
// refuse a write: the dock's sign-out removes cookies (the hold secrets, enter/epoch.ts) and writes one.
//
// THE NODE, as the frame's page reaches it, is a stand-in that notes each request with what stood at that moment
// (`nodeAsked`) AND ANSWERS NONE: the page waits for no answer of the node's, so every case here ends without one.
// (The cases that run the operations' own script put a node of their own in its place. So does the one case that has
// the vault's own door, answer.ts, answer as the worker: its node keeps what is in transit and ends it when asked to.)
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { type Fails, type Jar, type Stored, fakeIndexedDB, fakeJar, rowsOf } from "./browser.testkit";
import { type PrivateKey, publicSpki } from "./keystore-codec";
import { type Field, KS_FIELDS } from "./keystore-wire";
import { exportedKeyPem } from "./passkey/account-keys";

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
/** The accounts the frame's page had signed out of this place by the passkey operations' script (`leftDockHere`). */
let signedOut: string[];
/** How that ends, in this test. */
let signsOut: (account: string) => Promise<void>;
/** The cookies of the vault's host. */
let jar: Jar;
/**
 * What the frame's page asked of the node, each request with what stood as it was made: whether the browser was asked
 * to let it outlive the page (`keepalive`), the host's cookies, how many requests the worker had been told of, and
 * who the page had signed out of this place itself.
 */
let nodeAsked: { asked: string; outlives: boolean; cookies: string; toldWorker: number; signedOut: string[] }[];
/** The one request the dock's sign-out as an account makes of the node: to end the host's session, which ends what is in transit at the host (transit.ts `endInTransit`). */
const ENDS_SESSION = "POST /common/end-session";
/** The passkey operations' script by its plain address, as the frame's page asks for it first (frame.ts `PASSKEY_OPS`). */
const SCRIPT = "/passkey-ops.js";
/** And by the address the page asks by once `notLoaded` requests for the script did not load it (frame.ts `opsAddress`). */
const again = (notLoaded: number) => `${SCRIPT}?again=${notLoaded}`;
/** Every address of the script a case here puts a stand-in at. */
const SCRIPT_ADDRESSES = [SCRIPT, again(1), again(2)];
/** The frame's worker answers: what it says is handed to the frame's page as the browser hands it. */
let workerAnswers: (event: { data: Record<string, unknown> }) => void;
/** The frame's worker fails: what the browser says of it is handed to the frame's page as the browser hands it. */
let workerFails: (event: Record<string, unknown>) => void;
/** How often the frame's page ended its worker (`terminate`). */
let workerEnded: number;
let parent: { postMessage: (...handed: unknown[]) => void };
/** Everything `postMessage` of the window above was handed, each time: the message, the origin, and whatever else. */
let posted: unknown[][];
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

/**
 * THE PASSKEY OPERATIONS' STAND-IN IS LEFT WHERE THE FRAME'S PAGE FINDS IT, as their script leaves the operations
 * there once it has loaded (passkey/ops-entry.ts): before the page is loaded for most cases here, and by a script's
 * stand-in for a case that has the page load it.
 */
const leaveOps = () => {
    const ops = {
        PasskeyError: DoorError,
        passkeyOp: (request: unknown) => {
            door.push(request);
            return doorAnswers(request);
        },
        leftDockHere: (account: string) => {
            signedOut.push(account);
            return signsOut(account);
        },
    };
    Object.defineProperty(globalThis, "vaultPasskeyOps", {
        configurable: true,
        get: () => {
            sought += 1;
            return ops;
        },
    });
};

beforeEach(() => {
    said = [];
    told = [];
    door = [];
    onReply = undefined;
    doorAnswers = async (request) => ({ answered: (request as { op: string }).op });
    signedOut = [];
    signsOut = async () => undefined;
    workerEnded = 0;
    jar = fakeJar();
    posted = [];
    parent = {
        postMessage: (...handed) => {
            // (As a browser: what cannot be copied to another window is refused, and nothing of it is posted.)
            structuredClone(handed[0]);
            posted.push(handed);
            const [reply, to] = handed as [Reply, string];
            said.push({ reply, to });
            onReply?.(reply);
        },
    };
    const document = jar.document();
    vi.stubGlobal("document", document);
    nodeAsked = [];
    vi.stubGlobal("fetch", (url: string, init: RequestInit = {}) => {
        nodeAsked.push({ asked: `${init.method ?? "GET"} ${url}`, outlives: init.keepalive === true, cookies: document.cookie, toldWorker: forwarded().length, signedOut: [...signedOut] });
        return new Promise<Response>(() => undefined);
    });
    vi.stubGlobal(
        "Worker",
        class {
            // (What the frame's page takes the worker's answers with: kept, so that a test can have the worker answer.)
            set onmessage(taken: (event: { data: Record<string, unknown> }) => void) {
                workerAnswers = taken;
            }
            // (And what it takes the worker's failure with.)
            set onerror(taken: (event: Record<string, unknown>) => void) {
                workerFails = taken;
            }
            postMessage(message: Record<string, unknown>) {
                told.push({ message, cookies: document.cookie });
            }
            terminate() {
                workerEnded += 1;
            }
        },
    );
    // (What frame.ts loads by its address when the passkey door is first asked: passkey/ops-entry.ts.)
    sought = 0;
    leaveOps();
});
afterEach(() => {
    delete (globalThis as { vaultPasskeyOps?: unknown }).vaultPasskeyOps;
    for (const address of SCRIPT_ADDRESSES) vi.doUnmock(address);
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
        const request = { op: "ks/sign", digest: new Uint8Array(32).fill(0x11), publicKey: new Uint8Array(56).fill(0x22) };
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
        const request = { op: "ks/sign", digest: new Uint8Array(32).fill(0x11), publicKey: new Uint8Array(56).fill(0x22) };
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

describe("THE PERSON SIGNED OUT OF THE DOCK as an account (`ks/left` for the dock, with the account): the node is asked and the account's epoch is raised BEFORE the worker is told, and for nothing else", () => {
    /** The secrets of two holds of what a passkey unlocked, as the vault keeps them among the host's cookies (enter/epoch.ts): made here as a script of the vault's writes one. */
    const HOLDS = { "__Host-VH-AAAAAAAAAAA": "a".repeat(43), "__Host-VH-BBBBBBBBBBB": "b".repeat(43) };
    /** The hold secrets in the jar now, by their cookies' names and values. */
    const holds = () => Object.fromEntries(jar.names().filter((name) => name.startsWith("__Host-VH-")).map((name) => [name, jar.value(name)]));
    const twoHolds = () => {
        for (const [name, value] of Object.entries(HOLDS)) jar.document().cookie = `${name}=${value}; Path=/; Secure; SameSite=Strict; Max-Age=660`;
        expect(holds()).toEqual(HOLDS);
    };

    // (Bob's epoch is 3 in these: an odd number, as a raise leaves it. The raise after it leaves the next odd one, 5:
    // enter/epoch.ts `raiseEpoch`.)
    it("the dock at the top: the worker is told with the raised number, so what it drops is judged by it too", async () => {
        jar.rewrite("__Host-VE-bob", "3");
        await load({ top: false, ancestors: [SUPERVISOR, HOME] });
        hand("1", "host", { op: "ks/left", app: "home", account: "bob" });
        expect(forwarded().map((t) => ({ epochs: t.message.epochs, cookies: t.cookies }))).toEqual([{ epochs: { bob: 5 }, cookies: "__Host-VE-bob=5" }]);
    });

    it("AND EVERYTHING A PASSKEY UNLOCKED BEFORE STOPS BEING HELD (gofractally/psibase#3451): every hold secret is out of the host's cookies BEFORE the worker is told", async () => {
        jar.rewrite("__Host-VE-bob", "3");
        twoHolds();
        await load({ top: false, ancestors: [SUPERVISOR, HOME] });
        hand("1", "host", { op: "ks/left", app: "home", account: "bob" });
        expect(forwarded().map((t) => t.cookies)).toEqual(["__Host-VE-bob=5"]);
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

    it("IN ANOTHER SERVICE'S NAME THAN `host`, WITH A WORKER THAT ANSWERS: the dock's Log out that names an account is handed to the worker with the epoch as it was, and once the worker has answered, the account's epoch reads as it did before and what a passkey unlocked stays held", async () => {
        jar.rewrite("__Host-VE-bob", "3");
        twoHolds();
        await load({ top: false, ancestors: [SUPERVISOR, HOME] });
        hand("1", "notes", { op: "ks/left", app: "home", account: "bob" });
        workerAnswers({ data: { id: "1", ok: false, code: "invalid-input", message: "what the worker said" } });
        expect({ handed: forwarded().map((t) => [t.message.id, t.message.service, t.message.epochs]), epoch: jar.value("__Host-VE-bob"), holds: holds() }).toEqual({ handed: [["1", "notes", { bob: 3 }]], epoch: "3", holds: HOLDS });
    });

    it("AND THE NODE IS ASKED TO END WHAT IS IN TRANSIT AT THIS HOST (transit.ts `endInTransit`; gofractally/psibase#3641), BY THE PAGE, ONCE, AS THE REQUEST COMES: while the account's epoch is as it was and the worker has been told nothing, in a request made to outlive the page. The worker is told in the same turn, the node having answered nothing", async () => {
        jar.rewrite("__Host-VE-bob", "3");
        await load({ top: false, ancestors: [SUPERVISOR, HOME] });
        hand("1", "host", { op: "ks/left", app: "home", account: "bob" });
        expect({ nodeAsked, handed: forwarded().map((t) => t.message.id) }).toEqual({
            nodeAsked: [{ asked: ENDS_SESSION, outlives: true, cookies: "__Host-VE-bob=3", toldWorker: 0, signedOut: [] }],
            handed: ["1"],
        });
    });

    it("THE NODE IS ASKED FOR NOTHING ELSE: the dock's Log out that is refused for the app it names, another app's Log out that names an account, the dock's that names nobody, the dock's in another service's name than `host`, another request, and the dock's Log out as an account from another origin, from a window that is not the one directly above, and with an account that is no account's name each leave it unasked", async () => {
        /** How many requests the node had been asked in all, once each of these was handed in. */
        const after: Record<string, number> = {};
        await load({ top: false, ancestors: [SUPERVISOR, NOTES] });
        hand("1", "host", { op: "ks/left", app: "home", account: "bob" });
        after.refusedForItsApp = nodeAsked.length;
        hand("2", "host", { op: "ks/left", app: "notes", account: "bob" });
        after.anotherApps = nodeAsked.length;
        await load({ top: false, ancestors: [SUPERVISOR, HOME] });
        hand("3", "host", { op: "ks/left", app: "home" });
        after.namesNobody = nodeAsked.length;
        hand("4", "notes", { op: "ks/left", app: "home", account: "bob" });
        after.inAnotherServicesName = nodeAsked.length;
        hand("5", "host", { op: "ks/held", app: "home", account: "bob" });
        after.anotherRequest = nodeAsked.length;
        hand("6", "host", { op: "ks/left", app: "home", account: "bob" }, { origin: NOTES });
        after.fromAnotherOrigin = nodeAsked.length;
        hand("7", "host", { op: "ks/left", app: "home", account: "bob" }, { source: {} });
        after.fromAWindowNotDirectlyAbove = nodeAsked.length;
        hand("8", "host", { op: "ks/left", app: "home", account: "Not An Account" });
        after.asNoAccountsName = nodeAsked.length;
        expect(after).toEqual({
            refusedForItsApp: 0,
            anotherApps: 0,
            namesNobody: 0,
            inAnotherServicesName: 0,
            anotherRequest: 0,
            fromAnotherOrigin: 0,
            fromAWindowNotDirectlyAbove: 0,
            asNoAccountsName: 0,
        });
    });

    it("THE WORKER'S ROAD, WITH THE VAULT'S OWN DOOR AS THE WORKER AND A NODE THAT KEEPS WHAT IS IN TRANSIT: the account's signed sign-in that waits for one app is handed to that app's arriving frame (`ks/arrived`) before the sign-out. As the sign-out comes THE PAGE has the node end what is in transit at this host; THE DOOR, handed what the page told its worker, answers the sign-out and ASKS THE NODE NOTHING (it is asked once in all); that answer goes to the supervisor; and the key store then answers another app's arriving frame that nothing waits, with nothing left in transit, of whatever kind. WHAT THE STORE KEEPS IS NOT IN THIS CASE: it runs over a store that holds nothing and hands the door the epochs unlooked at, so no grant, key or vault is seen to go here (sign-out-locks.test.ts holds that part, from the door on)", async () => {
        vi.stubGlobal("indexedDB", fakeIndexedDB(new Map()));
        /** An account's signed sign-in for an app, as the vault's page leaves it with the node: the account, a dot, and the text (made up here). */
        const LOGIN = "dGhlIHNpZ24taW4";
        /** What the node keeps in transit for this host, by slot (transit.ts): taken once, and all of it ended where the node ends the host's session. */
        const transit = new Map([
            ["login/shop", `bob.${LOGIN}`],
            ["login/notes", `bob.${LOGIN}`],
            ["keys/notes", "c2VhbGVk"],
        ]);
        /** Everything that was asked of the node, in order. */
        const asked: string[] = [];
        vi.stubGlobal("fetch", async (url: string, init: RequestInit = {}) => {
            asked.push(`${init.method ?? "GET"} ${url}`);
            if (url === "/common/chainid") return new Response(JSON.stringify(bytesToHex(new Uint8Array(32).fill(7))));
            if (url === "/common/end-session" && init.method === "POST") {
                transit.clear();
                return new Response("");
            }
            const slot = init.method === "POST" ? /^\/common\/transit\/(.+)\/take$/.exec(url)?.[1] : undefined;
            const waiting = slot === undefined ? undefined : transit.get(slot);
            if (slot === undefined || waiting === undefined) return new Response("", { status: 404 });
            transit.delete(slot);
            return new Response(waiting);
        });
        jar.rewrite("__Host-VE-bob", "3");
        await load({ top: false, ancestors: [SUPERVISOR, HOME] });
        const { answer } = await import("./answer");
        /** What the key store answers the arriving frame of `app` (`ks/arrived`). */
        const arrived = (app: string) => answer("host", "host", { op: "ks/arrived", app } as never, {});
        expect(await arrived("shop"), "before the sign-out").toEqual({ account: "bob", login: LOGIN });
        asked.length = 0;
        hand("1", "host", { op: "ks/left", app: "home", account: "bob" });
        // (THE WORKER'S PART, as worker.ts has it: the door is handed what the page told its worker, and what it
        // answers is handed to the page as the worker's answer.)
        const [{ message }] = forwarded();
        const value = await answer(String(message.service), String(message.account), message.request as never, message.epochs as never);
        workerAnswers({ data: { id: "1", ok: true, value } });
        const askedBySignOut = [...asked];
        expect({ replies: said.map((s) => s.reply).filter((r) => r.id === "1"), askedBySignOut, arrived: await arrived("notes"), inTransit: [...transit.keys()] }).toEqual({
            replies: [{ type: "vault-reply", id: "1", ok: true, value: { dropped: 0, forgot: "bob" } }],
            askedBySignOut: [ENDS_SESSION],
            arrived: {},
            inTransit: [],
        });
    });
});

// A BROWSER THAT COPIES A TYPED ARRAY TO ANOTHER WINDOW COPIES THE WHOLE BUFFER THE ARRAY IS A WINDOW ONTO. An answer
// cut out of a larger buffer would hand Supervisor's origin everything else that buffer holds. So the frame's page
// posts no such array: at its one post the whole message is walked (keystore-wire.ts `forPost`).
describe("WHAT THE FRAME POSTS TO SUPERVISOR'S WINDOW: every typed array in it has a buffer of its own, of exactly its size, and no transfer list is passed", () => {
    /** What stands here for a secret that lies beside an answer in one buffer. */
    const SECRET = [0x5e, 0xc2, 0xe7, 0x5e, 0xc2, 0xe7, 0x5e, 0xc2];
    const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
    /** `length` bytes of `fill`, in an array of their own. */
    const alone = (length: number, fill: number) => new Uint8Array(length).fill(fill);
    /** The same bytes as an array that is a window onto a larger buffer, the secret before them and after. */
    const cutOut = (length: number, fill: number) => {
        const whole = new Uint8Array(SECRET.length + length + SECRET.length);
        whole.set(SECRET, 0);
        whole.fill(fill, SECRET.length, SECRET.length + length);
        whole.set(SECRET, SECRET.length + length);
        return whole.subarray(SECRET.length, SECRET.length + length);
    };
    /** An answer with every member the table names for it, each of its bytes made by `bytes` (a list: of two). */
    const answerBy = (fields: Record<string, Field>, bytes: (length: number, fill: number) => Uint8Array) => {
        let n = 0;
        const make = (field: Field): unknown =>
            field.is === "bytes" ? bytes(field.lengths?.[0] ?? 40, ++n) : field.is === "list" ? [make(field.of), make(field.of)] : field.is === "members" ? Object.fromEntries(Object.entries(field.of).map(([name, of]) => [name, make(of)])) : 7n;
        return Object.fromEntries(Object.entries(fields).map(([name, field]) => [name, make(field)]));
    };
    /** Every typed array in `value`, at any depth. */
    const arraysIn = (value: unknown): Uint8Array[] => {
        if (ArrayBuffer.isView(value)) return [value as Uint8Array];
        if (value === null || typeof value !== "object") return [];
        return (Array.isArray(value) ? value : Object.values(value)).flatMap(arraysIn);
    };
    /** What is wrong with what was posted last: nothing, where each of its `count` arrays has a buffer of its own that holds none of the secret, and the post was handed the message and the origin and nothing else. */
    const wrongWithTheLastPost = (count: number): string[] => {
        const handed = posted[posted.length - 1];
        const arrays = arraysIn(handed[0]);
        const wrong: string[] = [];
        if (arrays.length !== count) wrong.push(`${arrays.length} arrays were posted, not ${count}`);
        arrays.forEach((array, at) => {
            if (array.byteOffset !== 0 || array.buffer.byteLength !== array.byteLength) wrong.push(`array ${at} of ${array.byteLength} bytes is a window onto a buffer of ${array.buffer.byteLength}`);
            if (hex(new Uint8Array(array.buffer)).includes(hex(Uint8Array.from(SECRET)))) wrong.push(`the buffer of array ${at} holds what lay beside it`);
        });
        if (handed.length !== 2) wrong.push(`the post was handed ${handed.length} things: more than the message and the origin`);
        if (handed[1] !== SUPERVISOR) wrong.push("posted to another origin");
        return wrong;
    };
    const ANSWERS = Object.entries(KS_FIELDS as Record<string, { answer?: Record<string, Field> }>).flatMap(([op, fields]) => (fields.answer ? [[op, fields.answer] as const] : []));

    it.each(ANSWERS)("%s: the worker's answer with each of its bytes cut out of a larger buffer leaves with the same bytes, and nothing of the rest of those buffers", async (_op, fields) => {
        await load();
        workerAnswers({ data: { id: "1", ok: true, value: answerBy(fields, cutOut) } });
        const expected = answerBy(fields, alone);
        expect(said.map((s) => s.reply).filter((r) => r.id === "1")).toEqual([{ type: "vault-reply", id: "1", ok: true, value: expected }]);
        expect(arraysIn(expected).length).toBeGreaterThan(0);
        expect(wrongWithTheLastPost(arraysIn(expected).length)).toEqual([]);
    });

    it("the operations whose answers the case above runs over are these, by name: the ones the table says answer bytes", () => {
        expect(ANSWERS.map(([op]) => op).sort()).toEqual(["ks/account-keys", "ks/app-decap", "ks/app-pub", "ks/app-public", "ks/app-sign", "ks/app-xpub", "ks/child-public", "ks/key-answer", "ks/key-answer-open", "ks/key-ask", "ks/made-keys", "ks/open", "ks/roots", "ks/seal", "ks/sealed-run", "ks/sign"]);
    });

    it("A MEMBER NO TABLE NAMES, at any depth and of any kind of typed array (an answer of an operation not written yet, what a refusal carries): it leaves the same way", async () => {
        await load();
        const words = new Uint16Array(cutOut(6, 0).buffer, SECRET.length, 3);
        workerAnswers({ data: { id: "1", ok: true, value: { madeUp: { nested: [{ deeper: cutOut(12, 3) }, [cutOut(5, 4)]] }, words } } });
        expect(said.map((s) => s.reply).filter((r) => r.id === "1")).toEqual([{ type: "vault-reply", id: "1", ok: true, value: { madeUp: { nested: [{ deeper: alone(12, 3) }, [alone(5, 4)]] }, words: new Uint16Array(3) } }]);
        expect(wrongWithTheLastPost(3)).toEqual([]);
        workerAnswers({ data: { id: "2", ok: false, code: "invalid-input", message: "refused", detail: { index: 1, beside: [cutOut(7, 5)] } } });
        expect(said.map((s) => s.reply).filter((r) => r.id === "2")).toEqual([{ type: "vault-reply", id: "2", ok: false, code: "invalid-input", message: "refused", detail: { index: 1, beside: [alone(7, 5)] } }]);
        expect(wrongWithTheLastPost(1)).toEqual([]);
    });

    it("WHAT THE PASSKEY DOOR ANSWERS in the frame's own page leaves by the same post", async () => {
        await load();
        doorAnswers = async () => ({ credentialId: cutOut(16, 6), more: [{ userId: cutOut(8, 7) }] });
        hand("1", "supervisor", PASSKEY_DOOR[0][1]);
        expect(await replyTo("1")).toEqual({ type: "vault-reply", id: "1", ok: true, value: { credentialId: alone(16, 6), more: [{ userId: alone(8, 7) }] } });
        expect(wrongWithTheLastPost(2)).toEqual([]);
    });

    const NOT_AN_ARRAY: [string, () => unknown][] = [
        ["an ArrayBuffer", () => cutOut(4, 1).buffer],
        ["a DataView", () => new DataView(cutOut(4, 1).buffer, SECRET.length, 4)],
        ["a SharedArrayBuffer", () => new SharedArrayBuffer(4)],
    ];
    it.each(NOT_AN_ARRAY)("%s ANYWHERE IN A MESSAGE: nothing of the message is posted, and the one who asked is told so in words", async (what, make) => {
        await load();
        const before = posted.length;
        workerAnswers({ data: { id: "1", ok: true, value: { signature: alone(64, 1), later: [{ bytes: make() }] } } });
        expect(posted.slice(before)).toEqual([
            [{ type: "vault-reply", id: "1", ok: false, code: "failed", message: `the message.value.later[0].bytes is ${what}: bytes are posted as a Uint8Array of their own size, and nothing was posted` }, SUPERVISOR],
        ]);
        // (A message that names no request: there is nobody to tell, and nothing is posted.)
        workerAnswers({ data: { ok: true, value: make() } as never });
        expect(posted.length).toBe(before + 1);
    });

    // (The walk looks into objects and lists and lets every plain value through; a function and a symbol are plain
    // to it, and no browser copies either to another window: there the post itself is what refuses.)
    const NOT_COPIED: [string, () => unknown][] = [
        ["a function", () => () => "what a function holds"],
        ["a symbol", () => Symbol("what a symbol is named")],
    ];
    const NOT_COPIED_WORDS = "the message cannot be copied to another window, and nothing was posted";
    it.each(NOT_COPIED)("%s ANYWHERE IN THE WORKER'S ANSWER, which a browser refuses to copy: the one who asked is answered `failed` by the request's id, in words that repeat nothing of the message", async (_what, make) => {
        await load();
        const before = posted.length;
        workerAnswers({ data: { id: "1", ok: true, value: { signature: alone(64, 1), later: [{ made: make() }] } } });
        expect(posted.slice(before)).toEqual([[{ type: "vault-reply", id: "1", ok: false, code: "failed", message: NOT_COPIED_WORDS }, SUPERVISOR]]);
    });

    it.each(NOT_COPIED)("%s IN WHAT THE PASSKEY DOOR ANSWERS in the frame's own page: answered `failed` the same, by the same post", async (_what, make) => {
        await load();
        doorAnswers = async () => ({ made: make() });
        hand("2", "supervisor", PASSKEY_DOOR[0][1]);
        // (The stand-in door answers at once: after one turn of the loop the frame has posted, or will not.)
        await new Promise((turn) => setImmediate(turn));
        expect(said.map((s) => s.reply).filter((r) => r.id === "2")).toEqual([{ type: "vault-reply", id: "2", ok: false, code: "failed", message: NOT_COPIED_WORDS }]);
    });

    it.each(NOT_COPIED)("%s IN A MESSAGE THAT NAMES NO REQUEST: there is nobody to tell; nothing is thrown at the one who handed it in, and nothing is posted", async (_what, make) => {
        await load();
        const before = posted.length;
        expect(() => workerAnswers({ data: { ok: true, value: make() } as never })).not.toThrow();
        expect(posted.length).toBe(before);
    });
});

describe("NO REQUEST IS LEFT WITHOUT AN ANSWER where the worker fails or the passkey operations do not load: each is answered `failed`, by its id, in fixed words", () => {
    const WORKER_FAILED = "the vault's worker failed and answers nothing: load the page again";
    const OPS_FAILED = "the vault's passkey operations did not load, and nothing was done: load the page again";
    const failed = (id: string, message: string): Reply => ({ type: "vault-reply", id, ok: false, code: "failed", message });
    /** Every reply to one of the requests `ids`, in the order they were said. */
    const repliesTo = (...ids: string[]) => said.map((s) => s.reply).filter((r) => ids.includes(String(r.id)));
    /** What a browser tells the frame's page of a worker that failed: it may quote what was thrown, and name a file. */
    const FAILURE = { message: "Uncaught Error: what was thrown in the worker", filename: "https://vault.net.test/assets/worker.js" };
    const sign = { op: "ks/sign", digest: new Uint8Array(32).fill(0x11), publicKey: new Uint8Array(56).fill(0x22) };

    it("THE WORKER FAILS while it holds two requests: each is answered at that moment, to the supervisor's origin, in words that repeat nothing of a request or of what the browser said", async () => {
        await load();
        hand("1", "host", sign);
        hand("2", "host", { op: "ks/held", app: "home" });
        workerFails(FAILURE);
        expect(said.filter((s) => s.reply.id === "1" || s.reply.id === "2")).toEqual([
            { reply: failed("1", WORKER_FAILED), to: SUPERVISOR },
            { reply: failed("2", WORKER_FAILED), to: SUPERVISOR },
        ]);
    });

    it("a request the worker answered before it failed has that answer and no other", async () => {
        await load();
        hand("1", "host", sign);
        hand("2", "host", sign);
        workerAnswers({ data: { id: "1", ok: true, value: {} } });
        workerFails(FAILURE);
        expect(repliesTo("1", "2")).toEqual([{ type: "vault-reply", id: "1", ok: true, value: {} }, failed("2", WORKER_FAILED)]);
    });

    it("a request that comes after the worker failed is answered at once, and the worker is not handed it", async () => {
        await load();
        workerFails(FAILURE);
        hand("3", "host", sign);
        expect({ replies: repliesTo("3"), handed: forwarded().map((t) => t.message.id) }).toEqual({ replies: [failed("3", WORKER_FAILED)], handed: [] });
    });

    it("what the worker says after it failed is not passed on: the request has one answer", async () => {
        await load();
        hand("1", "host", sign);
        workerFails(FAILURE);
        workerAnswers({ data: { id: "1", ok: true, value: {} } });
        expect(repliesTo("1")).toEqual([failed("1", WORKER_FAILED)]);
    });

    it("THE WORKER THAT FAILED IS ENDED, AND THE WALLED FRAME OF A SEALED MODULE LEAVES THE PAGE at that moment; and where the worker still asks for such a frame afterwards, none is made", async () => {
        /** The frames in the page, as the page's script puts them there and has them leave. */
        const inPage: unknown[] = [];
        Object.assign(document, {
            createElement: () => {
                const made = { setAttribute: () => undefined, addEventListener: () => undefined, remove: () => void inPage.splice(inPage.indexOf(made), 1) };
                return made;
            },
            body: { append: (made: unknown) => void inPage.push(made) },
        });
        await load();
        workerAnswers({ data: { runner: "make", port: {} } });
        expect({ frames: inPage.length, ended: workerEnded }, "before the failure").toEqual({ frames: 1, ended: 0 });
        workerFails(FAILURE);
        expect({ frames: inPage.length, ended: workerEnded }).toEqual({ frames: 0, ended: 1 });
        workerAnswers({ data: { runner: "make", port: {} } });
        expect(inPage.length).toBe(0);
    });

    it("WHAT BEGINS `pk/` IS THE PAGE'S OWN: with the worker failed, the passkey door is asked and its answer goes back", async () => {
        await load();
        workerFails(FAILURE);
        hand("1", "supervisor", PASSKEY_DOOR[0][1]);
        expect(await replyTo("1")).toEqual({ type: "vault-reply", id: "1", ok: true, value: { answered: "pk/keeps-account-key" } });
    });

    /** What the passkey operations' script does as the frame's page loads it by its address, where it leaves no operations. */
    const NOT_LOADING: [string, () => Record<string, unknown>][] = [
        [
            "the script does not load",
            () => {
                throw new Error("what the browser said of the script");
            },
        ],
        ["the script loads and leaves no operations", () => ({})],
    ];
    /**
     * THE ADDRESSES THE SCRIPT'S STAND-INS WERE ASKED BY, in order (`loadWithout`): the plain one, and the two the
     * page asks by after one request and after two did not load the script. NOT EVERY REQUEST OF THE FRAME'S PAGE FOR
     * THE SCRIPT IS IN THIS LIST: the test runner hands a stand-in to one request at a time, and a second one made
     * for the same address while the first is open is answered without the stand-in being asked, or is not answered
     * by it at all; and a stand-in that loaded is kept and not asked a second time, as a browser keeps a script that
     * loaded. So that the page made no second request while one was open is not read from this list alone: it is
     * read from whose failure a sign-out that waited warns of (the case of the load that is open and does not load,
     * below).
     */
    let scriptAsked: string[] = [];
    /**
     * The frame's page, loaded where the passkey operations are not there yet and their script is `script`, which is
     * handed the address it was asked by (and may take its time to load). THAT THE PAGE LOOKS FOR THE OPERATIONS IS
     * COUNTED HERE TOO (`sought`), while there are none to find. `under`: what the browser lists above the frame,
     * nearest first, the window above being the page at the top where it lists that one alone; none, and the window
     * above is the page at the top, where it is not given.
     */
    const loadWithout = async (script: (address: string) => Record<string, unknown> | Promise<Record<string, unknown>>, under?: readonly string[]) => {
        Object.defineProperty(globalThis, "vaultPasskeyOps", {
            configurable: true,
            get: () => {
                sought += 1;
                return undefined;
            },
        });
        scriptAsked = [];
        for (const address of SCRIPT_ADDRESSES)
            vi.doMock(address, () => {
                scriptAsked.push(address);
                return script(address);
            });
        await load(under ? { top: under.length === 1, ancestors: [...under] } : {});
    };
    /** How often the frame's page looked for the passkey operations in the page while `run` ran. */
    const looksIn = (run: () => void): number => {
        const before = sought;
        run();
        return sought - before;
    };

    it.each(NOT_LOADING)("THE PASSKEY OPERATIONS, %s: the two requests that wait for them are each answered, in words that repeat nothing of a request or of what the browser said", async (_what, script) => {
        await loadWithout(script);
        hand("1", "supervisor", PASSKEY_DOOR[0][1]);
        hand("2", "supervisor", PASSKEY_DOOR[1][1]);
        await vi.waitFor(() => expect(repliesTo("1", "2")).toEqual([failed("1", OPS_FAILED), failed("2", OPS_FAILED)]));
    });

    it.each(NOT_LOADING)("THE PASSKEY OPERATIONS, %s: a request that comes after one that was answered so is answered the same", async (_what, script) => {
        await loadWithout(script);
        hand("1", "supervisor", PASSKEY_DOOR[0][1]);
        await vi.waitFor(() => {
            if (!repliesTo("1").length) throw new Error("the first request is not answered yet");
        });
        hand("2", "supervisor", PASSKEY_DOOR[2][1]);
        await vi.waitFor(() => expect(repliesTo("2")).toEqual([failed("2", OPS_FAILED)]));
    });

    it("THE PASSKEY OPERATIONS' SCRIPT DOES NOT LOAD BY ITS PLAIN ADDRESS AND LOADS BY ANOTHER: the request that waited for it is answered that they did not load, and the one that comes after ASKS BY THE OTHER ADDRESS and is answered by the door", async () => {
        await loadWithout((address) => {
            if (address === SCRIPT) throw new Error("what the browser said of the script");
            leaveOps();
            return {};
        });
        hand("1", "supervisor", PASSKEY_DOOR[0][1]);
        await vi.waitFor(() => expect(repliesTo("1")).toEqual([failed("1", OPS_FAILED)]));
        hand("2", "supervisor", PASSKEY_DOOR[0][1]);
        expect({ reply: await replyTo("2"), scriptAsked }).toEqual({ reply: { type: "vault-reply", id: "2", ok: true, value: { answered: "pk/keeps-account-key" } }, scriptAsked: [SCRIPT, again(1)] });
    });

    it.each([
        ["under the dock's page", [SUPERVISOR, HOME]],
        ["where the browser gives no list of what is above the frame", undefined],
    ])("THE WORKER FAILS WITH THE SCRIPT NOT IN THE PAGE, %s, where the dock's sign-out can come: the script is asked for at the failure, by its plain address", async (_where, under) => {
        await loadWithout(async () => ({}), under);
        workerFails(FAILURE);
        await vi.waitFor(() => expect(scriptAsked).toEqual([SCRIPT]));
    });

    it.each([
        ["under another app's page", [SUPERVISOR, NOTES]],
        ["under Supervisor's own page at the top", [SUPERVISOR]],
    ])("THE WORKER FAILS WITH THE SCRIPT NOT IN THE PAGE, %s, where no sign-out of the dock's comes: THE OPERATIONS ARE NOT LOOKED FOR AT THE FAILURE, which is where a request for their script begins", async (_where, under) => {
        await loadWithout(async () => ({}), under);
        expect(looksIn(() => workerFails(FAILURE))).toBe(0);
    });

    it("UNDER SUPERVISOR'S OWN PAGE AT THE TOP, THE WORKER FAILED AND THE SCRIPT NOT IN THE PAGE: a request that begins `pk/` asks for the script as it comes, and is answered by the door", async () => {
        await loadWithout(async () => {
            leaveOps();
            return {};
        }, [SUPERVISOR]);
        workerFails(FAILURE);
        hand("1", "supervisor", PASSKEY_DOOR[0][1]);
        expect({ reply: await replyTo("1"), scriptAsked }).toEqual({ reply: { type: "vault-reply", id: "1", ok: true, value: { answered: "pk/keeps-account-key" } }, scriptAsked: [SCRIPT] });
    });

    describe("THE DOCK'S SIGN-OUT AS AN ACCOUNT, WITH THE WORKER FAILED: the frame's page signs the account out of this place itself, by the passkey operations' script (keystore.ts `leftDockHere`), and the request is answered `failed` in the worker's words: ONCE THAT HAS ENDED where the script is in the page already, and AT ONCE where it is not", () => {
        const LEFT = { op: "ks/left", app: "home", account: "bob" };
        /** What the page warns of where the script did not load (nothing went) and where a part of the taking away failed (the rest went): the one sentence is true of both. */
        const NOT_ALL_TAKEN_AWAY = "vault: bob was signed out of the dock with the worker failed, and not all that this sign-out takes away here was taken away:";

        it("THE SCRIPT IS IN THE PAGE ALREADY: the account's epoch is raised and the page has the account signed out; NO ANSWER IS POSTED WHILE THAT RUNS, and the worker is handed nothing; once it has ended the request is answered `failed` in the worker's words, once, and nothing is warned of", async () => {
            const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
            jar.rewrite("__Host-VE-bob", "3");
            await load({ top: false, ancestors: [SUPERVISOR, HOME] });
            workerFails(FAILURE);
            let ends: () => void = () => undefined;
            signsOut = () => new Promise<void>((done) => (ends = done));
            hand("1", "host", LEFT);
            await vi.waitFor(() => expect(signedOut).toEqual(["bob"]));
            expect({ epoch: jar.value("__Host-VE-bob"), replies: repliesTo("1"), handed: forwarded().map((t) => t.message.id) }).toEqual({ epoch: "5", replies: [], handed: [] });
            ends();
            await vi.waitFor(() => expect(repliesTo("1")).toEqual([failed("1", WORKER_FAILED)]));
            expect(warned.mock.calls).toEqual([]);
        });

        it("THE SCRIPT IS IN THE PAGE ALREADY, AND THE SIGNING OUT FAILS (the store's own failure): the request is answered the same, in the same words, which repeat nothing of the failure; that not all was taken away IS WARNED OF ONCE, by the account's name, in the words the page has where the script does not load, with the failure beside them, and no later than the answer", async () => {
            const thrown = new Error("what the store said");
            /** What was warned of, each with the replies to the request as they stood at that moment. */
            const warnedAt: unknown[][] = [];
            vi.spyOn(console, "warn").mockImplementation((...said: unknown[]) => void warnedAt.push([...said, repliesTo("1").length]));
            await load({ top: false, ancestors: [SUPERVISOR, HOME] });
            workerFails(FAILURE);
            signsOut = async () => {
                throw thrown;
            };
            hand("1", "host", LEFT);
            await vi.waitFor(() => expect(repliesTo("1")).toEqual([failed("1", WORKER_FAILED)]));
            expect(warnedAt).toEqual([[NOT_ALL_TAKEN_AWAY, thrown, 0]]);
        });

        it("THE SCRIPT IS NOT IN THE PAGE YET, AND ITS LOAD, BEGUN AS THE WORKER FAILED, IS STILL OPEN: THE REQUEST IS ANSWERED AT ONCE, while nobody is signed out here yet; the account's epoch is raised by then. ONCE THAT LOAD HAS ENDED the page has the account signed out, and the request still has its one answer", async () => {
            jar.rewrite("__Host-VE-bob", "3");
            let loads: () => void = () => undefined;
            const open = new Promise<void>((done) => (loads = done));
            await loadWithout(async () => {
                await open;
                leaveOps();
                return {};
            });
            workerFails(FAILURE);
            hand("1", "host", LEFT);
            expect({ epoch: jar.value("__Host-VE-bob"), replies: repliesTo("1"), signedOut, handed: forwarded().map((t) => t.message.id) }).toEqual({ epoch: "5", replies: [failed("1", WORKER_FAILED)], signedOut: [], handed: [] });
            loads();
            await vi.waitFor(() => expect(signedOut).toEqual(["bob"]));
            expect(repliesTo("1")).toEqual([failed("1", WORKER_FAILED)]);
        });

        it("THE SCRIPT IS NOT IN THE PAGE YET, ITS LOAD, BEGUN AS THE WORKER FAILED, IS STILL OPEN, AND IT DOES NOT LOAD, where a second request for the script would load it: the sign-out that came meanwhile FOLLOWS THAT ONE LOAD and asks for no other. What is warned of, once, is that load's own failure; the script's stand-in was asked once, and nobody is signed out here", async () => {
            const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
            const SAID = "what the browser said of the first request for the script";
            /** Whether `e` is what the stand-in threw at the first request, or was caused by it. */
            const ofFirst = (e: unknown): boolean => e instanceof Error && (e.message === SAID || ofFirst(e.cause));
            await loadWithout(() => {
                if (scriptAsked.length === 1) throw new Error(SAID);
                leaveOps();
                return {};
            });
            workerFails(FAILURE);
            hand("1", "host", LEFT);
            await vi.waitFor(() => expect({ scriptAsked, signedOut, warned: warned.mock.calls.map((call) => [call[0], ofFirst(call[1])]) }).toEqual({ scriptAsked: [SCRIPT], signedOut: [], warned: [[NOT_ALL_TAKEN_AWAY, true]] }));
        });

        it("THE SIGN-OUT WAS HANDED TO THE WORKER BEFORE IT FAILED, AND THE SCRIPT IS NOT IN THE PAGE: the sign-out is answered at the failure, at once, while the script's load is open and nobody is signed out here yet. ONCE THE LOAD HAS ENDED the page has the account signed out, and the sign-out still has its one answer", async () => {
            let loads: () => void = () => undefined;
            const open = new Promise<void>((done) => (loads = done));
            await loadWithout(async () => {
                await open;
                leaveOps();
                return {};
            }, [SUPERVISOR, HOME]);
            hand("1", "host", LEFT);
            workerFails(FAILURE);
            expect({ handed: forwarded().map((t) => t.message.id), replies: repliesTo("1"), signedOut }).toEqual({ handed: ["1"], replies: [failed("1", WORKER_FAILED)], signedOut: [] });
            loads();
            await vi.waitFor(() => expect(signedOut).toEqual(["bob"]));
            expect(repliesTo("1")).toEqual([failed("1", WORKER_FAILED)]);
        });

        it("THE WORKER FAILS WITH THE SCRIPT NOT IN THE PAGE, and no sign-out waits: the script is asked for at the failure. A sign-out that comes ONCE IT HAS LOADED is taken away first, with no answer while that runs, and is answered once that has ended", async () => {
            let loaded = false;
            await loadWithout(async () => {
                leaveOps();
                loaded = true;
                return {};
            }, [SUPERVISOR, HOME]);
            workerFails(FAILURE);
            await vi.waitFor(() => expect({ scriptAsked, loaded }).toEqual({ scriptAsked: [SCRIPT], loaded: true }));
            let ends: () => void = () => undefined;
            signsOut = () => new Promise<void>((done) => (ends = done));
            hand("1", "host", LEFT);
            await vi.waitFor(() => expect(signedOut).toEqual(["bob"]));
            expect(repliesTo("1")).toEqual([]);
            ends();
            await vi.waitFor(() => expect(repliesTo("1")).toEqual([failed("1", WORKER_FAILED)]));
        });

        /** The script is asked for at the worker's failure, no sign-out waiting, and that load has ended: its end reaches the page some turns after the script was asked for. */
        const firstLoadEnded = async () => {
            workerFails(FAILURE);
            await vi.waitFor(() => expect(scriptAsked).toEqual([SCRIPT]));
            await new Promise((turn) => setImmediate(turn));
        };

        it("THE WORKER FAILS AND THE SCRIPT DOES NOT LOAD, and no sign-out waits: nothing is warned of and nothing is thrown at nobody. A sign-out that comes after that load has ended is answered at once, THE SCRIPT IS ASKED FOR AGAIN, BY ANOTHER ADDRESS, and that it did not load by that one either is warned of once, by the account's name", async () => {
            const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
            await loadWithout(() => {
                throw new Error("what the browser said of the script");
            }, [SUPERVISOR, HOME]);
            await firstLoadEnded();
            expect(warned.mock.calls).toEqual([]);
            hand("1", "host", LEFT);
            expect(repliesTo("1")).toEqual([failed("1", WORKER_FAILED)]);
            await vi.waitFor(() => expect({ scriptAsked, warned: warned.mock.calls.map((call) => call[0]) }).toEqual({ scriptAsked: [SCRIPT, again(1)], warned: [NOT_ALL_TAKEN_AWAY] }));
        });

        it("THE SCRIPT DOES NOT LOAD BY ITS PLAIN ADDRESS AND LOADS BY ANOTHER: the sign-out that comes after the failed load asks by the other address, and the page has the account signed out; nothing is warned of. A SCRIPT THAT LOADED IS NOT ASKED FOR AGAIN: the next sign-out finds the operations in the page", async () => {
            const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
            await loadWithout((address) => {
                if (address === SCRIPT) throw new Error("what the browser said of the script");
                leaveOps();
                return {};
            }, [SUPERVISOR, HOME]);
            await firstLoadEnded();
            hand("1", "host", LEFT);
            await vi.waitFor(() => expect(signedOut).toEqual(["bob"]));
            hand("2", "host", LEFT);
            await vi.waitFor(() => expect(repliesTo("2")).toEqual([failed("2", WORKER_FAILED)]));
            expect({ scriptAsked, signedOut, warned: warned.mock.calls }).toEqual({ scriptAsked: [SCRIPT, again(1)], signedOut: ["bob", "bob"], warned: [] });
        });

        it("TWO REQUESTS DID NOT LOAD THE SCRIPT: the third asks by the address that counts both, and not by one that failed before", async () => {
            const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
            await loadWithout((address) => {
                if (address !== again(2)) throw new Error("what the browser said of the script");
                leaveOps();
                return {};
            }, [SUPERVISOR, HOME]);
            await firstLoadEnded();
            hand("1", "host", LEFT);
            await vi.waitFor(() => expect(warned.mock.calls.map((call) => call[0])).toEqual([NOT_ALL_TAKEN_AWAY]));
            hand("2", "host", LEFT);
            await vi.waitFor(() => expect(signedOut).toEqual(["bob"]));
            expect(scriptAsked).toEqual([SCRIPT, again(1), again(2)]);
        });

        it("THE SCRIPT LOADS AND LEAVES NO OPERATIONS: the sign-out that comes after asks by the plain address again, where the script that loaded is kept, AND BY NO OTHER: a script that loaded is not loaded a second time", async () => {
            const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
            await loadWithout(() => ({}), [SUPERVISOR, HOME]);
            await firstLoadEnded();
            hand("1", "host", LEFT);
            await vi.waitFor(() => expect(warned.mock.calls.map((call) => call[0])).toEqual([NOT_ALL_TAKEN_AWAY]));
            expect({ scriptAsked, signedOut }).toEqual({ scriptAsked: [SCRIPT], signedOut: [] });
        });

        it.each(NOT_LOADING)("THE SCRIPT IS NOT IN THE PAGE YET, AND %s: the request is answered at once, in the same words; that not all was taken away is warned of once, by the account's name, and thrown at nobody", async (_what, script) => {
            const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
            await loadWithout(script);
            workerFails(FAILURE);
            hand("1", "host", LEFT);
            expect(repliesTo("1")).toEqual([failed("1", WORKER_FAILED)]);
            await vi.waitFor(() => expect(warned.mock.calls.map((call) => call[0])).toEqual([NOT_ALL_TAKEN_AWAY]));
            expect(repliesTo("1")).toEqual([failed("1", WORKER_FAILED)]);
        });

        it("FOR NO OTHER REQUEST: another app's Log out that names an account, the dock's that names nobody and a request to sign are each answered at once, and the passkey operations are not looked for as any of them comes", async () => {
            await load({ top: false, ancestors: [SUPERVISOR, NOTES] });
            workerFails(FAILURE);
            const underNotes = looksIn(() => hand("1", "host", { op: "ks/left", app: "notes", account: "bob" }));
            await load({ top: false, ancestors: [SUPERVISOR, HOME] });
            workerFails(FAILURE);
            const underDock = looksIn(() => {
                hand("2", "host", { op: "ks/left", app: "home" });
                hand("3", "host", sign);
            });
            expect({ replies: repliesTo("1", "2", "3"), looks: [underNotes, underDock] }).toEqual({ replies: [failed("1", WORKER_FAILED), failed("2", WORKER_FAILED), failed("3", WORKER_FAILED)], looks: [0, 0] });
        });

        it("WHILE THE WORKER ANSWERS, the dock's sign-out is the worker's alone: it is handed the request, and the passkey operations are not looked for", async () => {
            await load({ top: false, ancestors: [SUPERVISOR, HOME] });
            hand("1", "host", LEFT);
            expect({ handed: forwarded().map((t) => t.message.id), sought }).toEqual({ handed: ["1"], sought: 0 });
        });

        it("THE SIGN-OUT WAS HANDED TO THE WORKER BEFORE IT FAILED, a request to sign with it: at the failure the request to sign is answered, and THE PAGE HAS THE ACCOUNT SIGNED OUT ITSELF, with no answer to the sign-out while that runs; once it has ended the sign-out is answered `failed` in the worker's words, once", async () => {
            await load({ top: false, ancestors: [SUPERVISOR, HOME] });
            let ends: () => void = () => undefined;
            signsOut = () => new Promise<void>((done) => (ends = done));
            hand("1", "host", LEFT);
            hand("2", "host", sign);
            expect({ handed: forwarded().map((t) => t.message.id), signedOut }, "before the failure").toEqual({ handed: ["1", "2"], signedOut: [] });
            workerFails(FAILURE);
            await vi.waitFor(() => expect(signedOut).toEqual(["bob"]));
            expect(repliesTo("1", "2")).toEqual([failed("2", WORKER_FAILED)]);
            ends();
            await vi.waitFor(() => expect(repliesTo("1")).toEqual([failed("1", WORKER_FAILED)]));
        });

        it("THE NODE IS ASKED BY THE PAGE AS THE REQUEST COMES, THE SCRIPT IN THE PAGE ALREADY: once, while the account's epoch is as it was and before the page has the account signed out. The sign-out is answered once that has ended, the node having answered nothing", async () => {
            jar.rewrite("__Host-VE-bob", "3");
            await load({ top: false, ancestors: [SUPERVISOR, HOME] });
            workerFails(FAILURE);
            hand("1", "host", LEFT);
            await vi.waitFor(() => expect(repliesTo("1")).toEqual([failed("1", WORKER_FAILED)]));
            expect({ nodeAsked, signedOut }).toEqual({ nodeAsked: [{ asked: ENDS_SESSION, outlives: true, cookies: "__Host-VE-bob=3", toldWorker: 0, signedOut: [] }], signedOut: ["bob"] });
        });

        it("THE NODE IS ASKED ALL THE SAME WHERE THE SCRIPT IS NOT IN THE PAGE AND DOES NOT LOAD: once, as the request comes; nobody is signed out here, and that is warned of once", async () => {
            const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
            await loadWithout(() => {
                throw new Error("what the browser said of the script");
            }, [SUPERVISOR, HOME]);
            workerFails(FAILURE);
            hand("1", "host", LEFT);
            const askedAtOnce = nodeAsked.map((n) => n.asked);
            await vi.waitFor(() => expect(warned.mock.calls.map((call) => call[0])).toEqual([NOT_ALL_TAKEN_AWAY]));
            expect({ askedAtOnce, asked: nodeAsked.map((n) => n.asked), signedOut }).toEqual({ askedAtOnce: [ENDS_SESSION], asked: [ENDS_SESSION], signedOut: [] });
        });

        it("THE SIGN-OUT WAS HANDED TO THE WORKER BEFORE IT FAILED: the node was asked as the request came, before the worker was told, AND IS NOT ASKED AGAIN as the page takes the sign-out's road itself", async () => {
            await load({ top: false, ancestors: [SUPERVISOR, HOME] });
            hand("1", "host", LEFT);
            workerFails(FAILURE);
            await vi.waitFor(() => expect(repliesTo("1")).toEqual([failed("1", WORKER_FAILED)]));
            expect({ nodeAsked: nodeAsked.map((n) => [n.asked, n.toldWorker]), signedOut }).toEqual({ nodeAsked: [[ENDS_SESSION, 0]], signedOut: ["bob"] });
        });

        it("IN ANOTHER SERVICE'S NAME THAN `host` it is no sign-out to the page: with the worker failed it is answered at once as any request is, the passkey operations are not looked for as it comes, nobody is signed out, and the account's epoch is as it was", async () => {
            jar.rewrite("__Host-VE-bob", "3");
            await load({ top: false, ancestors: [SUPERVISOR, HOME] });
            workerFails(FAILURE);
            const looks = looksIn(() => hand("1", "notes", LEFT));
            expect({ replies: repliesTo("1"), looks, signedOut, epoch: jar.value("__Host-VE-bob") }).toEqual({ replies: [failed("1", WORKER_FAILED)], looks: 0, signedOut: [], epoch: "3" });
        });

        const CHAIN = new Uint8Array(32).fill(7);
        /**
         * THE OPERATIONS' OWN SCRIPT is what the page loads by its address, over the storage `kept`: it leaves the
         * operations where the page finds them. What the dock's sign-out takes away is the script's own; whether it has
         * ended, whole, is what this answers. `at`: the one address the script loads by (its plain one where none is
         * given); asked for by another, it does not load.
         */
        const ownScriptOver = (kept: Stored, fails?: Fails, at: string = SCRIPT): (() => boolean) => {
            vi.stubGlobal("indexedDB", fakeIndexedDB(kept, fails));
            vi.stubGlobal("fetch", async () => new Response(JSON.stringify(bytesToHex(CHAIN))));
            delete (globalThis as { vaultPasskeyOps?: unknown }).vaultPasskeyOps;
            let ended = false;
            scriptAsked = [];
            for (const address of SCRIPT_ADDRESSES)
                vi.doMock(address, async () => {
                    scriptAsked.push(address);
                    if (address !== at) throw new Error("what the browser said of the script");
                    await import("./passkey/ops-entry");
                    const left = (globalThis as unknown as { vaultPasskeyOps: { leftDockHere: (account: string) => Promise<number> } }).vaultPasskeyOps;
                    const own = left.leftDockHere;
                    left.leftDockHere = (account) => own(account).finally(() => void (ended = true));
                    return {};
                });
            return () => ended;
        };

        it("WITH THE OPERATIONS' OWN SCRIPT, which the page loads for this sign-out, over a store that keeps the account's signing key: the request is answered at once, and once the script has run the key's record is in the store no longer, and the key store answers a request to sign with that key as it does where no key is kept", async () => {
            const kept: Stored = new Map();
            const ended = ownScriptOver(kept);
            jar.rewrite("__Host-VE-bob", "3");
            await load({ top: false, ancestors: [SUPERVISOR, HOME] });
            const [keystore, store, { answer }] = [await import("./keystore"), await import("./store"), await import("./answer")];
            // (The vault's own storage, which this frame is handed: the vault's page left its mark in it. place.ts.)
            await store.putRecord({ id: "own-page", at: 1 });
            const key: PrivateKey = { curve: "k1", secret: new Uint8Array(32).fill(5) };
            await keystore.keepAccountKey("bob", key, 3);
            const keys = () => [...rowsOf(kept, "psibase-vault", "vaults").keys()].filter((id) => id.startsWith("key:")).length;
            /** How the key store answers a request to sign with the key: "signed", or the code it refuses with. */
            const signs = () =>
                answer("host", "host", { op: "ks/sign", digest: new Uint8Array(32).fill(0x11), publicKey: publicSpki(key) } as never, {}).then(
                    () => "signed",
                    (e: { code?: unknown }) => String(e.code),
                );
            expect({ keys: keys(), signs: await signs() }, "before the sign-out").toEqual({ keys: 1, signs: "signed" });
            workerFails(FAILURE);
            hand("1", "host", LEFT);
            expect({ replies: repliesTo("1"), keys: keys(), ended: ended() }).toEqual({ replies: [failed("1", WORKER_FAILED)], keys: 1, ended: false });
            await vi.waitFor(() => expect(ended()).toBe(true));
            expect({ replies: repliesTo("1"), keys: keys(), signs: await signs() }).toEqual({ replies: [failed("1", WORKER_FAILED)], keys: 0, signs: "no-key" });
        });

        it("WITH THE OPERATIONS' OWN SCRIPT, WHICH DID NOT LOAD BY ITS PLAIN ADDRESS AS THE WORKER FAILED, over a store that keeps the account's signing key: the sign-out that comes after is answered at once and ASKS FOR THE SCRIPT BY ANOTHER ADDRESS, by which it loads; once it has run the key's record is in the store no longer, and the key store answers a request to sign with that key as it does where no key is kept", async () => {
            const kept: Stored = new Map();
            const ended = ownScriptOver(kept, undefined, again(1));
            jar.rewrite("__Host-VE-bob", "3");
            await load({ top: false, ancestors: [SUPERVISOR, HOME] });
            const [keystore, store, { answer }] = [await import("./keystore"), await import("./store"), await import("./answer")];
            // (The vault's own storage, as in the case above.)
            await store.putRecord({ id: "own-page", at: 1 });
            const key: PrivateKey = { curve: "k1", secret: new Uint8Array(32).fill(5) };
            await keystore.keepAccountKey("bob", key, 3);
            const keys = () => [...rowsOf(kept, "psibase-vault", "vaults").keys()].filter((id) => id.startsWith("key:")).length;
            const signs = () =>
                answer("host", "host", { op: "ks/sign", digest: new Uint8Array(32).fill(0x11), publicKey: publicSpki(key) } as never, {}).then(
                    () => "signed",
                    (e: { code?: unknown }) => String(e.code),
                );
            await firstLoadEnded();
            expect({ keys: keys(), signs: await signs() }, "the script did not load: before the sign-out").toEqual({ keys: 1, signs: "signed" });
            hand("1", "host", LEFT);
            expect(repliesTo("1")).toEqual([failed("1", WORKER_FAILED)]);
            await vi.waitFor(() => expect(ended()).toBe(true));
            expect({ scriptAsked, replies: repliesTo("1"), keys: keys(), signs: await signs() }).toEqual({ scriptAsked: [SCRIPT, again(1)], replies: [failed("1", WORKER_FAILED)], keys: 0, signs: "no-key" });
        });

        /** The dock's grant of `account` is kept in this place; `secret`: it carries a vault secret (made up here). */
        const granted = async (account: string, secret: boolean) =>
            (await import("./enter/kept")).keepGrant({
                chainId: CHAIN,
                account,
                app: "home",
                epoch: 3,
                time: 1_800_000_000,
                partitionSecret: new Uint8Array(32).fill(1),
                signingKey: { curve: "k1", secret: new Uint8Array(32).fill(5) },
                serviceSecret: new Uint8Array(32).fill(2),
                settingsKey: new Uint8Array(32).fill(3),
                ...(secret ? { portable: new Uint8Array(32).fill(4) } : {}),
                imported: {},
                erasable: {},
            });
        /** The accounts whose grants are kept in `kept`. */
        const grantsIn = (kept: Stored) =>
            [...rowsOf(kept, "psibase-vault", "vaults").keys()]
                .filter((id) => id.startsWith("grant:"))
                .map((id) => id.slice(id.lastIndexOf(":") + 1))
                .sort();

        it("WITH THE OPERATIONS' OWN SCRIPT, in a frame whose storage is kept apart and keeps the dock's grants of three accounts: once the script has run, the grant of the account that signed out is in the store no longer, AND NEITHER IS ANOTHER ACCOUNT'S GRANT THAT CARRIES A VAULT SECRET; another account's grant that carries none stays", async () => {
            const kept: Stored = new Map();
            const ended = ownScriptOver(kept);
            await load({ top: false, ancestors: [SUPERVISOR, HOME] });
            await granted("bob", true);
            await granted("carol", true);
            await granted("dave", false);
            expect(grantsIn(kept), "before the sign-out").toEqual(["bob", "carol", "dave"]);
            workerFails(FAILURE);
            hand("1", "host", LEFT);
            await vi.waitFor(() => expect(ended()).toBe(true));
            expect({ replies: repliesTo("1"), grants: grantsIn(kept) }).toEqual({ replies: [failed("1", WORKER_FAILED)], grants: ["dave"] });
        });

        it("WITH THE OPERATIONS' OWN SCRIPT, in such a frame, AND THE STORE FAILS WHERE THE ACCOUNT'S OWN GRANT IS TAKEN OUT: another account's grant that carries a vault secret is in the store no longer all the same, and that not all was taken away is warned of once, in the words the page has where the script does not load", async () => {
            const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
            const kept: Stored = new Map();
            const ended = ownScriptOver(kept, (op, key) => (op === "delete" && key.endsWith(":bob") ? new Error("what the store said") : undefined));
            await load({ top: false, ancestors: [SUPERVISOR, HOME] });
            // (Bob's own carries no vault secret here: it is taken out by his sign-out alone, and that is where the store fails.)
            await granted("bob", false);
            await granted("carol", true);
            workerFails(FAILURE);
            hand("1", "host", LEFT);
            await vi.waitFor(() => expect(ended()).toBe(true));
            await vi.waitFor(() => expect(warned.mock.calls.map((call) => call[0])).toEqual([NOT_ALL_TAKEN_AWAY]));
            expect({ replies: repliesTo("1"), grants: grantsIn(kept) }).toEqual({ replies: [failed("1", WORKER_FAILED)], grants: ["bob"] });
        });

        it("WITH THE OPERATIONS' OWN SCRIPT, and the account's signed sign-in waits with the node for an app: THE PAGE has the node end what is in transit at this host, THE SCRIPT ASKS THE NODE NOTHING MORE (it is asked once in all), and the key store then answers that app's arriving frame (`ks/arrived`) that nothing waits", async () => {
            const kept: Stored = new Map();
            const ended = ownScriptOver(kept);
            /** What the node keeps in transit for this host, by slot (transit.ts): taken once, and all of it ended where the node ends the host's session. */
            const transit = new Map([["login/notes", "bob.dGhlIHNpZ24taW4"]]);
            /** How often the node was asked to end the host's session. */
            let endsAsked = 0;
            vi.stubGlobal("fetch", async (url: string, init: RequestInit = {}) => {
                if (url === "/common/chainid") return new Response(JSON.stringify(bytesToHex(CHAIN)));
                if (url === "/common/end-session" && init.method === "POST") {
                    endsAsked += 1;
                    transit.clear();
                    return new Response("");
                }
                const slot = init.method === "POST" ? /^\/common\/transit\/(.+)\/take$/.exec(url)?.[1] : undefined;
                const waiting = slot === undefined ? undefined : transit.get(slot);
                if (slot === undefined || waiting === undefined) return new Response("", { status: 404 });
                transit.delete(slot);
                return new Response(waiting);
            });
            await load({ top: false, ancestors: [SUPERVISOR, HOME] });
            const { answer } = await import("./answer");
            workerFails(FAILURE);
            hand("1", "host", LEFT);
            await vi.waitFor(() => expect(ended()).toBe(true));
            expect({ replies: repliesTo("1"), endsAsked, arrived: await answer("host", "host", { op: "ks/arrived", app: "notes" } as never, {}) }).toEqual({ replies: [failed("1", WORKER_FAILED)], endsAsked: 1, arrived: {} });
        });
    });
});

describe("WHAT A KEY FILE'S KEEP SAYS WHERE IT FAILS GOES BACK TO THE SUPERVISOR'S PAGE WHOLE (`pk/keep-brought`), the operations' own script in the page", () => {
    /** The longest name an account can have: 24 characters (shared-ui account-form.ts `MAX_ACCOUNT_NAME_LENGTH`). */
    const LONGEST = "abcdefghijklmnopqrstuvwx";
    /** Where that account's epoch is kept (enter/epoch.ts). */
    const EPOCH = `__Host-VE-${LONGEST}`;
    /** The longest sentence the keep has (passkey/ops.ts), for that name. */
    const LONGEST_SAID = `This browser did not keep what the vault has to remember about ${LONGEST}, and it could not be read whether the key was taken out of this browser again: it may still be kept here. Try again.`;

    afterEach(() => void vi.doUnmock("./store"));

    it("THE LONGEST SENTENCE THE KEEP HAS, FOR THE LONGEST NAME AN ACCOUNT CAN HAVE, IS 204 CHARACTERS, AND EVERY ONE OF THEM IS IN THE REPLY THE FRAME'S PAGE POSTS. The account's epoch cannot be read right after the keep's write (its cookie went as the key's record was written); the store fails where that record is to be taken out again, and fails again where it is read after that", async () => {
        let removalFailed = false;
        // (The database: the cookie goes as the key's record is written, and the record's removal fails.)
        const fails: Fails = (op, id) => {
            if (!id.startsWith("key:")) return undefined;
            if (op === "put") return void jar.remove(EPOCH);
            removalFailed = true;
            return new Error("the store failed");
        };
        vi.stubGlobal("indexedDB", fakeIndexedDB(new Map(), fails));
        // (The store is the real one, over that database. One step of it fails: a key's record asked for once its removal failed.)
        vi.doMock("./store", async () => {
            const real = await vi.importActual<typeof import("./store")>("./store");
            const getRecord = async (id: string) => {
                if (removalFailed && id.startsWith("key:")) throw new Error("the store failed again");
                return real.getRecord(id);
            };
            return { ...real, getRecord };
        });
        // (The operations' own script is what the page loads by its address: it leaves the operations where the page finds them.)
        delete (globalThis as { vaultPasskeyOps?: unknown }).vaultPasskeyOps;
        vi.doMock(SCRIPT, async () => {
            await import("./passkey/ops-entry");
            return {};
        });
        // (The keep warns of both failures, by the account: held where the keep is run, unlock-apart.test.ts.)
        vi.spyOn(console, "warn").mockImplementation(() => undefined);
        await load();
        // (A signing key as a person holds it in a key file: made up here.)
        hand("1", "supervisor", { op: "pk/keep-brought", account: LONGEST, privateKey: exportedKeyPem(new Uint8Array(32).fill(5)) });
        const { ok, code, message } = await replyTo("1");
        expect({ ok, code, message, characters: message?.length }).toEqual({ ok: false, code: "failed", message: LONGEST_SAID, characters: 204 });
    });
});
