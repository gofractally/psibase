// WHAT THE VAULT'S FRAME ANSWERS THE SUPERVISOR'S ARRIVING FRAME OF A NEW ACCOUNT (keystore.ts `ks/arrived`): the id of
// what opened the account AND WHICH KIND OF ID IT IS, as the vault's page left the two with the node
// (passkey/own-login.ts; gofractally/psibase#3310).
//
// An account made with its secret key typed has an id that stands in for a passkey's. It travelled alone, the
// supervisor's record took it for a passkey's, and the device was asked for a passkey nobody has. The kind now
// travels with the id: six words, and a text of any other shape is refused whole.
//
// The key store is the real one, asked as the frame asks it; the node is a stand-in that holds what was left.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ownLoginText, readOwnLogin } from "./passkey/own-login";

vi.mock("./store", async (original) => ({ ...(await original<typeof import("./store")>()), seesOwnPage: async () => true }));

const KEY = "3056301006072a8648ce3d020106052b8104000a034200".padEnd(176, "4");
const SIG = "ab".repeat(64);
const EXP = 1797774710;
const ID = "c3RhbmQtaW4taWQtb2YtYS1rZXk";
/** The account's sign-in for the app, as the vault's page left it. */
const LOGIN = "dGhlIHNpZ24taW4";
const SIGNED = { account: "alice", key: KEY, exp: EXP, sig: SIG, credentialId: ID };

/** What the node holds: for the app, and for the supervisor itself (transit.ts). Each is taken once. */
const node: { app?: string; own?: string } = {};
let keystore: typeof import("./keystore");

beforeEach(async () => {
    node.app = `alice.${LOGIN}`;
    node.own = undefined;
    vi.resetModules();
    vi.stubGlobal("fetch", async (url: string, init: RequestInit = {}) => {
        const slot = url === "/common/transit/login/shop/take" ? "app" : url === "/common/transit/login/supervisor/take" ? "own" : undefined;
        if (!slot || init.method !== "POST" || node[slot] === undefined) return new Response("", { status: 404 });
        const value = node[slot];
        node[slot] = undefined;
        return new Response(value);
    });
    const w: Record<string, unknown> = {};
    w.top = w;
    vi.stubGlobal("window", w);
    keystore = await import("./keystore");
});
afterEach(() => vi.unstubAllGlobals());

const arrived = () => keystore.keyStoreOp({ op: "ks/arrived", app: "shop" });
/** What the frame answers where no guest login is read: the account and its sign-in for the app, and nothing else. */
const BARE = { account: "alice", login: LOGIN };

describe("the text the vault's page leaves for the supervisor (`ownLoginText`)", () => {
    it("is SIX words: the account, the guest key, when it ends, the signature, the id, and the kind of the id", () => {
        expect(ownLoginText(SIGNED, "key").split(".")).toEqual(["alice", KEY, String(EXP), SIG, ID, "key"]);
        expect(ownLoginText(SIGNED, "passkey").split(".")).toEqual(["alice", KEY, String(EXP), SIG, ID, "passkey"]);
    });
});

describe("what the vault's frame answers of an account that has just arrived (`ks/arrived`)", () => {
    it("MADE WITH ITS SECRET KEY TYPED: the guest login, the id, and that the id stands in for a passkey's", async () => {
        node.own = ownLoginText(SIGNED, "key");
        expect(await arrived()).toEqual({ ...BARE, guest: { key: KEY, exp: EXP, sig: SIG }, credentialId: ID, byKey: true });
    });
    it("MADE WITH A PASSKEY: the same, and the id is a passkey's", async () => {
        node.own = ownLoginText(SIGNED, "passkey");
        expect(await arrived()).toEqual({ ...BARE, guest: { key: KEY, exp: EXP, sig: SIG }, credentialId: ID, byKey: false });
    });
    it("nothing was left for the supervisor: the account and its sign-in for the app, and no guest login", async () => {
        expect(await arrived()).toEqual(BARE);
    });
});

describe("A TEXT OF ANOTHER SHAPE IS REFUSED WHOLE: no guest login, no id, no kind", () => {
    const five = ["alice", KEY, EXP, SIG, ID].join(".");
    it("FIVE WORDS (no kind) are not read as a passkey's", () => {
        expect(readOwnLogin(five, "alice")).toBeUndefined();
    });
    it("FIVE WORDS left with the node: the frame answers the account and its sign-in for the app, and nothing of the text", async () => {
        node.own = five;
        expect(await arrived()).toEqual(BARE);
    });
    it("a kind that is neither of the two", () => {
        expect(readOwnLogin(`${five}.other`, "alice")).toBeUndefined();
    });
    it("a seventh word", () => {
        expect(readOwnLogin(`${five}.key.key`, "alice")).toBeUndefined();
    });
    it("no id beside the kind", () => {
        expect(readOwnLogin(["alice", KEY, EXP, SIG, "", "key"].join("."), "alice")).toBeUndefined();
    });
    it("another account's", () => {
        expect(readOwnLogin(ownLoginText(SIGNED, "key"), "bob")).toBeUndefined();
    });
    it("and what IS of the shape is read: the refusals are of the shape, not of everything", () => {
        expect(readOwnLogin(ownLoginText(SIGNED, "key"), "alice")?.byKey).toBe(true);
    });
});
