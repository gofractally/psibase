// @vitest-environment node
// AN ACCOUNT'S SIGNING KEY, CARRIED FROM THE VAULT'S OWN PAGE TO THE VAULT'S FRAME UNDER THE SIGN-IN PAGES
// (gofractally/psibase#3252; ops.ts `pk/key-begin`, `sealKeyForSignIn`, `pk/key-finish`).
//
// Where a browser keeps the vault's frames apart, the frame under the sign-in pages signs an account's sign-in to an
// app and has no key for an account that was made on the vault's own page. The frame makes a request for that
// account; the vault's own page seals the account's active key to it in the visit in which it gives an app's pages
// their keys; the frame opens it and keeps the key. What is held here is who gives a request, what is sealed and
// where its one-time key waits, and everything the frame refuses to keep.
//
// TWO DOCUMENTS OF ONE HOST: the vault's own page and a frame of it, each with the real store over a stand-in for
// the browser's database OF ITS OWN and with its modules loaded anew, as in stale-keys.test.ts. They share what one
// host's documents share: the node (the chain's id, what is in transit) and the cookies (an account's epoch).
import { bytesToHex, randomBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it as caseOf, vi } from "vitest";

import { CLOCK_MS, FIRST_EPOCH, type Jar, RAISED_FIRST, fakeIndexedDBOver, fakeJar } from "../browser.testkit";
import { accountNumber } from "../derive";
import { type PrivateKey, idOfPrivate, signedBy } from "../keystore-codec";
import { openVault } from "../vault.testkit";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./account-keys";

const CHAIN = new Uint8Array(32).fill(7);
const OTHER_CHAIN = new Uint8Array(32).fill(8);

type Rows = Map<string, unknown>;
/** The browser's database over `rows`, as far as the store uses it: the stand-in the vault's tests share (../browser.testkit.ts). `reads`: told the id of each row as it is read. */
const database = (rows: Rows, reads: (id: string) => void) => fakeIndexedDBOver(rows, reads);

/** One document of the vault's host. */
interface Place {
    rows: Rows;
    /** Called with the id of each row of this place as it is read: for what another tab does between two steps of one page. */
    reads?: (id: string) => void;
    window: Record<string, unknown>;
    chain: Uint8Array;
    ops: typeof import("./ops");
    keystore: typeof import("../keystore");
    session: typeof import("../session");
    store: typeof import("../store");
    transport: typeof import("../enter/transport");
    epoch: typeof import("../enter/epoch");
}

/** What one host's documents share. */
let transit: Map<string, string>;
let asked: string[];
/**
 * The host's cookies, in the jar the vault's tests share (../browser.testkit.ts), which takes a cookie out where a
 * script's write says so. Its `refuses = "writes"`: the browser does not keep what a script of the vault's writes into
 * the cookies, and a write changes nothing.
 */
let jar: Jar;
let now: Place;

/** Everything that follows runs in `place`: its window and its database are the ones found. */
const at = (place: Place): Place => {
    now = place;
    (globalThis as { indexedDB?: unknown }).indexedDB = database(place.rows, (id) => place.reads?.(id));
    vi.stubGlobal("window", place.window);
    return place;
};

/** A document of the vault's host, its modules loaded anew: the vault's own page (`own`), or a frame under another host's page. */
const open = async (own: boolean, chain = CHAIN): Promise<Place> => {
    const window: Record<string, unknown> = {};
    window.top = own ? window : {};
    vi.resetModules();
    const place = { rows: new Map(), window, chain } as Place;
    at(place);
    place.ops = await import("./ops");
    place.keystore = await import("../keystore");
    place.session = await import("../session");
    place.store = await import("../store");
    place.transport = await import("../enter/transport");
    place.epoch = await import("../enter/epoch");
    return place;
};

beforeEach(() => {
    transit = new Map();
    asked = [];
    jar = fakeJar();
    vi.stubGlobal("document", jar.document());
    // (The device's clock: an epoch that is begun where the account has none is `FIRST_EPOCH` by it, and a sign-out
    // of the account after that leaves `RAISED_FIRST`.)
    vi.spyOn(Date, "now").mockReturnValue(CLOCK_MS);
    vi.stubGlobal("fetch", async (url: string, init?: RequestInit) => {
        if (url === "/common/chainid") return new Response(JSON.stringify(bytesToHex(now.chain)));
        const method = init?.method ?? "GET";
        asked.push(`${method} ${url}`);
        const put = /^\/common\/transit\/([a-z]+)$/.exec(url);
        if (put && method === "PUT") {
            transit.set(put[1], String(init?.body));
            return new Response(null, { status: 204 });
        }
        const take = /^\/common\/transit\/([a-z]+)\/take$/.exec(url);
        const value = take && method === "POST" ? transit.get(take[1]) : undefined;
        if (take) transit.delete(take[1]);
        return value === undefined ? new Response("", { status: 404 }) : new Response(value);
    });
});
/**
 * A CASE OF THIS FILE, ITS BODY KEPT FOR `afterEach`, WHICH WAITS UNTIL THAT BODY HAS ENDED. A case that its time limit
 * fails is not stopped by that: its body goes on in this process. And what a body here goes by is the process's own:
 * the document in use and its database (`at`), the host's cookies, the clock, what is in transit. So the next case
 * is given all of that anew only once the body before it has ended. (For as long as the runner lets a step after a
 * case wait: a body that is still running then is met by the next case all the same.)
 */
let body: Promise<unknown> = Promise.resolve();
const it = (title: string, run: () => Promise<unknown>) => caseOf(title, () => (body = run()));
afterEach(async () => {
    // (Whatever became of it: a body that failed has said so to the runner itself.)
    await body.catch(() => undefined);
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

const signing = (): PrivateKey => ({ curve: "k1", secret: randomBytes(32) });

/**
 * In the vault's own storage: `account`'s vault, opened with its passkey (found to be the account's), and its signing
 * key kept at its present epoch. The key.
 */
const signedIn = async (own: Place, account: string, secret: number): Promise<PrivateKey> => {
    at(own);
    const root = rootFrom(own.chain, new Uint8Array(64).fill(secret));
    const n = accountNumber(account);
    // (Both at the account's present epoch, as the unlock that signs an account in stamps both.)
    const epoch = own.epoch.presentEpoch(account);
    await openVault(own.session, own.store, account, vaultWrapKey(own.chain, root, n), new Uint8Array(16).fill(secret), { derived: vaultSecretOf(own.chain, root, n), stamp: epoch, foundOwn: true });
    const key = signing();
    await own.keystore.keepAccountKey(account, { curve: key.curve, secret: key.secret.slice() }, epoch);
    return key;
};

/**
 * The frame's request for `account`'s key, as the sign-in page is given it; nothing where the frame gives none.
 * `refused`: the word the sign-in page adds where the account's login was just refused for want of the key, AS IT IS
 * SENT (any value: the frame takes one form of it and no other); left out where the page does not say it.
 */
const begin = async (frame: Place, account: string, refused?: unknown): Promise<string | undefined> =>
    ((await at(frame).ops.passkeyOp({ op: "pk/key-begin", account, ...(refused === undefined ? {} : { refused }) } as never)) as { request?: string }).request;
/** The vault's own page seals `account`'s key to `request`: the sealed text, for the fragment. */
const seal = (own: Place, request: string | undefined, account: string) => at(own).ops.sealKeyForSignIn(own.transport.decodeRequest(request)!, account);
/** The frame is handed `sealed` for `account`: whether it kept the key. */
const finish = async (frame: Place, account: string, sealed: unknown): Promise<boolean> =>
    ((await at(frame).ops.passkeyOp({ op: "pk/key-finish", account, sealed: sealed as string })) as { kept: boolean }).kept;
/** The signing keys a place keeps, by account, each with the name of its public key and the epoch it is kept at. */
const kept = (place: Place) =>
    [...place.rows.entries()]
        .filter(([id]) => id.startsWith("key:"))
        .map(([id, row]) => ({ account: (row as { account?: string }).account, key: id.slice("key:".length), epoch: (row as { epoch?: number }).epoch }));

describe("the frame's request for an account's signing key (`pk/key-begin`)", () => {
    it("a frame that is kept apart and keeps no key for the account gives one: a request of the form every request of a frame has, which does not say storage is shared", async () => {
        const frame = await open(false);
        const request = await begin(frame, "4you");
        expect(request).toMatch(frame.transport.REQUEST);
        expect(frame.transport.decodeRequest(request)?.shared).toBe(false);
        // (Nothing of it is asked of the node: the private half stays in the frame's own storage.)
        expect(asked).toEqual([]);
        expect(frame.rows.has("signer-key")).toBe(true);
    });

    it("NONE where the frame keeps a key for the account already, one that stands by the account's epoch as the frame reads it: that key signs, and nothing is to be carried", async () => {
        const frame = await open(false);
        await at(frame).keystore.keepAccountKey("alice", signing(), frame.epoch.presentEpoch("alice"));
        expect(await begin(frame, "alice")).toBeUndefined();
        expect(frame.rows.has("signer-key")).toBe(false);
        // (For another account, which it has no key for, it does.)
        expect(await begin(frame, "bob")).toMatch(frame.transport.REQUEST);
    });

    it("NONE where the frame sees the vault's own storage (the vault's own page left its mark there): the key store is that one", async () => {
        const frame = await open(false);
        frame.rows.set("own-page", { id: "own-page", at: 1 });
        expect(await at(frame).store.seesOwnPage()).toBe(true);
        expect(await begin(frame, "alice")).toBeUndefined();
        expect(frame.rows.has("signer-key")).toBe(false);
    });

    // THE KEY WENT. The account's signing key was replaced on another device, and no epoch moved in this browser: the
    // key this frame keeps stands by its epoch, and the network takes nothing it signs. The frame does not ask the
    // chain which key the account has. The sign-in page knows: the account's login was just refused for want of the
    // key, and it says so with the request it makes (`refused`).
    it("TOLD THAT THE ACCOUNT'S LOGIN WAS JUST REFUSED FOR WANT OF THE KEY, a frame that keeps a key of the account's which stands by its epoch GIVES A REQUEST all the same, of the form every request has. Nothing is forgotten on that word: the key it keeps is still there", async () => {
        const frame = await open(false);
        const old = signing();
        await at(frame).keystore.keepAccountKey("alice", { curve: old.curve, secret: old.secret.slice() }, frame.epoch.presentEpoch("alice"));
        const request = await begin(frame, "alice", true);
        expect(request).toMatch(frame.transport.REQUEST);
        expect(frame.transport.decodeRequest(request)?.shared).toBe(false);
        expect(frame.rows.has("signer-key")).toBe(true);
        expect(kept(frame)).toEqual([{ account: "alice", key: idOfPrivate(old), epoch: FIRST_EPOCH }]);
        // (Nothing of it is asked of the node.)
        expect(asked).toEqual([]);
    });

    it("NONE, THOUGH TOLD SO, where the frame sees the vault's own storage: the key store is that one, the vault's own page puts the present key there, and nothing is to be carried", async () => {
        const frame = await open(false);
        frame.rows.set("own-page", { id: "own-page", at: 1 });
        await at(frame).keystore.keepAccountKey("alice", signing(), frame.epoch.presentEpoch("alice"));
        expect(await begin(frame, "alice", true)).toBeUndefined();
        expect(frame.rows.has("signer-key")).toBe(false);
    });

    it("AND WHAT THE VAULT'S OWN PAGE SEALS TO THAT REQUEST TAKES THE OLD KEY'S PLACE, though the old one stood by its epoch: the frame then keeps ONE key for the account, the present one, and signs with it", async () => {
        const own = await open(true);
        const frame = await open(false);
        const old = signing();
        await at(frame).keystore.keepAccountKey("alice", { curve: old.curve, secret: old.secret.slice() }, frame.epoch.presentEpoch("alice"));
        // (The account's passkey has put its present key in the vault's own storage: no epoch moves for that.)
        const present = await signedIn(own, "alice", 0x2a);
        expect(idOfPrivate(present)).not.toBe(idOfPrivate(old));
        const request = await begin(frame, "alice", true);
        expect(request, "the frame gave no request").toBeDefined();
        expect(await finish(frame, "alice", await seal(own, request, "alice"))).toBe(true);
        expect(kept(frame)).toEqual([{ account: "alice", key: idOfPrivate(present), epoch: FIRST_EPOCH }]);
        const digest = randomBytes(32);
        const signature = await at(frame).keystore.signAsAccount("alice", digest);
        expect(signature && signedBy(present, digest, signature)).toBe(true);
        expect(frame.rows.has("signer-key")).toBe(false);
    });

    it("THE WORD IS TAKEN IN ONE FORM, `true`, and in no other: a text, a number, a list, an object, `false` and nothing each leave the kept key holding the request back, as where the page does not say it", async () => {
        const frame = await open(false);
        await at(frame).keystore.keepAccountKey("alice", signing(), frame.epoch.presentEpoch("alice"));
        for (const word of ["true", "refused", 1, [true], { refused: true }, false, null]) {
            expect(await begin(frame, "alice", word), JSON.stringify(word)).toBeUndefined();
            expect(frame.rows.has("signer-key"), JSON.stringify(word)).toBe(false);
        }
        // (And in that one form it is taken, in this same frame.)
        expect(await begin(frame, "alice", true)).toMatch(frame.transport.REQUEST);
    });

    it("what is no account's name is refused, for the request and for its answer", async () => {
        const frame = await open(false);
        for (const account of ["alice-", "al--ice", "a".repeat(25), ""]) {
            await expect(at(frame).ops.passkeyOp({ op: "pk/key-begin", account }), account).rejects.toMatchObject({ code: "invalid-input" });
            await expect(at(frame).ops.passkeyOp({ op: "pk/key-finish", account, sealed: "AAAA" }), account).rejects.toMatchObject({ code: "invalid-input" });
        }
        expect(frame.rows.size).toBe(0);
    });
});

describe("the vault's own page seals the account's active key to that request (`sealKeyForSignIn`), and the frame keeps it (`pk/key-finish`)", () => {
    it("THE FRAME THEN KEEPS THE ACCOUNT'S KEY: the same key the vault's own page keeps, at the epoch it was handed on at, and it signs as the account. The one-time key waited with the node in the slot `signer`, and in no other", async () => {
        const own = await open(true);
        const key = await signedIn(own, "4you", 0x2a);
        const frame = await open(false);
        const request = await begin(frame, "4you");
        asked.length = 0;
        const sealed = await seal(own, request, "4you");
        expect(sealed).toMatch(/^[A-Za-z0-9_-]+$/);
        expect(asked).toEqual(["PUT /common/transit/signer"]);
        expect([...transit.keys()]).toEqual(["signer"]);
        expect(kept(frame)).toEqual([]);

        asked.length = 0;
        expect(await finish(frame, "4you", sealed)).toBe(true);
        expect(asked).toEqual(["POST /common/transit/signer/take"]);
        expect(kept(frame)).toEqual([{ account: "4you", key: idOfPrivate(key), epoch: FIRST_EPOCH }]);
        expect(kept(frame)).toEqual(kept(own));
        const digest = randomBytes(32);
        const signature = await at(frame).keystore.signAsAccount("4you", digest);
        expect(signature && signedBy(key, digest, signature)).toBe(true);
        // (And the request is used up: nothing of it is left in the frame.)
        expect(frame.rows.has("signer-key")).toBe(false);
        expect(transit.size).toBe(0);
    });

    it("ONLY THE ACTIVE KEY CROSSES: what is sealed opens, with the request's private half and the one-time key, as the chain's id, the account's name, its epoch and that one key, and has nothing after them", async () => {
        const own = await open(true);
        const key = await signedIn(own, "alice", 0x2a);
        const frame = await open(false);
        const request = await begin(frame, "alice");
        const sealed = (await seal(own, request, "alice"))!;
        const pending = frame.rows.get("signer-key") as { privateKey: CryptoKey; publicHalf: Uint8Array; nonce: Uint8Array };
        const { openWith, decodeCarriedKey, CARRIED_KEY } = frame.transport;
        const plain = await openWith(pending.privateKey, { publicHalf: pending.publicHalf, nonce: pending.nonce, shared: false }, CARRIED_KEY, "alice", { message: sealed, key: transit.get("signer")! });
        expect(plain.length).toBe(1 + 32 + 1 + "alice".length + 4 + 1 + 32);
        expect(decodeCarriedKey(plain)).toEqual({ chainId: CHAIN, account: "alice", epoch: FIRST_EPOCH, curve: "k1", secret: key.secret });
    });

    it("NOTHING IS SEALED where the vault's own page keeps no key for the account, where the account's vault was locked by its holder, and for a request that says its frame shares the vault's storage; the node is left nothing", async () => {
        const own = await open(true);
        const frame = await open(false);
        const request = await begin(frame, "alice");
        asked.length = 0;
        // (No key is kept for the account.)
        expect(await seal(own, request, "alice")).toBeUndefined();
        // (Its holder locked its vault.)
        await signedIn(own, "alice", 0x2a);
        await at(own).store.lock(await own.session.idOf("alice"));
        expect(await seal(own, request, "alice")).toBeUndefined();
        // (The request says the frame sees this storage.)
        await signedIn(own, "bob", 0x2b);
        const made = await own.transport.newRequestKey();
        expect(await at(own).ops.sealKeyForSignIn({ ...made, shared: true }, "bob")).toBeUndefined();
        expect(asked).toEqual([]);
        expect(transit.size).toBe(0);
        // (And one that does not say so is answered, for that same account.)
        expect(await at(own).ops.sealKeyForSignIn({ ...made, shared: false }, "bob")).toMatch(/^[A-Za-z0-9_-]+$/);
    });
});

describe("A SIGN-OUT THAT LANDS WHILE THE VAULT'S OWN PAGE WAITS ON ITS QUESTION (the page looked at the key as it started; it seals after the answer)", () => {
    /** "Sign out", as the frame of the vault's that is told of it does it (`pk/forget-account`). */
    const signOut = (frame: Place, account: string) => at(frame).ops.passkeyOp({ op: "pk/forget-account", account });

    it("SIGNED OUT SINCE THE KEY WAS KEPT (the account's epoch is raised; the key is still in the vault's own storage, which a frame cannot reach): NOTHING IS SEALED, and the node is left nothing", async () => {
        const own = await open(true);
        await signedIn(own, "alice", 0x2a);
        const frame = await open(false);
        const request = await begin(frame, "alice");
        // (By a frame of the vault's under another site's page: the dock's.)
        await signOut(await open(false), "alice");
        expect(kept(own).length).toBe(1);
        asked.length = 0;
        expect(await seal(own, request, "alice")).toBeUndefined();
        expect(asked).toEqual([]);
        expect(transit.size).toBe(0);
    });

    it("WHAT IS SEALED SAYS THE EPOCH THE KEY WAS KEPT AT, not the epoch as it reads when it is sealed: a sign-out that lands after the key was read out leaves a text that is behind already, and the frame it was sealed for, whose request still waits, keeps nothing of it", async () => {
        const own = await open(true);
        await signedIn(own, "alice", 0x2a);
        const frame = await open(false);
        const request = await begin(frame, "alice");
        const pending = frame.rows.get("signer-key") as { privateKey: CryptoKey; publicHalf: Uint8Array; nonce: Uint8Array };
        const elsewhere = await open(false);
        // (The sign-out lands as the page that seals reads the account's vault, which it does after it has looked at the key.)
        let landed = 0;
        own.reads = (id) => {
            if (id === `${bytesToHex(CHAIN)}:alice` && landed++ === 0) elsewhere.epoch.raiseEpoch("alice");
        };
        const sealed = (await seal(own, request, "alice"))!;
        own.reads = undefined;
        expect(landed).toBeGreaterThan(0);
        expect(jar.value("__Host-VE-alice")).toBe(String(RAISED_FIRST));
        const { openWith, decodeCarriedKey, CARRIED_KEY } = frame.transport;
        const plain = await openWith(pending.privateKey, { publicHalf: pending.publicHalf, nonce: pending.nonce, shared: false }, CARRIED_KEY, "alice", { message: sealed, key: transit.get("signer")! });
        expect(decodeCarriedKey(plain).epoch).toBe(FIRST_EPOCH);
        expect(frame.rows.has("signer-key")).toBe(true);
        expect(await finish(frame, "alice", sealed)).toBe(false);
        expect(kept(frame)).toEqual([]);
    });

    it("THE FRAME THAT IS TOLD OF THE SIGN-OUT DROPS THE REQUEST IT KEEPS WAITING FOR THAT ACCOUNT: what a vault's page seals to that request afterwards opens nothing there, though the account's passkey has put its key in the vault's own storage again and the epoch stands", async () => {
        const own = await open(true);
        await signedIn(own, "alice", 0x2a);
        const frame = await open(false);
        const request = await begin(frame, "alice");
        expect(frame.rows.has("signer-key")).toBe(true);
        await signOut(frame, "alice");
        expect(frame.rows.has("signer-key")).toBe(false);
        // (Signed in again on the vault's own page, which still shows the address it was opened with.)
        await signedIn(own, "alice", 0x2a);
        const sealed = await seal(own, request, "alice");
        expect(sealed).toBeDefined();
        asked.length = 0;
        expect(await finish(frame, "alice", sealed)).toBe(false);
        expect(asked).toEqual([]);
        expect(kept(frame)).toEqual([]);
    });

    it("a request that waits for ANOTHER account stays when one account is signed out, and is answered", async () => {
        const own = await open(true);
        const key = await signedIn(own, "bob", 0x2b);
        const frame = await open(false);
        const request = await begin(frame, "bob");
        await signOut(frame, "alice");
        expect(frame.rows.has("signer-key")).toBe(true);
        expect(await finish(frame, "bob", await seal(own, request, "bob"))).toBe(true);
        expect(kept(frame)).toEqual([{ account: "bob", key: idOfPrivate(key), epoch: FIRST_EPOCH }]);
    });
});

describe("THE ACCOUNT WAS SIGNED OUT OF THIS BROWSER SINCE THE FRAME KEPT ITS KEY, told to a frame of the vault's under another site's page (the dock's), which cannot reach this frame's storage: the account's epoch is raised, and the key's record is still here", () => {
    /** Whether the frame says it keeps a signing key of `account`'s, as the sign-in page asks it (`pk/keeps-account-key`). */
    const keeps = async (frame: Place, account: string): Promise<boolean> => ((await at(frame).ops.passkeyOp({ op: "pk/keeps-account-key", account })) as { kept: boolean }).kept;
    /** The vault's own page with `account` signed in; a frame that keeps the account's key, carried to it, and what it said of that; then the sign-out, told elsewhere. */
    const leftElsewhere = async (account: string) => {
        const own = await open(true);
        await signedIn(own, account, 0x2a);
        const frame = await open(false);
        const request = await begin(frame, account);
        await finish(frame, account, await seal(own, request, account));
        const saidBefore = await keeps(frame, account);
        await at(await open(false)).ops.passkeyOp({ op: "pk/forget-account", account });
        return { own, frame, saidBefore };
    };

    it("THE FRAME SAYS IT KEEPS NO KEY OF THE ACCOUNT'S (`pk/keeps-account-key`): the one it has signs nothing any more. Before the sign-out it said it kept one", async () => {
        const { frame, saidBefore } = await leftElsewhere("alice");
        expect(saidBefore).toBe(true);
        expect(await keeps(frame, "alice")).toBe(false);
    });

    it("AND IT GIVES A REQUEST FOR THE ACCOUNT'S KEY (`pk/key-begin`), as a frame that keeps none does: what the vault's own page seals to it, once the account's passkey has put its key there again, is kept IN THE OLD ONE'S PLACE, at the epoch it was handed on at", async () => {
        const { own, frame } = await leftElsewhere("alice");
        const request = await begin(frame, "alice");
        expect(request).toMatch(frame.transport.REQUEST);
        const key = await signedIn(own, "alice", 0x2a);
        await finish(frame, "alice", await seal(own, request, "alice"));
        expect(kept(frame)).toEqual([{ account: "alice", key: idOfPrivate(key), epoch: RAISED_FIRST }]);
    });
});

// THE EPOCH THAT DID NOT MOVE. An account's epoch is a cookie of the vault's host, written by script, and nothing says a
// browser keeps what a frame writes there. `raiseEpoch` wrote and looked no further. A sign-out told to a frame of the
// vault's then deleted that frame's own key and answered that the account was forgotten, while every copy of its keys
// under another page still stood, by an epoch that had not moved.
describe("THE BROWSER DOES NOT KEEP THE RAISED EPOCH (its cookie is refused): the sign-out is not said to be done", () => {
    const signOut = (frame: Place, account: string) => at(frame).ops.passkeyOp({ op: "pk/forget-account", account });

    it("`raiseEpoch` SAYS WHETHER THE EPOCH MOVED, read back from the browser: by one where the browser keeps the cookie; not where it does not; and not for a name that is no account's", async () => {
        const frame = await open(false);
        frame.epoch.presentEpoch("alice");
        expect(frame.epoch.raiseEpoch("alice")).toBe(true);
        expect(frame.epoch.epochs()).toEqual({ alice: RAISED_FIRST });
        jar.refuses = "writes";
        expect(frame.epoch.raiseEpoch("alice")).toBe(false);
        jar.refuses = "nothing";
        expect(frame.epoch.raiseEpoch("no account")).toBe(false);
    });

    it("`pk/forget-account` FAILS IN WORDS where the epoch did not move, HAVING DONE ALL THE REST: the frame's own key of the account is gone, and the node was asked to end the host's session", async () => {
        const own = await open(true);
        await signedIn(own, "alice", 0x2a);
        const frame = await open(false);
        await finish(frame, "alice", await seal(own, await begin(frame, "alice"), "alice"));
        const before = kept(frame).length;
        jar.refuses = "writes";
        asked.length = 0;
        await expect(signOut(frame, "alice")).rejects.toThrow("This browser did not keep what the vault has to remember about alice");
        expect([before, kept(frame).length]).toEqual([1, 0]);
        expect(asked).toEqual(["POST /common/end-session"]);
    });

    it("WHERE THE BROWSER KEEPS IT the sign-out is answered as it was, and the account's epoch has moved by one", async () => {
        const frame = await open(false);
        frame.epoch.presentEpoch("alice");
        await expect(signOut(frame, "alice")).resolves.toEqual({});
        expect(jar.value("__Host-VE-alice")).toBe(String(RAISED_FIRST));
    });
});

describe("THE WAITING REQUEST DOES NOT OUTLIVE ITS ROUND: back from the vault's own page with nothing sealed to it, the frame is told to drop it (`pk/key-drop`)", () => {
    const drop = (frame: Place) => at(frame).ops.passkeyOp({ op: "pk/key-drop" });

    it("the request goes, whichever account it was made for, and the node is asked nothing; what a vault's page seals to that request afterwards opens nothing in the frame", async () => {
        const own = await open(true);
        await signedIn(own, "alice", 0x2a);
        const frame = await open(false);
        const request = await begin(frame, "alice");
        expect(frame.rows.has("signer-key")).toBe(true);
        asked.length = 0;
        expect(await drop(frame)).toEqual({});
        expect(frame.rows.has("signer-key")).toBe(false);
        expect(frame.rows.size).toBe(0);
        expect(asked).toEqual([]);
        // (The vault's page still shows the address it was opened with, and seals for it.)
        const sealed = await seal(own, request, "alice");
        expect(sealed).toBeDefined();
        expect(await finish(frame, "alice", sealed)).toBe(false);
        expect(kept(frame)).toEqual([]);
    });

    it("where nothing waits nothing is done, and the keys the frame keeps are as they were", async () => {
        const frame = await open(false);
        await at(frame).keystore.keepAccountKey("bob", signing(), 1);
        const before = kept(frame);
        expect(await drop(frame)).toEqual({});
        expect(kept(frame)).toEqual(before);
        expect(asked).toEqual([]);
    });
});

describe("what the frame does not keep (`pk/key-finish` answers that it kept nothing, and nothing is in its storage)", () => {
    /** The vault's own page with `account` signed in, a frame with a request for it, and what the page sealed to that request. */
    const sealedFor = async (account: string) => {
        const own = await open(true);
        const key = await signedIn(own, account, 0x2a);
        const frame = await open(false);
        const request = await begin(frame, account);
        const sealed = (await seal(own, request, account))!;
        return { own, frame, key, request, sealed };
    };

    it("A FORGED REQUEST: what was sealed to a request the frame did not make opens nothing, and the frame's own request is used up by the try", async () => {
        const own = await open(true);
        await signedIn(own, "alice", 0x2a);
        const frame = await open(false);
        await begin(frame, "alice");
        const forged = own.transport.encodeRequest({ ...(await own.transport.newRequestKey()), shared: false });
        const sealed = await seal(own, forged, "alice");
        expect(sealed).toBeDefined();
        expect(await finish(frame, "alice", sealed)).toBe(false);
        expect(kept(frame)).toEqual([]);
        expect(frame.rows.has("signer-key")).toBe(false);
    });

    it("no request of this frame's waits: nothing is asked of the node, and nothing is kept", async () => {
        const { own, sealed } = await sealedFor("alice");
        const other = await open(false);
        asked.length = 0;
        expect(await finish(other, "alice", sealed)).toBe(false);
        expect(asked).toEqual([]);
        expect(kept(other)).toEqual([]);
        expect(kept(own).length).toBe(1);
    });

    it("the frame's request was made FOR ANOTHER ACCOUNT than the one it is now handed a key for, though that key was sealed to that very request and is that account's own", async () => {
        const own = await open(true);
        await signedIn(own, "bob", 0x2b);
        const frame = await open(false);
        const request = await begin(frame, "alice");
        const sealed = await seal(own, request, "bob");
        expect(sealed).toBeDefined();
        expect(await finish(frame, "bob", sealed)).toBe(false);
        expect(kept(frame)).toEqual([]);
    });

    it("what was sealed to the frame's request, under the account's name, HOLDS ANOTHER ACCOUNT'S KEY", async () => {
        const own = await open(true);
        const frame = await open(false);
        const request = frame.transport.decodeRequest(await begin(frame, "alice"))!;
        const { sealFor, encodeCarriedKey, CARRIED_KEY } = own.transport;
        const made = await sealFor(request, CARRIED_KEY, "alice", encodeCarriedKey({ chainId: CHAIN, account: "bob", epoch: FIRST_EPOCH, curve: "k1", secret: randomBytes(32) }));
        transit.set("signer", made.key);
        at(frame).epoch.presentEpoch("alice");
        expect(await finish(frame, "alice", made.message)).toBe(false);
        expect(kept(frame)).toEqual([]);
    });

    it("it is OF ANOTHER CHAIN than the one this frame is on", async () => {
        const own = await open(true);
        await signedIn(own, "alice", 0x2a);
        const frame = await open(false, OTHER_CHAIN);
        const request = await begin(frame, "alice");
        const sealed = await seal(own, request, "alice");
        expect(sealed).toBeDefined();
        expect(await finish(frame, "alice", sealed)).toBe(false);
        expect(kept(frame)).toEqual([]);
    });

    it("THE ACCOUNT WAS SIGNED OUT OF THIS BROWSER SINCE THE KEY WAS SEALED (its epoch has moved), or its epoch cannot be read here", async () => {
        const moved = await sealedFor("alice");
        at(moved.frame).epoch.raiseEpoch("alice");
        expect(await finish(moved.frame, "alice", moved.sealed)).toBe(false);
        expect(kept(moved.frame)).toEqual([]);

        const unread = await sealedFor("bob");
        for (const name of jar.names()) jar.remove(name);
        expect(await finish(unread.frame, "bob", unread.sealed)).toBe(false);
        expect(kept(unread.frame)).toEqual([]);
    });

    // ONE CASE FOR EACH EPOCH BEFORE AND EACH THING SINCE. Every one of them opens three or four documents of the
    // host, each with the page's modules loaded anew (`open`), as the cases beside them do.
    describe("THE ACCOUNT'S EPOCH WAS BEGUN ANEW SINCE THE KEY WAS SEALED, ITS COOKIE HAVING GONE (../enter/epoch.ts; gofractally/psibase#3454), whatever epoch the key was kept and sealed at, UNDER THE ONE THAT IS BEGUN OR ABOVE IT: the epoch begun is the clock's, by an asking of the present epoch and by a raise, and the frame keeps nothing of what was sealed (a carried key is kept only at the very epoch it was sealed at: ../keystore.ts `keptStands`). With the cookie as it was, the frame keeps the key at the epoch it was sealed at", () => {
        const COOKIE = "__Host-VE-alice";
        const clock = (ms: number) => vi.spyOn(Date, "now").mockReturnValue(ms);
        /**
         * The epoch alice has as her key is kept and sealed, each with how it came to be (`by`: a document of the
         * host). UNDER THE ONE THE CLOCK BEGINS ANEW: a small number, written by hand; one begun at the clock a minute
         * before and raised three times. ABOVE IT: one begun while the clock was a minute ahead (it was set back
         * since); one begun at this very second and raised three times (the raises outran the clock's seconds).
         */
        const BEFORE: [name: string, epoch: number, come: (by: Place) => void][] = [
            ...[1, 2, 7].map((small): [string, number, () => void] => [`${small}, a small number`, small, () => jar.rewrite(COOKIE, String(small))]),
            [
                "one begun at the clock a minute before and raised three times",
                FIRST_EPOCH - 55,
                (by) => {
                    clock(CLOCK_MS - 60_000);
                    by.epoch.presentEpoch("alice");
                    for (let raise = 0; raise < 3; ++raise) by.epoch.raiseEpoch("alice");
                },
            ],
            [
                "one begun while the clock was a minute ahead",
                FIRST_EPOCH + 60,
                (by) => {
                    clock(CLOCK_MS + 60_000);
                    by.epoch.presentEpoch("alice");
                },
            ],
            [
                "one begun at this very second and raised three times",
                FIRST_EPOCH + 5,
                (by) => {
                    by.epoch.presentEpoch("alice");
                    for (let raise = 0; raise < 3; ++raise) by.epoch.raiseEpoch("alice");
                },
            ],
        ];
        /** What becomes of her cookie between the sealing and the frame's keeping, each with the epoch that is begun then (none: hers is as it was). */
        const SINCE = [
            ["nothing: the cookie is as it was", undefined, undefined],
            ["it went, and her present epoch was asked", (by: Place) => void by.epoch.presentEpoch("alice"), FIRST_EPOCH],
            ["it went, and she was signed out", (by: Place) => void by.epoch.raiseEpoch("alice"), RAISED_FIRST],
        ] as const;
        // (Each case has the jar and the clock every case of this file begins with: `beforeEach`.)
        for (const [name, then, come] of BEFORE)
            for (const [since, anew, begun] of SINCE)
                it(`HER EPOCH AS THE KEY WAS SEALED: ${name}. HER COOKIE SINCE: ${since}. ${anew ? "The frame keeps nothing" : "The frame keeps the key, at that epoch"}`, async () => {
                    come(await open(false));
                    const { frame, key, sealed } = await sealedFor("alice");
                    if (anew) {
                        jar.remove(COOKIE);
                        clock(CLOCK_MS);
                        anew(await open(false));
                    }
                    const answered = await finish(frame, "alice", sealed);
                    expect({ epochNow: jar.value(COOKIE), answered, keeps: kept(frame).map((row) => ({ account: row.account, epoch: row.epoch, sealedKey: row.key === idOfPrivate(key) })) }).toEqual({
                        epochNow: String(begun ?? then),
                        answered: !anew,
                        keeps: anew ? [] : [{ account: "alice", epoch: then, sealedKey: true }],
                    });
                });
    });

    it("THE ACCOUNT WAS SIGNED OUT BETWEEN THE FRAME'S LOOK AT ITS EPOCH AND ITS WRITE OF THE KEY (told to a frame of the vault's under another site's page, as the key's row is about to be read for the write): THE EPOCH IS ASKED AGAIN RIGHT AFTER THE WRITE, the key just written is taken away again, and the frame answers that it kept nothing", async () => {
        const { frame, sealed } = await sealedFor("alice");
        const elsewhere = await open(false);
        let landed = 0;
        frame.reads = (id) => {
            if (id.startsWith("key:") && landed++ === 0) elsewhere.epoch.raiseEpoch("alice");
        };
        const said = await finish(frame, "alice", sealed);
        frame.reads = undefined;
        expect({ landed: landed > 0, epochNow: jar.value("__Host-VE-alice"), said, kept: kept(frame) }).toEqual({ landed: true, epochNow: String(RAISED_FIRST), said: false, kept: [] });
    });

    it("ONCE: the same sealed text a second time, and a second key sealed to the request that was answered", async () => {
        const { own, frame, request, sealed } = await sealedFor("alice");
        expect(await finish(frame, "alice", sealed)).toBe(true);
        at(frame);
        for (const id of [...frame.rows.keys()].filter((id) => id.startsWith("key:"))) frame.rows.delete(id);
        expect(await finish(frame, "alice", sealed)).toBe(false);
        const again = await seal(own, request, "alice");
        expect(transit.has("signer")).toBe(true);
        expect(await finish(frame, "alice", again)).toBe(false);
        expect(kept(frame)).toEqual([]);
    });

    it("the node holds no one-time key for it (it was taken, or its two minutes are over)", async () => {
        const { frame, sealed } = await sealedFor("alice");
        transit.clear();
        expect(await finish(frame, "alice", sealed)).toBe(false);
        expect(kept(frame)).toEqual([]);
    });

    it("the frame's request is more than ten minutes old", async () => {
        const { frame, sealed } = await sealedFor("alice");
        const made = Date.now();
        vi.spyOn(Date, "now").mockReturnValue(made + 10 * 60 * 1000 + 1000);
        expect(await finish(frame, "alice", sealed)).toBe(false);
        expect(kept(frame)).toEqual([]);
    });

    it("what was sealed AS SOMETHING ELSE (under a grant's purpose) to the frame's request, though it reads as a key of the account's", async () => {
        const own = await open(true);
        const frame = await open(false);
        const request = frame.transport.decodeRequest(await begin(frame, "alice"))!;
        const { sealFor, encodeCarriedKey } = own.transport;
        const made = await sealFor(request, "grant", "alice", encodeCarriedKey({ chainId: CHAIN, account: "alice", epoch: FIRST_EPOCH, curve: "k1", secret: randomBytes(32) }));
        transit.set("signer", made.key);
        at(frame).epoch.presentEpoch("alice");
        expect(await finish(frame, "alice", made.message)).toBe(false);
        expect(kept(frame)).toEqual([]);
    });
});
