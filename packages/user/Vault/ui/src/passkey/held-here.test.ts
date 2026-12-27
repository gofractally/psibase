// @vitest-environment node
// A SIGN-UP FOR A NAME THIS BROWSER ALREADY HOLDS (page.ts `signUp`, `heldHere`), in the window an invitation's page
// opened for it. No passkey is made for such a name, and THE ROUND ENDS AS EVERY OTHER REFUSAL OF IT DOES
// (`endInvite`): the invitation's page is told why, once, before anything is asked of it, and this window goes; where
// the browser does not close it, it says to go back to the invitation. What can be done is the invitation's page to
// say.
//
// It ended otherwise: the invitation's page was told, and this window stayed, with a sentence of its own ("Log in with
// its passkey") and nothing to press, while the invitation's page said "Choose another name".
//
// THE PAGE ITSELF IS RUN: page.ts and its own modules, over a stand-in for the browser's database, a played document
// (an element for every id that is asked for), a played opener that answers what it is asked, and the node's answer
// for the chain's id.
import { bytesToHex, randomBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { accountNumber } from "../derive";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./account-keys";

const CHAIN = new Uint8Array(32).fill(7);
const INVITE = "https://invite.net.example";

type Rows = Map<string, unknown>;
/** The browser's database over `rows`, as far as the store uses it. */
const database = (rows: Rows) => {
    const request = <T>(tx: { oncomplete?: () => void }, result: T) => {
        const req = { result };
        queueMicrotask(() => tx.oncomplete?.());
        return req;
    };
    const db = {
        createObjectStore: () => undefined,
        close: () => undefined,
        transaction: () => {
            const tx: { oncomplete?: () => void; objectStore: () => unknown } = {
                objectStore: () => ({
                    get: (id: string) => request(tx, rows.get(id)),
                    put: (row: { id: string }) => (rows.set(row.id, row), request(tx, row.id)),
                    delete: (id: string) => (rows.delete(id), request(tx, undefined)),
                    getAllKeys: () => request(tx, [...rows.keys()]),
                }),
            };
            return tx;
        },
    };
    return {
        open: () => {
            const req: { result: typeof db; onsuccess?: () => void } = { result: db };
            queueMicrotask(() => req.onsuccess?.());
            return req;
        },
    };
};

/** What the page wrote into the element of an id. */
let elements: Map<string, { textContent: string; hidden: boolean; replaceChildren: () => void }>;
const text = (id: string) => elements.get(id)?.textContent ?? "";
/** What the opener was sent, in turn: the message, and the origin it was sent to. */
let posted: [unknown, string][];
/** How often this window was told to close. */
let closed: number;
let cookies: Map<string, string>;

beforeEach(() => {
    elements = new Map();
    posted = [];
    closed = 0;
    cookies = new Map();
    (globalThis as { indexedDB?: unknown }).indexedDB = database(new Map());
    let hears: ((event: unknown) => void) | undefined;
    // THE INVITATION'S PAGE, as far as this window meets it: what it is told it keeps, and what it is asked it answers,
    // from its own origin, with "that name is taken".
    const opener = {
        postMessage: (message: { n: number }, origin: string) => {
            posted.push([message, origin]);
            if (message.n > 0) queueMicrotask(() => hears?.({ origin: INVITE, source: opener, data: { invite: 1, n: message.n, created: false, code: "name-taken" } }));
        },
    };
    const window: Record<string, unknown> = {
        opener,
        addEventListener: (_: string, heard: (event: unknown) => void) => (hears = heard),
        close: () => (closed += 1),
        PublicKeyCredential: {},
    };
    window.top = window;
    vi.stubGlobal("window", window);
    vi.stubGlobal("navigator", { credentials: {} });
    vi.stubGlobal("location", {
        protocol: "https:",
        host: "vault.net.example",
        hostname: "vault.net.example",
        origin: "https://vault.net.example",
        search: `?${new URLSearchParams({ do: "invite", account: "alice", app: "profiles", path: "/", return: `${INVITE}/i/abc1234` })}`,
    });
    vi.stubGlobal("document", {
        title: "",
        getElementById: (id: string) => elements.get(id) ?? elements.set(id, { textContent: "", hidden: false, replaceChildren: () => undefined }).get(id),
        get cookie() {
            return [...cookies].map(([name, value]) => `${name}=${value}`).join("; ");
        },
        set cookie(written: string) {
            const [name, value] = written.split(";")[0].split("=");
            cookies.set(name.trim(), value);
        },
    });
    vi.stubGlobal("fetch", async (url: string) => (url === "/common/chainid" ? new Response(JSON.stringify(bytesToHex(CHAIN))) : new Response("", { status: 404 })));
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/** In this browser's own storage of the vault: `alice`'s vault, as her passkey opened it; `forNew`: as a sign-up that made no account left it. */
const vaultHere = async (forNew: boolean) => {
    const session = await import("../session");
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(0x2a));
    const n = accountNumber("alice");
    await session.openWith("alice", vaultWrapKey(CHAIN, root, n), new Uint8Array(16).fill(0x2a), false, forNew, false, vaultSecretOf(CHAIN, root, n));
};
/** And `alice`'s signing key, kept at her present epoch, with no vault of hers beside it. */
const keyHere = async () => {
    const { keepAccountKey } = await import("../keystore");
    const { presentEpoch } = await import("../enter/epoch");
    await keepAccountKey("alice", { curve: "k1", secret: randomBytes(32) }, presentEpoch("alice"));
};
/** The page is opened as the invitation's page opens it for `alice`, and runs until it says something. */
const opened = async () => {
    vi.resetModules();
    await import("./page");
    await vi.waitFor(() => expect(text("title").length).toBeGreaterThan(0), { timeout: 5000, interval: 5 });
};

const TOLD_HELD = [{ code: "held-here", invite: 1, n: 0, ask: "failed" }, INVITE];
const ASKED_STANDING = [{ name: "alice", invite: 1, n: 1, ask: "standing" }, INVITE];
const TOLD_TAKEN = [{ code: "name-taken", invite: 1, n: 0, ask: "failed" }, INVITE];

describe("a sign-up for a name THIS BROWSER ALREADY HOLDS ends as every refusal of the invitation's round does", () => {
    it("THE ACCOUNT'S VAULT IS HERE: the invitation's page is told `held-here`, once, and is asked nothing first; this window is closed; and where the browser leaves it open it says to go back to the invitation", async () => {
        await vaultHere(false);
        await opened();
        expect(posted).toEqual([TOLD_HELD]);
        expect(closed).toBe(1);
        expect([text("title"), text("lede")]).toEqual(["You can close this window", "Go back to the invitation."]);
    });

    it("NO VAULT OF THE ACCOUNT HERE, AND ITS SIGNING KEY IS: the same end", async () => {
        await keyHere();
        await opened();
        expect(posted).toEqual([TOLD_HELD]);
        expect(closed).toBe(1);
    });
});

describe("a name this browser does NOT hold: the round goes on, and the invitation's page is asked where the sign-up stands", () => {
    it("NOTHING OF THE ACCOUNT HERE: asked for that name, and what the invitation's page answers ends the round", async () => {
        await opened();
        expect(posted).toEqual([ASKED_STANDING, TOLD_TAKEN]);
    });

    it("A VAULT THAT A SIGN-UP LEFT HERE, which made no account, is not the account's: asked all the same", async () => {
        await vaultHere(true);
        await opened();
        expect(posted).toEqual([ASKED_STANDING, TOLD_TAKEN]);
    });
});
