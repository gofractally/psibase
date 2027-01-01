// @vitest-environment node
// A NAME SIGNED UP TWICE IN ONE BROWSER, AND THE FIRST SIGN-UP'S ACCOUNT CAME TO BE: the first passkey starts the vault
// again, and the keys its sign-up left for the app are the keys the vault makes from then on (page.ts `signUp`; ops.ts
// `pk/adopt`; ../session.ts `openWith`).
//
// A sign-up in the window an invitation's page opened makes the vault for its name with its passkey before the
// account exists, seals the keys for the app's pages from that vault, and waits for the invitation's page to say that
// the account was created. Where the name is signed up again in another window meanwhile, with another passkey, that
// sign-up starts the vault again: the record under the name is then the later passkey's, and carries the mark. The
// first window, told that its account was created, leaves its sealed keys for the app and marks nothing: the vault's
// count moved since its making.
//
// THE ACCOUNT'S PASSKEY IS THEN THE FIRST ONE (the chain names its keys), and it opens none of the wrappers of the
// vault that is kept here. Used at the sign-in, which found it to be the account's by the key, it starts the vault
// again. A vault's secret is the account's own passkey's, the same each time that passkey makes it: so the vault is
// again the one the first sign-up sealed the app's keys from.
//
// BOTH PAGES ARE RUN (as signup-road.test.ts runs one): page.ts and its own modules, twice, over one stand-in for the
// browser's database, a played document, a played opener that answers each window by itself, a played device (each
// passkey it makes answers the one input it is asked with 32 bytes of its own) and the node's answers to what the
// pages ask of their own host. The sign-in's request is put to the vault's door for it (ops.ts `passkeyOp`).
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver, fakeJar } from "../browser.testkit";
import { decodeGrant } from "../enter/grant";
import { type Request, encodeRequest, newRequestKey, openWith } from "../enter/transport";
import type { VaultRecord } from "../store";
import { FILE_HEADS, HOST_CHECKERS, fromHex, packCheckers } from "./new-form.testkit";

const CHAIN = new Uint8Array(32).fill(7);
const NETWORK = "net.example";
const INVITE = `https://invite.${NETWORK}`;
const APP = "notes";
const ID = `${bytesToHex(CHAIN)}:alice`;

/** A passkey the device makes: the number its id is made of, and the number its answer is made of. */
interface Device {
    id: number;
    answers: number;
}
/** The passkey of the first sign-up of the name, and the passkey of the later one. */
const FIRST: Device = { id: 0x09, answers: 0x2a };
const LATER: Device = { id: 0x08, answers: 0x2c };

/** Everything this browser keeps for the vault's origin. */
let rows: Map<string, unknown>;
/** The passkey the device makes when it is asked next. */
let device: Device;
/** The listeners of each window's page, in the order the windows were opened: where the listeners of each begin. */
let hearers: ((event: unknown) => void)[];
let opened: number[];
/** The opener: the invitation's page, which both windows were opened by. */
let opener: { postMessage: (message: { ask: string; n: number }, origin: string) => void };
/** Each question a window put to the invitation's page for its account to be created: the window, and the question's number. */
let creates: { window: number; n: number }[];
/** Where a window sent the visitor. */
let went: string[];
/** What was left with the node for the app's pages: the sealed keys, each as it was put. */
let left: string[];
/** The one-time key of the vault's frame under the app's page, and the request it left for the app. */
let frame: Awaited<ReturnType<typeof newRequestKey>>;
let request: Request;
/** What a window's page wrote into the element of an id (the last to write). */
let elements: Map<string, { textContent: string; hidden: boolean; replaceChildren: () => void }>;

// THE CHAIN'S WORD ON THE NAME while neither sign-up's account exists: it has no such account. (The pages' one reader
// of an account's record is stood in for: ../cli-login/chain-record.ts `readRecord`.)
vi.mock("../cli-login/chain-record", async (original) => ({ ...(await original<typeof import("../cli-login/chain-record")>()), readRecord: async () => undefined }));

/** The invitation's page answers the window `window` its question `n`. */
const answered = (window: number, n: number, body: object) => {
    for (const hears of hearers.slice(opened[window], opened[window + 1] ?? hearers.length)) hears({ origin: INVITE, source: opener, data: { ...body, invite: 1, n } });
};

beforeEach(async () => {
    rows = new Map();
    device = FIRST;
    hearers = [];
    opened = [];
    creates = [];
    went = [];
    left = [];
    elements = new Map();
    (globalThis as { indexedDB?: unknown }).indexedDB = fakeIndexedDBOver(rows);
    opener = {
        postMessage: (message) => {
            // (The window that asks is the one opened last: the one before it waits for its account by then.)
            const window = opened.length - 1;
            // WHERE THE SIGN-UP STANDS: it may go on (the invitation is open and the name is free), said at once.
            // THAT THE ACCOUNT IS CREATED is said when the test says it.
            if (message.ask === "standing") queueMicrotask(() => answered(window, message.n, { created: false, code: "not-confirmed" }));
            if (message.ask === "create") creates.push({ window, n: message.n });
        },
    };
    const window: Record<string, unknown> = {
        opener,
        addEventListener: (_: string, heard: (event: unknown) => void) => void hearers.push(heard),
        close: () => undefined,
        PublicKeyCredential: {},
    };
    window.top = window;
    vi.stubGlobal("window", window);
    vi.stubGlobal("navigator", {
        credentials: {
            create: async () => {
                const made = device;
                return {
                    rawId: new Uint8Array(16).fill(made.id).buffer,
                    response: {},
                    getClientExtensionResults: () => ({ prf: { enabled: true, results: { first: new Uint8Array(32).fill(made.answers) } } }),
                };
            },
        },
    });
    vi.stubGlobal("location", {
        protocol: "https:",
        host: `vault.${NETWORK}`,
        hostname: `vault.${NETWORK}`,
        origin: `https://vault.${NETWORK}`,
        search: `?${new URLSearchParams({ do: "invite", account: "alice", app: APP, path: "/", return: `${INVITE}/i/abc1234` })}`,
        replace: (address: string) => void went.push(address),
    });
    vi.stubGlobal(
        "document",
        // (Its cookies are the jar the vault's tests share, ../browser.testkit.ts.)
        Object.assign(fakeJar().document(), {
            title: "",
            getElementById: (id: string) => elements.get(id) ?? elements.set(id, { textContent: "", hidden: false, replaceChildren: () => undefined }).get(id),
        }),
    );
    frame = await newRequestKey();
    request = { publicHalf: frame.publicHalf, nonce: frame.nonce, shared: false };
    const waiting = encodeRequest(request);
    // THE NODE, as the pages' own host: as in signup-road.test.ts. (The chain's word on the name is `readRecord`'s, above.)
    vi.stubGlobal("fetch", async (path: string, init?: { method?: string; body?: unknown }) => {
        switch (`${init?.method ?? "GET"} ${path}`) {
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
                return new Response(waiting);
            case `PUT /common/transit/keys/${APP}`:
                left.push(String(init?.body));
                return new Response(null, { status: 204 });
            case "PUT /common/transit/chosen":
            case `PUT /common/transit/login/${APP}`:
            case "PUT /common/transit/login/supervisor":
                return new Response(null, { status: 204 });
        }
        return new Response("", { status: 404 });
    });
    vi.resetModules();
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/**
 * A window is opened for alice as an invitation's page opens it, the device making the passkey `made`, and its page
 * runs until it has asked the invitation's page for its account to be created: its vault is made by then, and its
 * keys for the app are sealed. (The page's script is loaded by an address of its own each time, so that each window
 * runs it; the modules under it are the ones of this browser.)
 */
const signUpAsFarAsItsQuestion = async (made: Device) => {
    device = made;
    const window = opened.push(hearers.length) - 1;
    await import(/* @vite-ignore */ `./page?window=${window}`);
    await vi.waitFor(() => expect(creates.map((c) => c.window), `the page says "${elements.get("title")?.textContent}: ${elements.get("lede")?.textContent}"`).toContain(window), { timeout: 20_000, interval: 5 });
    return window;
};

const record = () => rows.get(ID) as VaultRecord | undefined;
/** What alice's record is: whether it carries the mark, the passkeys it has a wrapper for (each by the number its id is made of), and its count. */
const kept = () => ({ mark: record()!.provisional, madeFor: record()!.wrappers.map((w) => w.credentialId[0]), count: record()!.locks ?? 0 });
/** The keys for the app in a sealed grant, opened as the frame that asked opens it. */
const keysIn = async (sealed: { message: string; key: string }) => {
    const grant = decodeGrant(await openWith(frame.privateKey, request, "grant", APP, sealed));
    return { serviceSecret: bytesToHex(grant.serviceSecret), settingsKey: bytesToHex(grant.settingsKey) };
};

describe("a name signed up twice in one browser, the later sign-up while the first one waits for its account, AND THE FIRST ONE'S ACCOUNT CAME TO BE", () => {
    it("THE FIRST PASSKEY, USED AT THE SIGN-IN THAT FOUND IT TO BE THE ACCOUNT'S BY THE KEY, STARTS THE VAULT AGAIN: the record was the later sign-up's vault, the mark standing; it is then the first passkey's own vault, with no mark and the count gone on, and the keys the first sign-up left for the app are the keys this vault makes for it", { timeout: 60_000 }, async () => {
        const first = await signUpAsFarAsItsQuestion(FIRST);
        await signUpAsFarAsItsQuestion(LATER);

        // THE INVITATION'S PAGE SAYS THE FIRST ONE'S ACCOUNT WAS CREATED: that window leaves its keys and sends the
        // visitor on. The vault kept here is not the one it made, and it marks nothing.
        answered(first, creates.find((c) => c.window === first)!.n, { created: true });
        await vi.waitFor(() => expect(went).toHaveLength(1), { timeout: 20_000, interval: 5 });
        expect(kept()).toEqual({ mark: true, madeFor: [LATER.id], count: 1 });

        // THE FIRST PASSKEY AT THE SIGN-IN, which asks the vault for the account's keys once it found the passkey to
        // make the key the chain names (`pk/adopt`).
        const ops = await import("./ops");
        const passkeys = await import("./passkey");
        const store = await import("../store");
        const { handle } = await ops.holdAndDescribe(
            await passkeys.unlockWith({ credentialId: new Uint8Array(16).fill(FIRST.id), secret: passkeys.passkeyAnswer({ first: new Uint8Array(32).fill(FIRST.answers) })!, secretIs: "answer" }),
        );
        const adopted = (await ops.passkeyOp({ op: "pk/adopt", handle, account: "alice", ownerSeq: "0", activeSeq: "0" })) as { vault: string };

        // (The keys the vault makes for the app now: a grant made from it as the vault's page makes one, for the same frame.)
        const v = (await store.recall(ID))!;
        const now = await keysIn(await (await import("../enter/make-grant")).sealedGrantFor(v, request, "alice", APP));
        v.fill(0);
        const [message, key] = left[0].split(".");
        expect({ vault: adopted.vault, kept: kept(), keysForTheApp: now }).toEqual({ vault: "created", kept: { mark: undefined, madeFor: [FIRST.id], count: 2 }, keysForTheApp: await keysIn({ message, key }) });
    });
});
