// @vitest-environment node
// A SIGN-UP IN THE WINDOW AN INVITATION'S PAGE OPENED, RUN TO ITS END (page.ts `signUp`): what the window that opened
// this one is asked and told, and what this page asks of its own host, around the moment that window says the account
// was created.
//
// ONCE THE ACCOUNT EXISTS THIS PAGE ASKS THE OPENER NOTHING MORE AND MAKES NO TRANSACTION FOR THE ACCOUNT. It leaves
// the sealed keys and the sign-in for the app, tells the opener `done`, once, and sends the visitor to the app.
//
// It was otherwise: the page then asked the opener for two actions (`claim`), signed them as the new account's first
// transaction with the account's active key, with no question to the person, and handed the signed bytes back
// (`send`); and `done` was told before anything was left for the app. The opener played here still answers `claim`
// and `send` as an invitation's page would, so a page that asked either is seen to, at once.
//
// THE PAGE ITSELF IS RUN (as held-here.test.ts runs it): page.ts and its own modules, over a stand-in for the
// browser's database, a played document (an element for every id that is asked for), a played opener, a played
// passkey (it answers the one input it is asked with 32 bytes) and the node's answers to what the page asks of its
// own host.
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { encodeRequest, newRequestKey } from "../enter/transport";
import { FILE_HEADS, HOST_CHECKERS, fromHex, packCheckers } from "./new-form.testkit";

const CHAIN = new Uint8Array(32).fill(7);
const NETWORK = "net.example";
const INVITE = `https://invite.${NETWORK}`;
const APP = "notes";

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
let posted: [{ ask: string; n: number }, string][];
/**
 * EVERYTHING ANOTHER PARTY SAW OF THE PAGE, IN TURN: what it sent the opener (`opener <what>`), what it asked of its
 * own host (`<method> <path>`), that it asked for a passkey (`passkey asked`), that it closed its window (`closed`),
 * and where it sent the visitor (`go <address>`).
 */
let seen: string[];
let cookies: Map<string, string>;

/** What an invitation's page answers: the sign-up may go on; the account is created; and, were it asked, a claim of two actions and that it sent what it was handed. */
const ANSWERS: Record<string, object> = {
    standing: { created: false, code: "not-confirmed" },
    create: { created: true },
    claim: {
        actions: [
            { method: "accept", rawData: "0401000000" },
            { method: "transfer", rawData: "1a00" },
        ],
    },
    send: {},
};

beforeEach(async () => {
    elements = new Map();
    posted = [];
    seen = [];
    cookies = new Map();
    (globalThis as { indexedDB?: unknown }).indexedDB = database(new Map());
    let hears: ((event: unknown) => void) | undefined;
    const opener = {
        postMessage: (message: { ask: string; n: number }, origin: string) => {
            posted.push([message, origin]);
            seen.push(`opener ${message.ask}`);
            if (message.n > 0) queueMicrotask(() => hears?.({ origin: INVITE, source: opener, data: { ...(ANSWERS[message.ask] ?? {}), invite: 1, n: message.n } }));
        },
    };
    const window: Record<string, unknown> = {
        opener,
        addEventListener: (_: string, heard: (event: unknown) => void) => (hears = heard),
        close: () => seen.push("closed"),
        PublicKeyCredential: {},
    };
    window.top = window;
    vi.stubGlobal("window", window);
    // THE PASSKEY: made at once, and it answers the one input it is asked with 32 bytes.
    const passkey = {
        rawId: new Uint8Array(16).fill(9).buffer,
        response: {},
        getClientExtensionResults: () => ({ prf: { enabled: true, results: { first: new Uint8Array(32).fill(0x2a) } } }),
    };
    vi.stubGlobal("navigator", { credentials: { create: async () => (seen.push("passkey asked"), passkey) } });
    vi.stubGlobal("location", {
        protocol: "https:",
        host: `vault.${NETWORK}`,
        hostname: `vault.${NETWORK}`,
        origin: `https://vault.${NETWORK}`,
        search: `?${new URLSearchParams({ do: "invite", account: "alice", app: APP, path: "/", return: `${INVITE}/i/abc1234` })}`,
        replace: (address: string) => void seen.push(`go ${address}`),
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
    // THE NODE, as this page's own host: the chain's id and the network's name, the signing head (the first of
    // doc/consensus/vectors/signed-transaction.json), the list of the code that checks a key, and the slots (the
    // request the vault's frame under the app's page left for the app; whatever is put is kept).
    const request = encodeRequest({ ...(await newRequestKey()), shared: false });
    vi.stubGlobal("fetch", async (path: string, init?: { method?: string }) => {
        const asked = `${init?.method ?? "GET"} ${path}`;
        seen.push(asked);
        switch (asked) {
            case "GET /common/chainid":
                return new Response(JSON.stringify(bytesToHex(CHAIN)));
            case "GET /common/rootdomain":
                return new Response(JSON.stringify(NETWORK));
            case "GET /common/tapos/head":
                return new Response(fromHex(FILE_HEADS[0].packed) as BodyInit);
            case "GET /common/checkers":
                return new Response(packCheckers(HOST_CHECKERS) as BodyInit, { headers: { "Content-Type": "application/octet-stream" } });
            case `POST /common/transit/otk/${APP}/peek`:
            case `POST /common/transit/otk/${APP}/take`:
                return new Response(request);
            case "PUT /common/transit/chosen":
            case `PUT /common/transit/keys/${APP}`:
            case `PUT /common/transit/login/${APP}`:
            case "PUT /common/transit/login/supervisor":
                return new Response(null, { status: 204 });
        }
        return new Response("", { status: 404 });
    });
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/** The page is opened as an invitation's page opens it for `alice`, and runs until it sends the visitor on. */
const signedUp = async () => {
    vi.resetModules();
    await import("./page");
    await vi.waitFor(() => expect(seen.filter((s) => s.startsWith("go ")), `the page says "${text("title")}: ${text("lede")}" after ${JSON.stringify(seen)}`).toHaveLength(1), { timeout: 20_000, interval: 5 });
};

describe("a sign-up in the window an invitation's page opened, ONCE THAT PAGE SAID THE ACCOUNT WAS CREATED", () => {
    it("THE OPENER IS ASKED NOTHING MORE: it was asked where the sign-up stands, then told the keys; after `created` it is told `done`, once, and nothing else. Every message goes to the invitation's origin", { timeout: 30_000 }, async () => {
        await signedUp();
        expect(posted.map(([message, origin]) => [message.ask, message.n, origin])).toEqual([
            ["standing", 1, INVITE],
            ["create", 2, INVITE],
            ["done", 0, INVITE],
        ]);
    });

    it("NO TRANSACTION IS MADE FOR THE ACCOUNT: the chain's head and the list of the code that checks a key, which every signing of this page reads for itself, are read for the sign-in BEFORE the keys are told, and never after", { timeout: 30_000 }, async () => {
        await signedUp();
        expect(seen.filter((s) => s === "GET /common/tapos/head" || s === "GET /common/checkers" || s === "opener create")).toEqual([
            // (Before a passkey is made: can this network check the key at all.)
            "GET /common/checkers",
            // (The sign-in for the app.)
            "GET /common/tapos/head",
            "GET /common/checkers",
            "opener create",
        ]);
    });

    it("`done` IS TOLD ONCE THE SEALED KEYS AND THE SIGN-IN ARE LEFT FOR THE APP, and only then is the visitor sent there, as one who arrived with both", { timeout: 30_000 }, async () => {
        await signedUp();
        expect(seen.filter((s) => s === `PUT /common/transit/keys/${APP}` || s === `PUT /common/transit/login/${APP}` || s === "opener done" || s.startsWith("go "))).toEqual([
            `PUT /common/transit/keys/${APP}`,
            `PUT /common/transit/login/${APP}`,
            "opener done",
            `go https://${APP}.${NETWORK}/common/enter?path=%2F&arrived=1`,
        ]);
    });
});

// THE READER OF THE CHAIN'S HEAD IS A FILE OF ITS OWN (signing.ts `headReader`: the shared library's entry `./tapos`),
// asked for when this sign-up starts, at the early check. Here the file does not come: asking for it fails, as a
// browser's asking does where the file is not answered. Everything else answers as above: the invitation's page says
// the sign-up may go on, and the host's list can check the key.
describe("a sign-up in the window an invitation's page opened, WHERE THE READER OF THE CHAIN'S HEAD DID NOT COME", () => {
    const ENTRY = "@psibase/common-lib/tapos";
    afterEach(() => vi.doUnmock(ENTRY));

    it("NO PASSKEY IS ASKED FOR: the round ends at the early check. The invitation's page is told `no-answer`, once, and this window is closed", { timeout: 30_000 }, async () => {
        vi.doMock(ENTRY, () => {
            throw new TypeError("Failed to fetch dynamically imported module");
        });
        vi.resetModules();
        await import("./page");
        // (Until the round has gone one way or the other: the opener is told it failed, or a passkey is asked for.)
        await vi.waitFor(() => expect(seen.filter((s) => s === "opener failed" || s === "passkey asked")).not.toEqual([]), { timeout: 20_000, interval: 5 });
        expect(seen.filter((s) => s.startsWith("opener ") || s === "passkey asked" || s === "closed")).toEqual(["opener standing", "opener failed", "closed"]);
        expect(posted.at(-1)).toEqual([{ code: "no-answer", invite: 1, n: 0, ask: "failed" }, INVITE]);
    });
});
