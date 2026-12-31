// THE FRAME ASKS A NODE FOR PROOFS ITSELF, AND NO PAGE CAN MAKE IT (frame.ts `enteredFor`; ./signed-page.ts), at the
// supervisor's frame with a person signed in to the dock and pages the dock carries. The node is `fetch`, which
// writes down what it is asked; the passes, the rows and the store are the real ones. The tests follow one
// another in ONE document, as a person's visit does: what one leaves is what the next begins with.
// (What a document's passes are made with, case by case: signed-page.test.ts. The passes: signed-proofs.test.ts.)
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex as hex } from "@noble/hashes/utils";
import { CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

import type { Channel } from "./host";
import type { Note } from "./signed-log";
import { forkNoticed, readRequest, setProofsPage } from "./signed-proofs";
import { rowOf } from "./signed-rows";
import { packSignedTransaction, packTransaction } from "./transaction";
import { named } from "../test/named";

vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        attach(_channel: Channel) {}
        detach() {}
        notBelow() {}
        end() {}
    },
}));
// WHO IS SIGNED IN is the key store's record: the dock, and every app, is entered as `front.account`.
const front = vi.hoisted(() => ({ account: "alice" }));
vi.mock("./session-reader", async (original) => ({
    ...(await original<typeof import("./session-reader")>()),
    readSession: async () => ({ ok: true, session: { user: front.account, accounts: [front.account] }, names: undefined }),
}));

const NETWORK = "net.example:8443";
const DOCK = `https://home.${NETWORK}`;
const CHAIN = "c0ffee";
const TX_PROOF = `https://transact.${NETWORK}/tx_proof`;
const DAY = 24 * 60 * 60 * 1000;

const TAPOS = { expiration: 1_800_000_000n, flags: 0, refBlockIndex: 7, claimBudget: 0x2000 };
/** A transaction `sender` sent, never answered: its id, and its row (a higher `n` is a newer row). */
const sentBy = (sender: string, n: number) => {
    const tx = packTransaction(named([{ sender, service: "tokens", method: "transfer", data: Uint8Array.of(n) }]), TAPOS, []);
    const bytes = packSignedTransaction(tx, [Uint8Array.of(4, 5, 6)]);
    const note: Note = { v: 1, at: 1000 + n, to: "", size: bytes.length, path: "plugin" };
    // (A row's name is what a page asks for one row by: hex digits.)
    return { id: hex(sha256(tx)), row: rowOf(`c0de000${n}`, note, bytes, 2000) };
};
const [ALICES, BOBS] = [sentBy("alice", 1), sentBy("bob", 2)];

/** THE NODE: every request for a proof that reached it. It answers bytes that say nothing: the row is then asked about again only after its wait. */
const asked: { url: string; token: string | null; id: string | undefined }[] = [];
const node = (async (url: unknown, init?: RequestInit) => {
    if (!String(url).endsWith("/tx_proof")) return new Response("", { status: 404 });
    asked.push({ url: String(url), token: new Headers(init?.headers).get("authorization"), id: readRequest(init?.body)?.id });
    return new Response(Uint8Array.of(1, 2, 3), { status: 200 });
}) as typeof fetch;

/** The clock is this much ahead: a row's wait is over when the test says so, and nothing sleeps. */
let ahead = 0;
const clock = Date.now.bind(Date);

/** What the frame posted to the dock's top window (this frame's parent and top: here, the test's own window). */
const toDock: { message: any; to: string }[] = [];
const kinds = (channel: string) => toDock.filter((g) => g.message.channel === channel && g.message.payload).map((g) => g.message.payload);
let frame: { handle(event: MessageEvent): void; reread(app: string): Promise<boolean> };
let store: Awaited<ReturnType<typeof import("./signed-rows")["browserSigned"]>>;
beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    vi.spyOn(window, "postMessage").mockImplementation(((message: unknown, to: string) => void toDock.push({ message, to })) as never);
    vi.spyOn(Date, "now").mockImplementation(() => clock() + ahead);
    vi.stubGlobal("fetch", node);
    store = (await import("./signed-rows")).browserSigned();
    await store.put(CHAIN, ALICES.row);
    await store.put(CHAIN, BOBS.row);
    const { createClientPluginHost } = await import("./frame");
    // (An account's token as the key store gives it for a page's origin: both are in it, to be seen at the node.)
    frame = createClientPluginHost({ identity: async (origin, user) => ({ user, token: `token-of-${user}-at-${origin}` }), submit: async () => ({ block: 0, floor: 0 }) }, Promise.resolve(CHAIN));
});
afterAll(() => {
    setProofsPage(undefined);
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
});

/** A message from the dock's top page. */
const dock = (channel: string, more: object) => frame.handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel, ...more }, origin: DOCK, source: window } as unknown as MessageEvent);
/** The dock carries a page of `app` on `channel`, and that page is entered: it is on its host (a reading as somebody else is refused for the account then, not for nobody). */
let probe = 900;
const carry = async (app: string, channel: string) => {
    dock(channel, { action: "open", view: app });
    dock(channel, { action: "session", id: 900 });
    await vi.waitFor(
        () => {
            dock(channel, { action: "signed", id: ++probe, as: "nobody" });
            if (!kinds(channel).some((p) => p.kind === "signed" && /not signed in as that account/.test(p.message ?? ""))) throw new Error("the page is not entered yet");
        },
        { interval: 10, timeout: 5000 },
    );
};
/** A reading of the log by the page on `channel`, and its answer. */
const reading = async (channel: string, id: number, more: object) => {
    dock(channel, { action: "signed", id, as: front.account, ...more });
    return vi.waitFor(
        () => {
            const answer = kinds(channel).find((p) => p.kind === "signed" && p.id === id && p.asking !== true);
            if (!answer) throw new Error("the reading is not answered yet");
            return answer;
        },
        { interval: 10, timeout: 5000 },
    );
};
/**
 * THIS DOCUMENT ASKS NO MORE: what it loads is loaded, and no pass runs and none is owed. (A fork notice that names a
 * block above every row asks about nothing, and its promise is for exactly that.)
 */
const settled = async () => {
    await vi.dynamicImportSettled();
    await forkNoticed(4_000_000_000);
};

const FIRST = "activity:1:main";
const SECOND = "activity:2:main";

describe("the frame's own asking a node for proofs", () => {
    it("A PAGE IS ENTERED AS AN ACCOUNT: the frame asks the node about that account's row, at the transact host's /tx_proof, with that account's token as it is read for the page's origin; and about nobody else's row", async () => {
        await carry("activity", FIRST);
        await settled();
        expect(asked).toStrictEqual([{ url: TX_PROOF, token: `Bearer token-of-alice-at-${DOCK}`, id: ALICES.id }]);
    });
    it("A FURTHER PAGE ENTERED AS THE SAME ACCOUNT starts no pass: two days on, when the row would be asked about again, nothing is asked", async () => {
        ahead += 2 * DAY;
        await carry("activity", SECOND);
        await settled();
        expect(asked).toHaveLength(1);
    });
    it("AN ALLOWED APP CANNOT MAKE THE HOST ASK THE NODE: its readings of the log, the list and one row, are answered", async () => {
        await store.setReader(CHAIN, "alice", "activity", true);
        const list = await reading(FIRST, 1, {});
        const one = await reading(FIRST, 2, { at: list.rows?.[0]?.at, name: list.rows?.[0]?.name });
        expect([list.ok, list.rows?.length, one.ok, one.rows?.length]).toStrictEqual([true, 1, true, 1]);
    });
    it("and with them no request for a proof was sent, though the row's wait is long over", async () => {
        ahead += 2 * DAY;
        await reading(FIRST, 3, {});
        const list = await reading(SECOND, 4, { limit: 1 });
        await reading(SECOND, 5, { at: list.rows?.[0]?.at, name: list.rows?.[0]?.name });
        await settled();
        expect(asked).toHaveLength(1);
    });
    it("ANOTHER ACCOUNT IN FRONT: one pass as that account, about its row, with its token; the account before is asked about no more", async () => {
        front.account = "bob";
        await frame.reread("home");
        await settled();
        expect(asked.slice(1)).toStrictEqual([{ url: TX_PROOF, token: `Bearer token-of-bob-at-${DOCK}`, id: BOBS.id }]);
    });
});
