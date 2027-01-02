// @vitest-environment node
// SIGNING AN ACCOUNT OUT OF THIS BROWSER LOCKS ITS VAULT HERE (gofractally/psibase#3453; keystore.ts `signedOutHere`).
//
// "It stays unlocked until you lock it or sign out" (page.ts), and the vault's design says so (gofractally/
// psibase#2334, section 8: locking, signing out and switching account clear the cache). Where the vault's frames see
// the vault's own storage, the frame that is told of a sign-out deleted the account's signing key itself and NOTHING
// CLOSED THE ACCOUNT'S VAULT: a page of the vault locks a vault when it finds a key of the account that no longer
// stands (keystore.ts `forgetStaleKeys`), and the key was gone already. The vault stayed open for whoever sat down at
// the browser next: what the account had sealed in its apps was opened, its keys in apps signed, and a passkey that
// was not the vault's was given a wrapper of its own (session.ts `openWith`: an open vault takes a new passkey).
//
// WHAT IS HELD HERE IS HELD AT THE VAULT'S OWN TWO DOORS: the passkey door (passkey/ops.ts `passkeyOp`, which the
// frame's page answers to the supervisor's own page alone) and the key store's (answer.ts `answer`, as the frame's
// worker answers the supervisor's `host` service). An account is signed in as the sign-in page does it (the passkey
// used once, `pk/adopt`) and signed out by each of the two sign-outs.
//
// DOCUMENTS OF ONE HOST, as in passkey/brought-key.test.ts: the vault's own page and frames of it, each with the real
// store over a stand-in for the browser's databases and with its modules loaded anew. They share what one host's
// documents share: the node and the cookies. A frame shares a page's storage where it is given it.
//
// A STORE THAT FAILS: the stand-in can be made to fail at one operation on one kind of id (`failing`), every time it
// is asked that or the first time only, as a browser's store ends a transaction with an error and leaves the row as
// it was. Each of the sign-out's three steps is tried
// whatever became of the others, each vault under the name among them; and what the sign-in page's sign-out does
// around the three (the account's epoch raised before them; after them the waiting key request dropped and the node
// asked to end the host's session) is done whatever became of them (the two sections before the last). For the
// epoch, the browser can be made not to keep a cookie a script writes, or to refuse the write with an error (`jar`).
// (Why the epoch is raised first: unlock-apart.test.ts, its last section.)
//
// THE NODE, as the host's documents reach it, is a stand-in that notes what it is asked and keeps what is in transit
// for the host (`transit`): the sign-in page's sign-out has it end that (the section "THE SIGN-IN PAGE'S SIGN-OUT ENDS
// WHAT IS IN TRANSIT"). THE DOCK'S SIGN-OUT ASKS THE NODE IN ITS FRAME'S PAGE, as the request comes and before the
// worker is told (frame.ts): that is held where the page is run (frame.test.ts). What is told here is what comes
// after it, the worker's part and the page's own road, and of the node it is read here that NEITHER ASKS IT ANYTHING.
//
// HELD ELSEWHERE, and not said twice here: an open vault takes a new passkey at that passkey's first use, and a locked
// one refuses it (portable.test.ts, "more than one passkey"); the holder's own Lock (own-keys.test.ts, "use nothing of
// a vault that is locked").
import { bytesToHex, hexToBytes, utf8ToBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { CLOCK_MS, FIRST_EPOCH, type Jar, RAISED_FIRST, type Stored, fakeIndexedDB, fakeJar, rowsOf } from "./browser.testkit";
import { accountNumber } from "./derive";
import { DOCK_APP, leftDockAs } from "./enter/dock";
import type { KeyStoreOp } from "./keystore";
import { type PrivateKey, publicSpki, signedBy } from "./keystore-codec";
import { activeSecret, exportedKeyPem, rootOfSeed, seedOf, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import type { Adopted } from "./passkey/wire";
import type { VaultRecord } from "./store";
import { openVault } from "./vault.testkit";
import { overWire } from "./wire.testkit";

const CHAIN = new Uint8Array(32).fill(7);
/** Another chain's id: the host was moved to a new chain, and what the browser kept for the old one is still in it. */
const OTHER_CHAIN = new Uint8Array(32).fill(8);
/** The name of the database the vault's records are in (store.ts). */
const VAULT_DB = "psibase-vault";

/** What a browser keeps for the vault's host in ONE storage: its databases, by name. */
type Kept = Stored;
/** What the browser's store is made to fail at: `op` on a row whose id begins with `id`. `once`: the first time it is asked that, and not again. */
type Failing = { op: "delete" | "put"; id: string; once?: true };
/** Where the store fails, for one test. As the browser's: the transaction ends with an error and the row is as it was. */
let failing: Failing[];
/** What a transaction that was made to fail ends with: it says which. */
const storeFailed = (at: Failing) => `the store failed: ${at.op} ${at.id}`;
/** The browser's databases over `kept` (the stand-in the vault's tests share, browser.testkit.ts), failing where `failing` says. */
const databases = (kept: Kept) =>
    fakeIndexedDB(kept, (op, id) => {
        const at = failing.find((f) => f.op === op && id.startsWith(f.id));
        if (at?.once) failing = failing.filter((f) => f !== at);
        return at && new Error(storeFailed(at));
    });

/** One document of the vault's host. */
interface Place {
    kept: Kept;
    window: Record<string, unknown>;
    ops: typeof import("./passkey/ops");
    passkey: typeof import("./passkey/passkey");
    answer: typeof import("./answer");
    keystore: typeof import("./keystore");
    session: typeof import("./session");
    store: typeof import("./store");
    epoch: typeof import("./enter/epoch");
    grants: typeof import("./enter/kept");
}

/**
 * What one host's documents share: the cookies, in the jar the vault's tests share (browser.testkit.ts), WHICH TAKES A
 * COOKIE OUT at a write with Max-Age=0 as a browser does: a sign-out removes cookies (enter/epoch.ts `raiseEpoch`) and
 * answers by what is left. What the browser does with a cookie a script writes is the jar's `refuses`: it keeps it
 * (`"nothing"`); leaves it unwritten and says nothing (`"writes"`); or refuses the write with an error (`"throws"`).
 */
let jar: Jar;
/** The chain the node says this is, to a document that asks it. */
let node: Uint8Array;
/** The node cannot be reached: every request fails as a browser's does off-line. */
let offline: boolean;
/** Everything that was asked of the node, reached or not. */
let asked: string[];
/**
 * What the node keeps in transit for the vault's host, by slot (transit.ts: `login/notes`). A slot is taken once, and
 * ALL OF THEM END where the node ends the host's session (`POST /common/end-session`), as the node's own route has it.
 */
let transit: Map<string, string>;

/** Everything that follows runs in `place`: its window and its databases are the ones found. */
const at = (place: Place): Place => {
    (globalThis as { indexedDB?: unknown }).indexedDB = databases(place.kept);
    vi.stubGlobal("window", place.window);
    return place;
};

/**
 * A document of the vault's host, its modules loaded anew: the vault's own page (`"own"`), which leaves its mark in
 * its storage as it starts (own-page.ts), or a frame of the vault's under another origin's page (`"frame"`). A frame's
 * storage is its own (the browser keeps it apart) unless `kept` is given: then it is the storage of the document that
 * has it, and where that is the vault's own page the frame finds the page's mark there (place.ts).
 */
const open = async (kind: "own" | "frame", kept: Kept = new Map()): Promise<Place> => {
    const window: Record<string, unknown> = {};
    window.top = kind === "own" ? window : {};
    vi.resetModules();
    const place = { kept, window } as Place;
    at(place);
    place.ops = await import("./passkey/ops");
    place.passkey = await import("./passkey/passkey");
    place.answer = await import("./answer");
    place.keystore = await import("./keystore");
    place.session = await import("./session");
    place.store = await import("./store");
    place.epoch = await import("./enter/epoch");
    place.grants = await import("./enter/kept");
    if (kind === "own") await place.store.markOwnPage();
    return place;
};

beforeEach(() => {
    node = CHAIN;
    offline = false;
    asked = [];
    transit = new Map();
    failing = [];
    jar = fakeJar();
    vi.stubGlobal("document", jar.document());
    // (The device's clock: an epoch that is begun where the account has none is `FIRST_EPOCH` by it.)
    vi.spyOn(Date, "now").mockReturnValue(CLOCK_MS);
    vi.stubGlobal("fetch", async (url: string, init?: RequestInit) => {
        asked.push(`${init?.method ?? "GET"} ${url}`);
        if (offline) throw new TypeError("Failed to fetch");
        if (url === "/common/chainid") return new Response(JSON.stringify(bytesToHex(node)));
        if (url === "/common/end-session" && init?.method === "POST") {
            transit.clear();
            return new Response("");
        }
        const slot = init?.method === "POST" ? /^\/common\/transit\/(.+)\/take$/.exec(url)?.[1] : undefined;
        const waiting = slot === undefined ? undefined : transit.get(slot);
        if (slot === undefined || waiting === undefined) return new Response("", { status: 404 });
        transit.delete(slot);
        return new Response(waiting);
    });
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

const ACCOUNT = "alice";
/** The passkey the account's vault here is made with, and another one (the account was recovered with it). */
const PASSKEY = 0x2a;
const NEW_PASSKEY = 0x2b;
/** The account's signing key as the passkey `secret` makes it, its keys' numbers being an account's first. */
const signingKey = (secret: number, account = ACCOUNT): PrivateKey => ({
    curve: "k1",
    secret: activeSecret(CHAIN, rootOfSeed(CHAIN, seedOf(CHAIN, new Uint8Array(32).fill(secret))), accountNumber(account), 0n, 0n),
});

/**
 * THE ACCOUNT IS SIGNED IN WITH A PASSKEY, as the sign-in page does it through the frame of the vault's under it: the
 * passkey is used ONCE (what it unlocked is held under a handle), and the vault takes the account in by that handle
 * (`pk/adopt`). What the vault says became of the account's vault.
 */
const signIn = async (place: Place, secret: number, account = ACCOUNT): Promise<Adopted["vault"]> => {
    at(place);
    const used = { credentialId: new Uint8Array(16).fill(secret), secret: new Uint8Array(32).fill(secret), secretIs: "answer" as const };
    const { handle } = await place.ops.holdAndDescribe(await place.passkey.unlockWith(used));
    return ((await place.ops.passkeyOp({ op: "pk/adopt", handle, account, ownerSeq: "0", activeSeq: "0" })) as Adopted).vault;
};
/**
 * What the plugins' key store is asked, as the frame's worker answers the supervisor's `host` service, with the accounts' epochs as the frame's page reads them at that moment (frame.ts).
 * (The message carries bytes; what is written and compared here is their hex: wire.testkit.ts.)
 */
const host = (place: Place, request: Record<string, unknown>) => overWire((sent) => at(place).answer.answer("host", "host", sent as never, place.epoch.epochs()))(request);
/** The code `run` was refused with; nothing where it was answered. A failure with no code is the test's own. */
const refusal = (run: Promise<unknown>): Promise<string | undefined> =>
    run.then(
        () => undefined,
        (e) => {
            const code = (e as { code?: unknown }).code;
            if (typeof code !== "string") throw e;
            return code;
        },
    );
const DIGEST = "11".repeat(32);
const NOTE = bytesToHex(utf8ToBytes("note/1"));
/** Whether the key store signs with the key kept under `key`'s public key (`ks/sign`) and what it answers is that key's signature: true, or the code it refused with. */
const signs = (place: Place, key: PrivateKey): Promise<true | string> =>
    host(place, { op: "ks/sign", digest: DIGEST, publicKey: bytesToHex(publicSpki(key)) }).then(
        (said) => signedBy(key, hexToBytes(DIGEST), hexToBytes((said as { signature: string }).signature)) || "not that key's signature",
        (e) => {
            const code = (e as { code?: unknown }).code;
            if (typeof code !== "string") throw e;
            return code;
        },
    );
/** `account` seals something of an app's (`ks/seal`). With it: what the vault opens it to (`ks/open`), or the code it refuses with; and the code the account's key in that app refuses to sign with (`ks/app-sign`), nothing where it signs. */
const inApp = async (place: Place, account = ACCOUNT) => {
    const sealed = ((await host(place, { op: "ks/seal", account, app: "notes", name: "preferences", data: bytesToHex(utf8ToBytes("dark")) })) as { sealed: string }).sealed;
    return {
        opened: (): Promise<string> =>
            host(place, { op: "ks/open", account, app: "notes", name: "preferences", sealed }).then(
                (said) => `opened: ${new TextDecoder().decode(hexToBytes((said as { data: string }).data))}`,
                (e) => {
                    const code = (e as { code?: unknown }).code;
                    if (typeof code !== "string") throw e;
                    return code;
                },
            ),
        refusesToSign: () => refusal(host(place, { op: "ks/app-sign", account, app: "notes", items: [{ digest: DIGEST, context: NOTE }] })),
    };
};
/** Whether `account`'s vault is open, asked in the vault's own storage as its pages ask. */
const vault = (place: Place, account = ACCOUNT) => at(place).session.ownStateOf(account);
/** The account's vault on this chain as its storage keeps it. */
const record = (place: Place) => rowsOf(place.kept, VAULT_DB, "vaults").get(`${bytesToHex(CHAIN)}:${ACCOUNT}`) as VaultRecord;
/** A page of the vault starts in `place` (own-page.ts): the accounts whose kept key it took. */
const pageStarts = (place: Place) => at(place).keystore.forgetStaleKeys(place.epoch.epochs());
/**
 * THE SAME NAME'S VAULT FOR ANOTHER CHAIN, open, in `own`'s storage (the host was moved to a new chain and what the
 * browser kept for the old one is still in it): made in a document of this storage that the node told the other id.
 * That document, which goes on asking after that chain's vault.
 */
const vaultOfOtherChain = async (own: Place): Promise<Place> => {
    node = OTHER_CHAIN;
    const moved = await open("own", own.kept);
    const n = accountNumber(ACCOUNT);
    const root = rootOfSeed(OTHER_CHAIN, seedOf(OTHER_CHAIN, new Uint8Array(32).fill(PASSKEY)));
    // (A first vault: its passkey was found to be the account's.)
    await openVault(moved.session, moved.store, ACCOUNT, vaultWrapKey(OTHER_CHAIN, root, n), new Uint8Array(16).fill(PASSKEY), { derived: vaultSecretOf(OTHER_CHAIN, root, n), foundOwn: true });
    node = CHAIN;
    return moved;
};
/** What `run` ended with: "answered", or the failure's words. */
const ending = (run: Promise<unknown>): Promise<string> =>
    run.then(
        () => "answered",
        (e: unknown) => (e instanceof Error ? e.message : String(e)),
    );

/**
 * "Sign out" in the dock, told to a frame of the vault's under the dock's pages, FROM WHERE THE FRAME'S PAGE HAS RAISED
 * THE ACCOUNT'S EPOCH (frame.ts; the raise is made here as the page makes it): its worker is told (`ks/left`). What the
 * page asks of the node before that is not played here: see the top of this file.
 */
const dockSignOut = (told: Place) => {
    at(told);
    const request = { op: "ks/left", app: DOCK_APP, account: ACCOUNT };
    if (leftDockAs(request)) told.epoch.raiseEpoch(ACCOUNT);
    return host(told, request);
};
/** "Sign out of this browser" on the sign-in page, told to the frame of the vault's under it (`pk/forget-account`). */
const pageSignOut = (told: Place) => at(told).ops.passkeyOp({ op: "pk/forget-account", account: ACCOUNT });
/** What the sign-in page's sign-out asks of the node for itself, once: to end the host's session, which ends what is in transit at the host (transit.ts `endInTransit`). */
const ENDS_SESSION = ["POST /common/end-session"];
/**
 * The two sign-outs, each with WHAT IT ASKS OF THE NODE AS IT IS TOLD HERE: the dock's, nothing (its frame's page asked
 * before the worker was told, which is not played here); the sign-in page's, to end the host's session, once.
 */
const SIGN_OUTS = [
    ['"Sign out" IN THE DOCK (`ks/left` with the account)', dockSignOut, []],
    ['"Sign out of this browser" ON THE SIGN-IN PAGE (`pk/forget-account`)', pageSignOut, ENDS_SESSION],
] as const;
/** The dock's sign-out as the frame's page does it itself where its worker failed (frame.ts), from where the page has raised the account's epoch: the passkey operations' script takes the road the worker takes (keystore.ts `leftDockHere`). */
const dockSignOutByPage = (told: Place) => {
    at(told);
    told.epoch.raiseEpoch(ACCOUNT);
    return told.keystore.leftDockHere(ACCOUNT);
};
/** The dock's sign-out on each of its two roads, with what it is answered where nothing fails and `dropped` grants went for the vault secret they carry. */
const DOCK_ROADS = [
    ["the worker's (`ks/left`)", dockSignOut, (dropped: number): unknown => ({ dropped, forgot: ACCOUNT })],
    ["the page's own, its worker having failed (`leftDockHere`)", dockSignOutByPage, (dropped: number): unknown => dropped],
] as const;

describe("STORAGE SHARED (the vault's frames see the vault's own storage): the frame that is told of a sign-out LOCKS THE ACCOUNT'S VAULT, at once", () => {
    /**
     * ONE STORAGE: the vault's own page, and frames of the vault's under other origins' pages, which find the page's
     * mark. The account signs in with its passkey (the frame under the sign-in page) and seals something of an app's;
     * `out` is told to another frame. No page of the vault starts after it.
     */
    const signedOut = async (out: (told: Place) => Promise<unknown>) => {
        const own = await open("own");
        const under = await open("frame", own.kept);
        expect(await signIn(under, PASSKEY), "the vault is made with the passkey").toBe("created");
        const notes = await inApp(under);
        expect({ vault: await vault(own), opened: await notes.opened(), refusesToSign: await notes.refusesToSign() }, "before the sign-out").toEqual({ vault: "unlocked", opened: "opened: dark", refusesToSign: undefined });
        await out(await open("frame", own.kept));
        return { own, notes };
    };

    for (const [name, out, asks] of SIGN_OUTS) {
        it(`${name}: the account's vault is NOT open`, async () => {
            const { own } = await signedOut(out);
            expect(await vault(own)).toBe("locked");
        });

        it(`${name}: what the account sealed in an app is NOT opened`, async () => {
            const { notes } = await signedOut(out);
            expect(await notes.opened()).toBe("locked");
        });

        it(`${name}: NOTHING is signed with the account's key in an app`, async () => {
            const { notes } = await signedOut(out);
            expect(await notes.refusesToSign()).toBe("locked");
        });

        it(`${name}: ANOTHER ACCOUNT'S VAULT, open before, is open after: what it sealed is opened and its signing key signs`, async () => {
            const own = await open("own");
            const under = await open("frame", own.kept);
            await signIn(under, PASSKEY);
            await signIn(under, 0x3b, "bob");
            const bobs = await inApp(under, "bob");
            await out(await open("frame", own.kept));
            expect({ alice: await vault(own), bob: await vault(own, "bob"), opened: await bobs.opened(), signs: await signs(under, signingKey(0x3b, "bob")) }).toEqual({
                alice: "locked",
                bob: "unlocked",
                opened: "opened: dark",
                signs: true,
            });
        });

        it(`${name}, THEN THE SAME PASSKEY COMES BACK IN: its one use opens the vault again (the vault says "unlocked" to the sign-in itself), and what the account had sealed is opened as before. The lock was not its holder's: no time of a lock is written on the vault`, async () => {
            const { own, notes } = await signedOut(out);
            // (Read where what a passkey unlocked is weighed against the time of the holder's lock: enter/page.ts.)
            expect(record(own).lockedAt).toBeUndefined();
            expect(await signIn(await open("frame", own.kept), PASSKEY)).toBe("unlocked");
            expect({ vault: await vault(own), opened: await notes.opened() }).toEqual({ vault: "unlocked", opened: "opened: dark" });
        });

        it(`${name}, THEN A PASSKEY THAT IS NOT THE VAULT'S (the account was recovered with a new one): it is handed nothing of the vault. The vault says "wrong-passkey" and is given no wrapper for it, its record is byte for byte what it was, and the account's new signing key is kept apart from the vault and signs`, async () => {
            const { own } = await signedOut(out);
            const before = structuredClone(record(own));
            const under = await open("frame", own.kept);
            expect({ said: await signIn(under, NEW_PASSKEY), wrappers: record(own).wrappers.length, vault: await vault(own) }).toEqual({ said: "wrong-passkey", wrappers: 1, vault: "locked" });
            expect(record(own)).toStrictEqual(before);
            expect(await signs(under, signingKey(NEW_PASSKEY))).toBe(true);
        });

        it(`${name}, THEN A KEY FILE OF THE ACCOUNT'S SIGNING KEY is brought in (\`pk/keep-brought\`): the key signs, and the account's vault STAYS LOCKED: what it sealed in an app is not opened`, async () => {
            const { own, notes } = await signedOut(out);
            const under = await open("frame", own.kept);
            const key = signingKey(PASSKEY);
            await at(under).ops.passkeyOp({ op: "pk/keep-brought", account: ACCOUNT, privateKey: exportedKeyPem(key.secret) });
            expect({ signs: await signs(under, key), vault: await vault(own), opened: await notes.opened() }).toEqual({ signs: true, vault: "locked", opened: "locked" });
        });

        it(`${name}, WITH NO NETWORK AT ALL, told to a frame that was loaded without it: the account's vault is locked, and so is one kept under the account's name for ANOTHER CHAIN (the host was moved to a new one). The node is not asked which chain this is: all that is asked of it is what the sign-out asks as it is told here (${asks.length ? "to end the host's session, once, and that the node is not reached fails nothing" : "nothing"})`, async () => {
            const own = await open("own");
            await signIn(await open("frame", own.kept), PASSKEY);
            const moved = await vaultOfOtherChain(own);
            expect([await vault(own), await vault(moved)], "before the sign-out").toEqual(["unlocked", "unlocked"]);
            offline = true;
            asked = [];
            await out(await open("frame", own.kept));
            expect(asked).toEqual(asks);
            offline = false;
            expect([await vault(own), await vault(moved)]).toEqual(["locked", "locked"]);
        });
    }
});

/** Every row of the vault's database in `place`'s storage, by its id. */
const rows = (place: Place) => rowsOf(place.kept, VAULT_DB, "vaults");

describe("ONLY A VAULT IS FOUND UNDER AN ACCOUNT'S NAME (store.ts `vaultIdsOf`: a vault's id is a chain's id in hex, then the name)", () => {
    it("a record of another kind is not named, whatever its id ends with or is, and neither sign-out changes a byte of it", async () => {
        const own = await open("own");
        await signIn(await open("frame", own.kept), PASSKEY);
        // A RECORD OF ANOTHER KIND, ITS ID ENDING WITH THE ACCOUNT'S NAME, after a word that is no chain's id. No code of
        // the vault's keeps one of that form today (every other kind's id has more after its word, or is one word), so
        // it is put by the store's own door. It holds what a lock takes from a vault: a lock that reached it would show.
        const other = { id: `note:${ACCOUNT}`, cache: { iv: new Uint8Array(12).fill(1), data: new Uint8Array(4).fill(2) } };
        await at(own).store.putRecord(structuredClone(other));
        // AND ONE THE VAULT'S OWN CODE KEEPS: the mark its page leaves (store.ts `markOwnPage`), whose whole id is a name
        // an account can have.
        expect(rows(own).has("own-page"), "the page's mark is kept under that id").toBe(true);
        const named = { underTheName: await own.store.vaultIdsOf(ACCOUNT), underTheMarksId: await own.store.vaultIdsOf("own-page") };
        // (That record after each of the two sign-outs, one after the other.)
        const after: unknown[] = [];
        for (const [, out] of SIGN_OUTS) {
            await out(await open("frame", own.kept));
            after.push(structuredClone(rows(own).get(other.id)));
        }
        expect({ named, after }).toStrictEqual({ named: { underTheName: [`${bytesToHex(CHAIN)}:${ACCOUNT}`], underTheMarksId: [] }, after: [other, other] });
    });
});

describe("A STEP OF THE SIGN-OUT THAT FAILS DOES NOT LEAVE THE OTHERS UNDONE (keystore.ts `signedOutHere`): each of the three is tried whatever became of the others, and the sign-out fails with the first failure once all three were", () => {
    const KEY = { op: "delete", id: "key:" } as const;
    const GRANT = { op: "delete", id: "grant:" } as const;
    const LOCK = { op: "put", id: `${bytesToHex(CHAIN)}:` } as const;
    /**
     * ONE STORAGE THAT HOLDS ALL THREE THINGS OF THE ACCOUNT: its signing key and its vault (it signed in with its
     * passkey), and a grant, kept by the code a frame of the vault's keeps one with (enter/kept.ts). `out` is told to a
     * frame WHILE THE STORE FAILS at `where`. What the sign-out ended with (the failure's words), and what is left.
     */
    const signedOutWhile = async (out: (told: Place) => Promise<unknown>, where: readonly Failing[]) => {
        const own = await open("own");
        const under = await open("frame", own.kept);
        await signIn(under, PASSKEY);
        await at(under).grants.keepGrant({
            chainId: CHAIN,
            account: ACCOUNT,
            app: "notes",
            epoch: 0,
            time: 0,
            partitionSecret: new Uint8Array(32).fill(1),
            signingKey: signingKey(PASSKEY),
            serviceSecret: new Uint8Array(32).fill(2),
            settingsKey: new Uint8Array(32).fill(3),
            imported: {},
            erasable: {},
        });
        /** What the storage holds of the account now: a signing key, a grant, and whether its vault is open. */
        const holds = async () => {
            const ids = [...rows(own).keys()];
            return { key: ids.some((id) => id.startsWith("key:")), grant: ids.some((id) => id.startsWith("grant:")), vault: await vault(own) };
        };
        expect(await holds(), "before the sign-out").toEqual({ key: true, grant: true, vault: "unlocked" });
        const told = await open("frame", own.kept);
        failing = [...where];
        const ended = await ending(out(told));
        failing = [];
        return { under, said: { ended, ...(await holds()) } };
    };

    for (const [name, out] of SIGN_OUTS) {
        it(`${name}, THE KEY'S DELETION FAILS: the vault is locked and the grant is gone all the same, the key that could not be deleted signs nothing, and the sign-out fails with that failure`, async () => {
            const { under, said } = await signedOutWhile(out, [KEY]);
            expect({ ...said, signs: await signs(under, signingKey(PASSKEY)) }).toEqual({ ended: storeFailed(KEY), key: true, grant: false, vault: "locked", signs: "locked" });
        });

        it(`${name}, THE GRANT'S DELETION FAILS: the key is gone and the vault is locked all the same, and the sign-out fails with that failure`, async () => {
            expect((await signedOutWhile(out, [GRANT])).said).toEqual({ ended: storeFailed(GRANT), key: false, grant: true, vault: "locked" });
        });

        it(`${name}, THE LOCK'S SAVE FAILS: the key and the grant are gone all the same, and the sign-out fails with that failure`, async () => {
            expect((await signedOutWhile(out, [LOCK])).said).toEqual({ ended: storeFailed(LOCK), key: false, grant: false, vault: "unlocked" });
        });

        it(`${name}, THE KEY'S DELETION AND THE LOCK'S SAVE BOTH FAIL: the grant is gone all the same, and the sign-out fails with the FIRST of the two failures`, async () => {
            expect((await signedOutWhile(out, [KEY, LOCK])).said).toEqual({ ended: storeFailed(KEY), key: true, grant: false, vault: "unlocked" });
        });

        it(`${name}, THE LOCK'S SAVE OF ONE VAULT FAILS, and the same name has a vault for ANOTHER CHAIN here: that one is locked all the same, and the sign-out fails with that failure`, async () => {
            const own = await open("own");
            await signIn(await open("frame", own.kept), PASSKEY);
            const moved = await vaultOfOtherChain(own);
            // (This chain's vault is the first of the two under the name: the one whose lock fails.)
            expect(await own.store.vaultIdsOf(ACCOUNT), "the two vaults under the name, in the order they are locked").toEqual([`${bytesToHex(CHAIN)}:${ACCOUNT}`, `${bytesToHex(OTHER_CHAIN)}:${ACCOUNT}`]);
            expect([await vault(own), await vault(moved)], "before the sign-out").toEqual(["unlocked", "unlocked"]);
            const told = await open("frame", own.kept);
            failing = [LOCK];
            const ended = await ending(out(told));
            failing = [];
            expect({ ended, thisChains: await vault(own), otherChains: await vault(moved) }).toEqual({ ended: storeFailed(LOCK), thisChains: "unlocked", otherChains: "locked" });
        });
    }
});

describe("WITHIN A STEP, EACH RECORD OF THE ACCOUNT'S IS TRIED WHATEVER BECAME OF THE OTHERS: each key record kept for it (keystore.ts `forgetAccountKey`) and each grant kept for it (enter/kept.ts `dropGrant`). One that the store fails at stays, the rest go, and the sign-out fails with the first failure once all were tried", () => {
    /**
     * A FRAME IN STORAGE OF ITS OWN THAT KEEPS TWO KEY RECORDS OF THE ACCOUNT'S: its own signing key (it signed in there
     * with its passkey) and a key file's key that was brought in for it (`pk/keep-brought`). `out` is told to it WHILE
     * THE STORE FAILS where the records `fails` names are taken out: the first and the second AS THE STORE LISTS THEM,
     * which is the order they are tried in. What it ended with (the store's failure by which record it was at, not by
     * the record's id), and which of the two are left.
     */
    const signedOutOfTwoKeys = async (out: (told: Place) => Promise<unknown>, fails: readonly ("first" | "second")[]) => {
        const frame = await open("frame");
        await signIn(frame, PASSKEY);
        await at(frame).ops.passkeyOp({ op: "pk/keep-brought", account: ACCOUNT, privateKey: exportedKeyPem(new Uint8Array(32).fill(9)) });
        const listed = await at(frame).store.idsWith("key:");
        expect(listed.length, "the two key records").toBe(2);
        const where = fails.map((which) => ({ op: "delete", id: listed[which === "first" ? 0 : 1] }) as const);
        failing = [...where];
        const ended = await ending(out(frame));
        failing = [];
        const nth = where.map(storeFailed).indexOf(ended);
        return {
            ended: nth < 0 ? ended : `the store's failure at the ${fails[nth]}`,
            left: [...rows(frame).keys()].filter((id) => id.startsWith("key:")).map((id) => (id === listed[0] ? "first" : id === listed[1] ? "second" : "another")),
        };
    };
    /** Where the store fails as a grant for this chain is taken out, and one for the other chain. */
    const THIS_CHAINS = { op: "delete", id: `grant:${bytesToHex(CHAIN)}:` } as const;
    const OTHER_CHAINS = { op: "delete", id: `grant:${bytesToHex(OTHER_CHAIN)}:` } as const;
    /**
     * A FRAME IN STORAGE OF ITS OWN THAT KEEPS A GRANT OF THE ACCOUNT'S FOR EACH OF TWO CHAINS (the host was moved to a
     * new chain, and what the browser kept for the old one is still in it), this chain's listed first. Neither carries
     * a vault secret: nothing but the account's own sign-out takes them. `out` is told to it WHILE THE STORE FAILS at
     * `where`. What it ended with, and which of the two are left.
     */
    const signedOutOfTwoChains = async (out: (told: Place) => Promise<unknown>, where: readonly Failing[]) => {
        const frame = await open("frame");
        await signIn(frame, PASSKEY);
        for (const chainId of [CHAIN, OTHER_CHAIN]) {
            await at(frame).grants.keepGrant({
                chainId,
                account: ACCOUNT,
                app: "notes",
                epoch: frame.epoch.presentEpoch(ACCOUNT),
                time: 0,
                partitionSecret: new Uint8Array(32).fill(1),
                signingKey: signingKey(PASSKEY),
                serviceSecret: new Uint8Array(32).fill(2),
                settingsKey: new Uint8Array(32).fill(3),
                imported: {},
                erasable: {},
            });
        }
        const left = () => [...rows(frame).keys()].filter((id) => id.startsWith("grant:")).map((id) => (id.startsWith(THIS_CHAINS.id) ? "this chain's" : "the other chain's"));
        expect(left(), "before the sign-out, as they are listed").toEqual(["this chain's", "the other chain's"]);
        failing = [...where];
        const ended = await ending(out(frame));
        failing = [];
        return { ended, left: left() };
    };

    for (const [name, out] of SIGN_OUTS) {
        it(`${name}, TWO KEY RECORDS ARE THE ACCOUNT'S AND THE STORE FAILS AT THE FIRST: the second is gone all the same, and the sign-out fails with that failure`, async () => {
            expect(await signedOutOfTwoKeys(out, ["first"])).toEqual({ ended: "the store's failure at the first", left: ["first"] });
        });

        it(`${name}, AND THE STORE FAILS AT BOTH KEY RECORDS: both stay, and the sign-out fails with the failure that came first`, async () => {
            expect(await signedOutOfTwoKeys(out, ["first", "second"])).toEqual({ ended: "the store's failure at the first", left: ["first", "second"] });
        });

        it(`${name}, THE ACCOUNT HAS A GRANT FOR EACH OF TWO CHAINS AND THE STORE FAILS AT THE FIRST: the second is gone all the same, and the sign-out fails with that failure`, async () => {
            expect(await signedOutOfTwoChains(out, [THIS_CHAINS])).toEqual({ ended: storeFailed(THIS_CHAINS), left: ["this chain's"] });
        });
    }

    // (ON THE SIGN-IN PAGE'S SIGN-OUT ALONE: on the dock's, told to a worker under an app's pages, the grants that no
    // longer stand are dropped before the road is taken, and the store's failure at the first of them is the request's
    // first whatever comes after it. That is held where the store fails at the account's own grant, below.)
    it(`${SIGN_OUTS[1][0]}, AND THE STORE FAILS AT BOTH GRANTS: both stay, and the sign-out fails with the failure that came first`, async () => {
        expect(await signedOutOfTwoChains(SIGN_OUTS[1][1], [THIS_CHAINS, OTHER_CHAINS])).toEqual({ ended: storeFailed(THIS_CHAINS), left: ["this chain's", "the other chain's"] });
    });
});

describe("THE SIGN-IN PAGE'S SIGN-OUT GOES ON AFTER A STEP THAT FAILS (passkey/ops.ts `pk/forget-account`): the account's epoch is raised before the three; after them the waiting key request is dropped and the node asked to end the host's session, each whatever became of what came before it; the sign-out fails once all were tried, with the first failure as they are handed on: the three's, then the request's, then the epoch's sentence (it is handed on last, though the raise is made first)", () => {
    const KEY = { op: "delete", id: "key:" } as const;
    const REQUEST = { op: "delete", id: "signer-key" } as const;
    /** What the browser says where it did not keep the raised epoch (passkey/ops.ts). */
    const NOT_RAISED = `This browser did not keep what the vault has to remember about ${ACCOUNT}: copies of its keys under other pages still stand.`;
    /**
     * A FRAME OF THE VAULT'S UNDER THE SIGN-IN PAGE WHOSE STORAGE IS ITS OWN (the browser keeps it apart). The account
     * signed in there with its passkey, so its signing key is kept in the frame's storage; and a request for the
     * account's key waits there, made as the frame makes one where the sign-in page says the account's login was just
     * refused for want of the key (`pk/key-begin`). The sign-in page's sign-out is told to it WHILE THE STORE FAILS at
     * `where` and the browser does with the epoch's cookie what `cookie` says. What the sign-out ended with (the
     * failure's words), what the frame's storage holds of the account after it, the account's epoch as the browser
     * reads, and what was asked of the node.
     */
    const signedOutWhile = async (where: readonly Failing[], cookie: Jar["refuses"] = "nothing") => {
        const frame = await open("frame");
        await signIn(frame, PASSKEY);
        await at(frame).ops.passkeyOp({ op: "pk/key-begin", account: ACCOUNT, refused: true });
        const holds = () => {
            const ids = [...rows(frame).keys()];
            return { key: ids.some((id) => id.startsWith("key:")), request: ids.includes("signer-key"), epoch: frame.epoch.epochs()[ACCOUNT] };
        };
        expect(holds(), "before the sign-out").toEqual({ key: true, request: true, epoch: FIRST_EPOCH });
        failing = [...where];
        jar.refuses = cookie;
        asked = [];
        const ended = await ending(pageSignOut(frame));
        failing = [];
        jar.refuses = "nothing";
        return { ended, ...holds(), asked };
    };

    it("ONE OF THE THREE FAILS (the key's deletion): the waiting request is dropped, the account's epoch is raised and the node is asked to end the host's session all the same, and the sign-out fails with that failure", async () => {
        expect(await signedOutWhile([KEY])).toEqual({ ended: storeFailed(KEY), key: true, request: false, epoch: RAISED_FIRST, asked: ENDS_SESSION });
    });

    it("THE WAITING REQUEST'S DELETION FAILS: the key is gone, the account's epoch is raised and the node is asked all the same, and the sign-out fails with that failure", async () => {
        expect(await signedOutWhile([REQUEST])).toEqual({ ended: storeFailed(REQUEST), key: false, request: true, epoch: RAISED_FIRST, asked: ENDS_SESSION });
    });

    it("THE BROWSER REFUSES THE EPOCH'S COOKIE WITH AN ERROR: the key and the request are gone, the node is asked all the same, and the sign-out fails as where the browser keeps no write, with the sentence that says copies still stand (the browser's error is nobody's to read: enter/epoch.ts `raiseEpoch`)", async () => {
        expect(await signedOutWhile([], "throws")).toEqual({ ended: NOT_RAISED, key: false, request: false, epoch: FIRST_EPOCH, asked: ENDS_SESSION });
    });

    it("THE KEY'S DELETION AND THE REQUEST'S BOTH FAIL AND THE EPOCH IS NOT RAISED (the browser does not keep its cookie): the node is asked all the same, and the sign-out fails with the key's failure, the first of the three as they are handed on", async () => {
        expect(await signedOutWhile([KEY, REQUEST], "writes")).toEqual({ ended: storeFailed(KEY), key: true, request: true, epoch: FIRST_EPOCH, asked: ENDS_SESSION });
    });

    it("THE REQUEST'S DELETION FAILS AND THE EPOCH IS NOT RAISED: the sign-out fails with the request's failure, the first of the two as they are handed on, and not with the sentence about the epoch", async () => {
        expect(await signedOutWhile([REQUEST], "writes")).toEqual({ ended: storeFailed(REQUEST), key: false, request: true, epoch: FIRST_EPOCH, asked: ENDS_SESSION });
    });

    it("ONLY THE EPOCH IS NOT RAISED: all the rest is done, and the sign-out fails with the sentence that says copies of the account's keys under other pages still stand", async () => {
        expect(await signedOutWhile([], "writes")).toEqual({ ended: NOT_RAISED, key: false, request: false, epoch: FIRST_EPOCH, asked: ENDS_SESSION });
    });

    it("NOTHING FAILS: the key and the request are gone, the epoch is raised by one, the node is asked once, and the sign-out is answered", async () => {
        expect(await signedOutWhile([])).toEqual({ ended: "answered", key: false, request: false, epoch: RAISED_FIRST, asked: ENDS_SESSION });
    });
});

describe("THE SIGN-IN PAGE'S SIGN-OUT ENDS WHAT IS IN TRANSIT AT THE VAULT'S HOST (transit.ts `endInTransit`; gofractally/psibase#3641): an account's signed sign-in that waits with the node for an app is handed to that app's arriving frame (`ks/arrived`) before the sign-out, and to nobody after it. THE DOCK'S SIGN-OUT ASKS THAT OF THE NODE IN ITS FRAME'S PAGE, before either of its roads is taken (frame.ts; held in frame.test.ts), AND NEITHER ROAD ASKS THE NODE ANYTHING", () => {
    /** An account's signed sign-in for an app, as the vault's page leaves it with the node: the account, a dot, and the text (made up here). */
    const LOGIN = "dGhlIHNpZ24taW4";
    const WAITING = `${ACCOUNT}.${LOGIN}`;
    /** What the key store answers the arriving frame of `app`, asked of a frame of the vault's (`ks/arrived`). */
    const arrived = (place: Place, app: string) => host(place, { op: "ks/arrived", app });

    it(`${SIGN_OUTS[1][0]}: the sign-in that waits for one app is handed to its arriving frame before the sign-out; after it the one that waits for another app is handed to nobody, and nothing is left in transit at the host, of whatever kind`, async () => {
        const own = await open("own");
        const under = await open("frame", own.kept);
        await signIn(under, PASSKEY);
        transit = new Map([
            ["login/shop", WAITING],
            ["login/notes", WAITING],
            ["keys/notes", "c2VhbGVk"],
        ]);
        expect(await arrived(under, "shop"), "before the sign-out").toEqual({ account: ACCOUNT, login: LOGIN });
        await pageSignOut(await open("frame", own.kept));
        expect({ arrived: await arrived(under, "notes"), inTransit: [...transit.keys()] }).toEqual({ arrived: {}, inTransit: [] });
    });

    for (const [road, out, said] of DOCK_ROADS) {
        it(`THE DOCK'S SIGN-OUT, on ${road}: it is answered, and the node is asked nothing on that road`, async () => {
            const own = await open("own");
            await signIn(await open("frame", own.kept), PASSKEY);
            const told = await open("frame", own.kept);
            asked = [];
            expect({ ended: await out(told), asked }).toEqual({ ended: said(0), asked: [] });
        });
    }
});

describe("THE DOCK'S SIGN-OUT AS AN ACCOUNT IS ONE ROAD (keystore.ts `leftDockHere`), whether the frame's worker takes it (`ks/left`) or the frame's page itself, its worker having failed: the account's own and the dock's grants that carry a vault secret are each tried whatever became of the other, and no grant is looked at for what it carries where the storage is the vault's own", () => {
    const KEY = { op: "delete", id: "key:" } as const;
    /** Where the store fails as another account's grant is taken out: `bob`'s, by the id a grant is kept under (enter/kept.ts). */
    const BOBS_GRANT = { op: "delete", id: `grant:${bytesToHex(CHAIN)}:bob` } as const;
    /**
     * A GRANT FOR THE DOCK, kept in `place` for `account` by the code a frame of the vault's keeps one with (enter/
     * kept.ts), at the account's present epoch and made now, so that it stands; `secret`: it carries a vault secret
     * (made up here).
     */
    const dockGrant = (place: Place, account: string, secret: boolean) =>
        at(place).grants.keepGrant({
            chainId: CHAIN,
            account,
            app: DOCK_APP,
            epoch: place.epoch.presentEpoch(account),
            time: Math.floor(Date.now() / 1000),
            partitionSecret: new Uint8Array(32).fill(1),
            signingKey: signingKey(PASSKEY, account),
            serviceSecret: new Uint8Array(32).fill(2),
            settingsKey: new Uint8Array(32).fill(3),
            ...(secret ? { portable: new Uint8Array(32).fill(4) } : {}),
            imported: {},
            erasable: {},
        });
    /** What `place`'s storage holds: how many signing keys, and the accounts whose grants. */
    const holds = (place: Place) => {
        const ids = [...rows(place).keys()];
        return {
            keys: ids.filter((id) => id.startsWith("key:")).length,
            grants: ids
                .filter((id) => id.startsWith("grant:"))
                .map((id) => id.slice(id.lastIndexOf(":") + 1))
                .sort(),
        };
    };
    /**
     * A FRAME OF THE VAULT'S UNDER THE DOCK'S PAGES, in storage of its own (`apart`) or in the vault's own. Its storage
     * keeps the account's signing key (it signed in there with its passkey) and three grants for the dock: THE
     * ACCOUNT'S OWN and BOB'S, which each carry a vault secret, and CAROL'S, which carries none. The dock's sign-out as
     * the account is told to it by `out` WHILE THE STORE FAILS at `where`. What the sign-out ended with (its answer, or
     * the failure's words), and what the storage holds after it.
     */
    const leftDock = async (out: (told: Place) => Promise<unknown>, apart: boolean, where: readonly Failing[] = []) => {
        const frame = apart ? await open("frame") : await open("frame", (await open("own")).kept);
        await signIn(frame, PASSKEY);
        await dockGrant(frame, ACCOUNT, true);
        await dockGrant(frame, "bob", true);
        await dockGrant(frame, "carol", false);
        expect(holds(frame), "before the sign-out").toEqual({ keys: 1, grants: [ACCOUNT, "bob", "carol"] });
        failing = [...where];
        const ended = await out(frame).catch((e: unknown) => (e instanceof Error ? e.message : String(e)));
        failing = [];
        return { ended, ...holds(frame) };
    };
    /** The id of the one request a frame keeps waiting for an account's signing key to be carried to it (keystore.ts `KEY_REQUEST`), and where the store fails as it is taken out. */
    const WAITING = "signer-key";
    const REQUEST = { op: "delete", id: WAITING } as const;
    /**
     * SUCH A FRAME IN STORAGE OF ITS OWN, WITH A REQUEST THAT WAITS THERE FOR `waitsFor`'s SIGNING KEY, made as the
     * frame makes one (`pk/key-begin`, the sign-in page saying the account's login was just refused for want of the
     * key). Its storage keeps the account's signing key and Bob's grant for the dock, which carries a vault secret.
     * The dock's sign-out as the account is told to it by `out` WHILE THE STORE FAILS at `where`. What the sign-out
     * ended with, what the storage holds after it, and whether the request still waits there.
     */
    const leftDockWhileWaiting = async (out: (told: Place) => Promise<unknown>, waitsFor: string, where: readonly Failing[] = []) => {
        const frame = await open("frame");
        await signIn(frame, PASSKEY);
        await dockGrant(frame, "bob", true);
        await at(frame).ops.passkeyOp({ op: "pk/key-begin", account: waitsFor, refused: true });
        expect({ ...holds(frame), waits: rows(frame).has(WAITING) }, "before the sign-out").toEqual({ keys: 1, grants: ["bob"], waits: true });
        failing = [...where];
        const ended = await out(frame).catch((e: unknown) => (e instanceof Error ? e.message : String(e)));
        failing = [];
        return { ended, ...holds(frame), waits: rows(frame).has(WAITING) };
    };
    /** Where the store fails as Dave's grant is taken out: of the three that carry a vault secret below, the second. */
    const DAVES_GRANT = { op: "delete", id: `grant:${bytesToHex(CHAIN)}:dave` } as const;
    /** The dock's Log out that names nobody, told to the frame's worker (`ks/left` with no account): it signs no account out, and the account's key stays. */
    const dockLogOut = (told: Place) => host(told, { op: "ks/left", app: DOCK_APP });
    /**
     * SUCH A FRAME IN STORAGE OF ITS OWN, WHICH KEEPS THE DOCK'S GRANTS OF FOUR OTHER ACCOUNTS: Bob's, Dave's and
     * Erin's, which each carry a vault secret, and Carol's, which carries none; and the account's signing key. `out`
     * is told to it WHILE THE STORE FAILS at `where`. What it ended with, and what the storage holds after it.
     */
    const leftDockOfThree = async (out: (told: Place) => Promise<unknown>, where: readonly Failing[]) => {
        const frame = await open("frame");
        await signIn(frame, PASSKEY);
        for (const account of ["bob", "dave", "erin"]) await dockGrant(frame, account, true);
        await dockGrant(frame, "carol", false);
        expect(holds(frame), "before it").toEqual({ keys: 1, grants: ["bob", "carol", "dave", "erin"] });
        failing = [...where];
        const ended = await out(frame).catch((e: unknown) => (e instanceof Error ? e.message : String(e)));
        failing = [];
        return { ended, ...holds(frame) };
    };

    for (const [road, out, said] of DOCK_ROADS) {
        it(`IN STORAGE KEPT APART, on ${road}: the key is gone, the account's own grant is gone, AND SO IS ANOTHER ACCOUNT'S GRANT THAT CARRIES A VAULT SECRET, which is the one grant counted; a grant that carries none stays`, async () => {
            expect(await leftDock(out, true)).toEqual({ ended: said(1), keys: 0, grants: ["carol"] });
        });

        it(`IN THE VAULT'S OWN STORAGE, on ${road}: no grant is looked at for what it carries. The account's key and its own grant are gone, ANOTHER ACCOUNT'S GRANT THAT CARRIES A VAULT SECRET IS THERE AFTERWARDS, and none is counted`, async () => {
            expect(await leftDock(out, false)).toEqual({ ended: said(0), keys: 0, grants: ["bob", "carol"] });
        });

        it(`IN STORAGE KEPT APART, THE STORE FAILS WHERE ANOTHER ACCOUNT'S GRANT IS TAKEN OUT, on ${road}: the account's key and its own grant are gone all the same, and the sign-out fails with that failure`, async () => {
            expect(await leftDock(out, true, [BOBS_GRANT])).toEqual({ ended: storeFailed(BOBS_GRANT), keys: 0, grants: ["bob", "carol"] });
        });

        it(`IN STORAGE KEPT APART, THE STORE FAILS WHERE THE ACCOUNT'S KEY IS TAKEN OUT, on ${road}: another account's grant that carries a vault secret is gone all the same, and the sign-out fails with that failure`, async () => {
            expect(await leftDock(out, true, [KEY])).toEqual({ ended: storeFailed(KEY), keys: 1, grants: ["carol"] });
        });

        it(`A REQUEST WAITS IN THE FRAME'S STORAGE FOR THE ACCOUNT'S SIGNING KEY to be carried there, on ${road}: it waits there no longer after the sign-out`, async () => {
            expect(await leftDockWhileWaiting(out, ACCOUNT)).toEqual({ ended: said(1), keys: 0, grants: [], waits: false });
        });

        it(`A REQUEST WAITS THERE FOR ANOTHER ACCOUNT'S SIGNING KEY, on ${road}: it still waits there after the sign-out`, async () => {
            expect(await leftDockWhileWaiting(out, "bob")).toEqual({ ended: said(1), keys: 0, grants: [], waits: true });
        });

        it(`THE STORE FAILS WHERE THE REQUEST THAT WAITS FOR THE ACCOUNT'S KEY IS TAKEN OUT, on ${road}: the account's key and another account's grant that carries a vault secret are gone all the same, and the sign-out fails with that failure`, async () => {
            expect(await leftDockWhileWaiting(out, ACCOUNT, [REQUEST])).toEqual({ ended: storeFailed(REQUEST), keys: 0, grants: [], waits: true });
        });
    }

    // EACH GRANT THAT CARRIES A VAULT SECRET IS TRIED WHATEVER BECAME OF THE OTHERS (enter/kept.ts `dropSecretGrants`),
    // for each of the three that have them go: the sign-out's two roads, and the dock's Log out that names nobody, which
    // signs no account out (`keys`: how many signing keys the storage holds after it).
    for (const [road, out, keys] of [
        [`the dock's sign-out, ${DOCK_ROADS[0][0]}`, DOCK_ROADS[0][1], 0],
        [`the dock's sign-out, ${DOCK_ROADS[1][0]}`, DOCK_ROADS[1][1], 0],
        ["the dock's Log out that names nobody (`ks/left` with no account)", dockLogOut, 1],
    ] as const) {
        it(`IN STORAGE KEPT APART, THE DOCK'S GRANTS OF THREE ACCOUNTS CARRY A VAULT SECRET AND THE STORE FAILS AT THE SECOND, on ${road}: the first and the third are gone all the same, the second and a grant that carries none stay, and it fails with the store's failure`, async () => {
            expect(await leftDockOfThree(out, [DAVES_GRANT])).toEqual({ ended: storeFailed(DAVES_GRANT), keys, grants: ["carol", "dave"] });
        });

        it(`AND THE STORE FAILS AT THE FIRST AND AT THE SECOND, on ${road}: the third is gone all the same, and it fails with the failure that came first`, async () => {
            expect(await leftDockOfThree(out, [BOBS_GRANT, DAVES_GRANT])).toEqual({ ended: storeFailed(BOBS_GRANT), keys, grants: ["bob", "carol", "dave"] });
        });
    }

    // THE STORE FAILS AT THE ACCOUNT'S OWN GRANT. On the worker's road that grant is the first thing the store is asked
    // to take out, BEFORE THE ROAD ITSELF: under an app's pages the worker drops what no longer stands before any
    // request (keystore.ts `keyStoreOp`; enter/kept.ts `dropFallen`), and the frame's page raised the account's epoch
    // before the worker was told. That failure ends every other request there. THE SIGN-OUT TAKES ITS ROAD ALL THE
    // SAME, each part of it tried, and fails with the first failure of them all once the road ended.
    /** Where the store fails as the account's own grant is taken out; and where it fails there once and takes it out when asked again. */
    const OWN_GRANT = { op: "delete", id: `grant:${bytesToHex(CHAIN)}:${ACCOUNT}` } as const;
    const OWN_GRANT_ONCE = { ...OWN_GRANT, once: true } as const;
    /**
     * SUCH A FRAME IN STORAGE OF ITS OWN, WHICH KEEPS ALL THAT THE SIGN-OUT TAKES: the account's signing key; THE
     * ACCOUNT'S OWN GRANT for the dock and those of Bob, Dave and Erin, which each carry a vault secret, and Carol's,
     * which carries none; a request that waits for the account's signing key; and A VAULT UNDER THE ACCOUNT'S NAME,
     * OPEN. (The vault is put there by the tests' door: no page of the vault makes one in storage that its own page
     * left no mark in. The sign-out's lock asks no place, and is held here as one of the road's parts.) `out` is told to
     * it WHILE THE STORE FAILS at `where`. What it ended with, and what the storage holds after it.
     */
    const leftDockOfAll = async (out: (told: Place) => Promise<unknown>, where: readonly Failing[]) => {
        const frame = await open("frame");
        await signIn(frame, PASSKEY);
        const n = accountNumber(ACCOUNT);
        const root = rootOfSeed(CHAIN, seedOf(CHAIN, new Uint8Array(32).fill(PASSKEY)));
        await openVault(frame.session, frame.store, ACCOUNT, vaultWrapKey(CHAIN, root, n), new Uint8Array(16).fill(PASSKEY), { derived: vaultSecretOf(CHAIN, root, n), foundOwn: true });
        for (const account of [ACCOUNT, "bob", "dave", "erin"]) await dockGrant(frame, account, true);
        await dockGrant(frame, "carol", false);
        await at(frame).ops.passkeyOp({ op: "pk/key-begin", account: ACCOUNT, refused: true });
        const all = () => ({ ...holds(frame), waits: rows(frame).has(WAITING), vaultOpen: (rows(frame).get(`${bytesToHex(CHAIN)}:${ACCOUNT}`) as VaultRecord).cache !== undefined });
        expect(all(), "before it").toEqual({ keys: 1, grants: [ACCOUNT, "bob", "carol", "dave", "erin"], waits: true, vaultOpen: true });
        failing = [...where];
        const ended = await out(frame).catch((e: unknown) => (e instanceof Error ? e.message : String(e)));
        failing = [];
        return { ended, ...all() };
    };

    for (const [road, out] of DOCK_ROADS) {
        it(`IN STORAGE KEPT APART, THE STORE FAILS WHERE THE ACCOUNT'S OWN GRANT IS TAKEN OUT, on ${road}: the account's key is gone, the vault under its name is locked, the request that waits for its key waits no longer and the three other accounts' grants that carry a vault secret are gone all the same; the account's own grant and a grant that carries none stay, and the sign-out fails with that failure`, async () => {
            expect(await leftDockOfAll(out, [OWN_GRANT])).toEqual({ ended: storeFailed(OWN_GRANT), keys: 0, grants: [ACCOUNT, "carol"], waits: false, vaultOpen: false });
        });

        it(`AND THE STORE FAILS THERE ONCE (asked again, it takes that grant out), on ${road}: all that the sign-out takes is gone, and the sign-out fails with that failure all the same`, async () => {
            expect(await leftDockOfAll(out, [OWN_GRANT_ONCE])).toEqual({ ended: storeFailed(OWN_GRANT), keys: 0, grants: ["carol"], waits: false, vaultOpen: false });
        });
    }

    it(`AND WHERE THE ACCOUNT'S KEY IS TAKEN OUT TOO, on ${DOCK_ROADS[0][0]}: IT FAILS WITH THE GRANT'S FAILURE, the first on that road (the worker drops what no longer stands before the road's own first part, the key); the vault is locked, the request waits no longer and the other accounts' grants are gone all the same`, async () => {
        expect(await leftDockOfAll(DOCK_ROADS[0][1], [OWN_GRANT, KEY])).toEqual({ ended: storeFailed(OWN_GRANT), keys: 1, grants: [ACCOUNT, "carol"], waits: false, vaultOpen: false });
    });

    it(`THE SAME TWO, on ${DOCK_ROADS[1][0]}: IT FAILS WITH THE KEY'S FAILURE, the first on that road (the page drops nothing before the road's own first part); the vault is locked, the request waits no longer and the other accounts' grants are gone all the same`, async () => {
        expect(await leftDockOfAll(DOCK_ROADS[1][1], [OWN_GRANT, KEY])).toEqual({ ended: storeFailed(KEY), keys: 1, grants: [ACCOUNT, "carol"], waits: false, vaultOpen: false });
    });

    // THE STORE FAILS BEFORE THE ROAD AT WHAT IS NOT THE SIGNER'S OWN GRANT, on the worker's road: at ANOTHER ACCOUNT'S
    // grant that no longer stands and is listed before the signer's, and at the listing of the grants itself. The one
    // place that keeps the failure serves both (keystore.ts `keyStoreOp`): the sign-out takes its road all the same.
    it(`IN STORAGE KEPT APART, THE STORE FAILS WHERE ANOTHER ACCOUNT'S GRANT THAT NO LONGER STANDS IS TAKEN OUT, AND THAT GRANT IS LISTED BEFORE THE SIGNER'S OWN, on ${DOCK_ROADS[0][0]}: the signer's key and its own grant are gone, the vault under its name is locked, the request that waits for its key waits no longer and a third account's grant that carries a vault secret is gone all the same; the grant the store failed at stays beside one that stands and carries none, and the sign-out fails with that failure`, async () => {
        /** Who signs out here: an account whose grant is listed after Bob's, by the grants' ids as a browser lists them and by the order they are kept in below. */
        const SIGNER = "dave";
        const frame = await open("frame");
        // (Bob's carries no vault secret, so that no part of the road itself asks the store for it; his epoch is raised once it is kept.)
        await dockGrant(frame, "bob", false);
        frame.epoch.raiseEpoch("bob");
        await signIn(frame, PASSKEY, SIGNER);
        const n = accountNumber(SIGNER);
        const root = rootOfSeed(CHAIN, seedOf(CHAIN, new Uint8Array(32).fill(PASSKEY)));
        await openVault(frame.session, frame.store, SIGNER, vaultWrapKey(CHAIN, root, n), new Uint8Array(16).fill(PASSKEY), { derived: vaultSecretOf(CHAIN, root, n), foundOwn: true });
        await dockGrant(frame, "carol", false);
        for (const account of [SIGNER, "erin"]) await dockGrant(frame, account, true);
        await at(frame).ops.passkeyOp({ op: "pk/key-begin", account: SIGNER, refused: true });
        const all = () => ({ ...holds(frame), waits: rows(frame).has(WAITING), vaultOpen: (rows(frame).get(`${bytesToHex(CHAIN)}:${SIGNER}`) as VaultRecord).cache !== undefined });
        expect(all(), "before it").toEqual({ keys: 1, grants: ["bob", "carol", SIGNER, "erin"], waits: true, vaultOpen: true });
        failing = [BOBS_GRANT];
        // (As `dockSignOut`, for this signer: from where the frame's page has raised its epoch.)
        at(frame).epoch.raiseEpoch(SIGNER);
        const ended = await host(frame, { op: "ks/left", app: DOCK_APP, account: SIGNER }).catch((e: unknown) => (e instanceof Error ? e.message : String(e)));
        failing = [];
        expect({ ended, ...all() }).toEqual({ ended: storeFailed(BOBS_GRANT), keys: 0, grants: ["bob", "carol"], waits: false, vaultOpen: false });
    });

    describe("AND THE STORE FAILS WHERE THE GRANTS KEPT THERE ARE LISTED (store.ts `idsWith`, asked for what begins as a grant's id does)", () => {
        /** How many of the next listings of the grants fail. */
        let listings = 0;
        const LISTING_FAILED = "the store failed: the grants were not listed";
        beforeEach(() => {
            listings = 0;
            vi.doMock("./store", async () => {
                const real = await vi.importActual<typeof import("./store")>("./store");
                const idsWith: typeof real.idsWith = async (prefix) => {
                    if (prefix === "grant:" && listings > 0) {
                        --listings;
                        throw new Error(LISTING_FAILED);
                    }
                    return real.idsWith(prefix);
                };
                return { ...real, idsWith };
            });
        });
        afterEach(() => void vi.doUnmock("./store"));
        /** The dock's sign-out on the worker's road, WHILE THE NEXT `times` LISTINGS OF THE GRANTS FAIL: the first of them is the worker's own, before the road. */
        const whileListingFails = (times: number) => (told: Place) => {
            listings = times;
            return DOCK_ROADS[0][1](told).finally(() => void (listings = 0));
        };

        it(`ONCE, BEFORE THE ROAD (the worker drops what no longer stands before any request), on ${DOCK_ROADS[0][0]}: the sign-out takes its road all the same, all that it takes is gone, and it fails with that failure`, async () => {
            expect(await leftDockOfAll(whileListingFails(1), [])).toEqual({ ended: LISTING_FAILED, keys: 0, grants: ["carol"], waits: false, vaultOpen: false });
        });

        it(`EVERY TIME, on ${DOCK_ROADS[0][0]}: no grant is taken out; the account's key is gone, the vault under its name is locked and the request that waits for its key waits no longer all the same, and it fails with that failure`, async () => {
            expect(await leftDockOfAll(whileListingFails(Infinity), [])).toEqual({ ended: LISTING_FAILED, keys: 0, grants: [ACCOUNT, "bob", "carol", "dave", "erin"], waits: false, vaultOpen: false });
        });
    });

    /**
     * EVERY OPERATION THE KEY STORE HAS, by its word (keystore.ts `KeyStoreOp`). A word that is there and not here, or
     * here and not there, does not pass the type check: so "every" below is every one.
     */
    const EVERY_OP: Record<KeyStoreOp["op"], true> = {
        "ks/sign": true,
        "ks/held": true,
        "ks/entered": true,
        "ks/seal": true,
        "ks/open": true,
        "ks/arrived": true,
        "ks/roots": true,
        "ks/app-public": true,
        "ks/app-decap": true,
        "ks/account-keys": true,
        "ks/made-keys": true,
        "ks/key-ask": true,
        "ks/key-answer": true,
        "ks/key-answer-open": true,
        "ks/app-pub": true,
        "ks/app-xpub": true,
        "ks/child-public": true,
        "ks/app-sign": true,
        "ks/sealed-run": true,
        "ks/left": true,
        "ks/import": true,
        "ks/delete": true,
    };
    /**
     * EVERY REQUEST OF THE KEY STORE'S THAT IS NOT THE DOCK'S SIGN-OUT AS AN ACCOUNT, each under a name: each operation
     * with nothing beside its word (what no longer stands is dropped before a member of the request is read), and
     * `ks/left` in each form that is not that sign-out.
     */
    const OTHER_REQUESTS: [name: string, request: Record<string, unknown>][] = [
        ...Object.keys(EVERY_OP).map((op): [string, Record<string, unknown>] => [op, { op }]),
        ["ks/left, the dock's that names nobody", { op: "ks/left", app: DOCK_APP }],
        ["ks/left, the dock's with what is no account's name", { op: "ks/left", app: DOCK_APP, account: "Not An Account" }],
        ["ks/left, another app's with an account's name", { op: "ks/left", app: "notes", account: ACCOUNT }],
    ];

    it("EVERY OTHER REQUEST OF THE KEY STORE'S IS ENDED BY THAT FAILURE: each operation it has, asked with nothing beside its word, and `ks/left` in each form that is not that sign-out (the dock's that names nobody, the dock's with what is no account's name, another app's with an account's name). The account's own grant stands no longer (its epoch was raised) and the store fails where it is taken out: each of them fails with that failure, and nothing went", async () => {
        const eachAfterARaise = async (told: Place) => {
            at(told).epoch.raiseEpoch(ACCOUNT);
            const ended: Record<string, string> = {};
            for (const [name, request] of OTHER_REQUESTS) ended[name] = await ending(at(told).answer.answer("host", "host", request as never, told.epoch.epochs()));
            return ended;
        };
        expect(await leftDockOfAll(eachAfterARaise, [OWN_GRANT])).toEqual({
            ended: Object.fromEntries(OTHER_REQUESTS.map(([name]) => [name, storeFailed(OWN_GRANT)])),
            keys: 1,
            grants: [ACCOUNT, "bob", "carol", "dave", "erin"],
            waits: true,
            vaultOpen: true,
        });
    });

    // EACH GRANT THAT NO LONGER STANDS IS TRIED WHATEVER BECAME OF THE OTHERS (enter/kept.ts `dropFallen`): before a
    // request under an app's pages, and as a frame starts there. Held with grants that carry NO vault secret, so that
    // nothing the request itself takes away is among them.
    /**
     * SUCH A FRAME IN STORAGE OF ITS OWN, WHICH KEEPS THE DOCK'S GRANTS OF BOB, DAVE AND ERIN, NONE OF WHICH STANDS ANY
     * LONGER (each account's epoch was raised since its grant was kept), and Carol's, which stands. None carries a
     * vault secret. `asked` is asked of it WHILE THE STORE FAILS at `where`. What it ended with, and whose grants the
     * storage holds after it.
     */
    const withThreeFallen = async (asked: (of: Place) => Promise<unknown>, where: readonly Failing[]) => {
        const frame = await open("frame");
        for (const account of ["bob", "carol", "dave", "erin"]) await dockGrant(frame, account, false);
        for (const account of ["bob", "dave", "erin"]) frame.epoch.raiseEpoch(account);
        expect(holds(frame).grants, "before it").toEqual(["bob", "carol", "dave", "erin"]);
        failing = [...where];
        const ended = await asked(frame).catch((e: unknown) => (e instanceof Error ? e.message : String(e)));
        failing = [];
        return { ended, grants: holds(frame).grants };
    };
    for (const [what, asked] of [
        ["a request of the key store's that reads no grant itself (what waits for an app's arriving frame, `ks/arrived`)", (of: Place) => host(of, { op: "ks/arrived", app: "notes" })],
        ["the dock's Log out that names nobody (`ks/left` with no account)", dockLogOut],
        ["a frame of the vault's as it starts there (`dropFallenApart`)", (of: Place) => at(of).grants.dropFallenApart(of.epoch.epochs())],
    ] as const) {
        it(`IN STORAGE KEPT APART, THREE GRANTS NO LONGER STAND AND THE STORE FAILS AT THE SECOND, at ${what}: the first and the third are gone all the same, the second stays beside the one that stands, and it fails with the store's failure`, async () => {
            expect(await withThreeFallen(asked, [DAVES_GRANT])).toEqual({ ended: storeFailed(DAVES_GRANT), grants: ["carol", "dave"] });
        });

        it(`AND THE STORE FAILS AT THE FIRST AND AT THE SECOND, at ${what}: the third is gone all the same, and it fails with the failure that came first`, async () => {
            expect(await withThreeFallen(asked, [BOBS_GRANT, DAVES_GRANT])).toEqual({ ended: storeFailed(BOBS_GRANT), grants: ["bob", "carol", "dave"] });
        });
    }
});

// WHAT IS SO TODAY, AND NO RULE (gofractally/psibase#3454). A frame whose storage the browser keeps apart cannot reach
// the vault's own storage: told of a sign-out it raises the account's epoch, which is all that crosses, and locks
// nothing there. The vault is locked by the first page of the vault that starts (keystore.ts `forgetStaleKeys`).
describe("FRAMES KEPT APART: the frame that is told of a sign-out does not reach the vault's own storage", () => {
    for (const [name, out] of SIGN_OUTS) {
        it(`${name}: the account's vault in the vault's own storage is still open; the first page of the vault that starts locks it`, async () => {
            const own = await open("own");
            await signIn(own, PASSKEY);
            await out(await open("frame"));
            expect(await vault(own)).toBe("unlocked");
            expect(await pageStarts(own)).toEqual([ACCOUNT]);
            expect(await vault(own)).toBe("locked");
        });
    }
});

// THE SAME, WHERE NO SIGNING KEY OF THE ACCOUNT'S OWN IS KEPT BESIDE ITS VAULT (gofractally/psibase#3475). The vault's
// own unlock (passkey/page.ts `openVault`) opens or makes a vault and keeps no key: no key's fall then says, in the
// vault's own storage, that the account was signed out. AN OPEN VAULT IS HELD TO ITS ACCOUNT'S EPOCH ITSELF: the unlock
// that opens it stamps the opening with the epoch it read where it began (passkey/ops.ts `stampOf`, the one rule a key
// it keeps is stamped by), and a page of the vault that starts locks every open vault whose stamp no longer stands
// (keystore.ts `forgetStaleKeys`, store.ts `lockOpenedBefore`), before it looks at any key.
describe("FRAMES KEPT APART, AND AN OPEN VAULT IS HELD TO ITS ACCOUNT'S EPOCH ITSELF, a signing key of the account's own kept beside it or none", () => {
    /** What a use of the passkey `secret` is, as the vault's passkey page has it. */
    const usedOf = (secret: number) => ({ credentialId: new Uint8Array(16).fill(secret), secret: new Uint8Array(32).fill(secret), secretIs: "answer" as const });
    /**
     * AN UNLOCK OF THE ACCOUNT'S VAULT, BEGUN in `own`: what it holds itself to is read here (passkey/ops.ts
     * `unlockBegins`, which is what `beginUnlock` reads for the vault's passkey page), and `open` is the opening held
     * to it, with what the passkey unlocked (`openVaultWith`, which asks nobody whose the passkey is: it is told, here
     * `found`, whether the passkey was found to be the account's).
     */
    const unlockBegun = async (own: Place) => {
        const begun = await own.ops.unlockBegins(ACCOUNT);
        return {
            open: (kept: Awaited<ReturnType<Place["passkey"]["unlockWith"]>>, fresh: boolean, found = true) => own.ops.openVaultWith(kept, ACCOUNT, fresh, begun, false, false, false, found),
        };
    };
    /**
     * The vault's own unlock (begun, then the opening): the vault is opened or made, and no key is kept. THE ACCOUNT'S
     * PASSKEY was found to be the account's; of another nothing was found.
     */
    const opensOnly = async (own: Place, secret = PASSKEY) => {
        at(own);
        return (await unlockBegun(own)).open(await own.passkey.unlockWith(usedOf(secret)), true, secret === PASSKEY);
    };
    /** How many signing keys `place` keeps. */
    const keys = (place: Place) => [...rows(place).keys()].filter((id) => id.startsWith("key:")).length;
    /** Whether `account`'s vault on this chain is open, read from the storage itself (it asks nothing of the network). */
    const openInStorage = (place: Place, account: string) => {
        const { cache } = rows(place).get(`${bytesToHex(CHAIN)}:${account}`) as VaultRecord;
        return cache !== undefined;
    };
    /** A phrase the vault takes in (the standard's first test phrase). */
    const PHRASE = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
    /** What the vault's own unlock ends with where the browser did not keep the account's epoch (passkey/ops.ts `notKept`). */
    const NOT_OPENED = `This browser did not keep what the vault has to remember about ${ACCOUNT}, so the vault was not opened here.`;

    for (const [name, out] of SIGN_OUTS) {
        it(`${name}; THE ACCOUNT IS SIGNED IN UNDER THE SIGN-IN PAGE (its key is kept in that frame's own storage) AND ITS VAULT WAS OPENED ON THE VAULT'S OWN PAGE BY ITS PASSKEY (no key is kept there): the first page of the vault that starts locks the vault and names the account; not its holder's lock`, async () => {
            const own = await open("own");
            const under = await open("frame");
            await signIn(under, PASSKEY);
            expect(await opensOnly(own)).toBe("created");
            expect({ keysUnder: keys(under), keysOwn: keys(own), vault: await vault(own) }, "before the sign-out").toEqual({ keysUnder: 1, keysOwn: 0, vault: "unlocked" });
            await out(await open("frame"));
            expect(await vault(own), "the sign-out does not reach the vault's own storage").toBe("unlocked");
            expect(await pageStarts(own)).toEqual([ACCOUNT]);
            expect({ vault: await vault(own), lockedByHolder: record(own).lockedAt !== undefined }).toEqual({ vault: "locked", lockedByHolder: false });
        });

        // (NO BROWSER IS KNOWN TO MAKE THIS STATE: a frame that is handed the vault's own storage brought the key in,
        // and the frame that is told of the sign-out is kept apart. Held because the sweep's two parts meet in it: the
        // key that was brought in goes by its own stamp, which locks no vault, and the vault is locked by its own.)
        it(`${name}; A KEY OF THE ACCOUNT'S FROM A KEY FILE IS KEPT BESIDE ITS VAULT (brought in by a frame that is handed the vault's own storage; a state no browser is known to make) and the vault was opened by its passkey: the first page of the vault that starts takes the key away AND locks the vault`, async () => {
            const own = await open("own");
            await at(await open("frame", own.kept)).ops.passkeyOp({ op: "pk/keep-brought", account: ACCOUNT, privateKey: exportedKeyPem(new Uint8Array(32).fill(9)) });
            expect(await opensOnly(own)).toBe("created");
            expect({ keys: keys(own), vault: await vault(own) }, "before the sign-out").toEqual({ keys: 1, vault: "unlocked" });
            await out(await open("frame"));
            expect(await pageStarts(own)).toEqual([ACCOUNT]);
            expect({ keys: keys(own), vault: await vault(own) }).toEqual({ keys: 0, vault: "locked" });
        });
    }

    it("NOBODY SIGNED OUT: a page of the vault that starts locks nothing and names nobody, in the document that opened the vault and in one loaded after it", async () => {
        const own = await open("own");
        expect(await opensOnly(own)).toBe("created");
        expect([await pageStarts(own), await pageStarts(await open("own", own.kept))]).toEqual([[], []]);
        expect(await vault(own)).toBe("unlocked");
    });

    it("THE ACCOUNT'S OWN KEY IS KEPT BESIDE ITS VAULT (signed in on the vault's own page) and neither stands after the sign-out: the vault is locked for its stamp, and the key's part, which takes the key away and locks its account's vault, finds that vault locked. The account is named once, the lock is not its holder's, and the vault's count is two", async () => {
        const own = await open("own");
        await signIn(own, PASSKEY);
        await pageSignOut(await open("frame"));
        expect({ named: await pageStarts(own), keys: keys(own), vault: await vault(own), locks: record(own).locks, lockedByHolder: record(own).lockedAt !== undefined }).toEqual({
            named: [ACCOUNT],
            keys: 0,
            vault: "locked",
            locks: 2,
            lockedByHolder: false,
        });
    });

    /**
     * THE STAMP IS TAKEN OUT OF THE ACCOUNT'S OPENING AS THE STORAGE KEEPS IT, BY HAND. No door of the vault writes an
     * opening with no stamp, and a vault that is open since before an opening was stamped has one: so the row of such
     * a vault is made here, from an opening the tests' door wrote, with nothing else of it changed.
     */
    const stampTakenOut = (place: Place) => {
        const { cache, ...rest } = record(place);
        if (!cache) throw new Error("the vault is not open");
        rows(place).set(`${bytesToHex(CHAIN)}:${ACCOUNT}`, { ...rest, cache: { key: cache.key, iv: cache.iv, data: cache.data } });
    };

    it("A VAULT THAT IS OPEN SINCE BEFORE AN OPENING WAS STAMPED (its record has no stamp) does not stand, though nobody signed out: the first page of the vault that starts locks it, ONCE. The passkey opens it again, and it then stays open", async () => {
        const own = await open("own");
        const n = accountNumber(ACCOUNT);
        const root = rootOfSeed(CHAIN, seedOf(CHAIN, new Uint8Array(32).fill(PASSKEY)));
        await openVault(own.session, own.store, ACCOUNT, vaultWrapKey(CHAIN, root, n), new Uint8Array(16).fill(PASSKEY), { derived: vaultSecretOf(CHAIN, root, n), foundOwn: true });
        stampTakenOut(own);
        // (The account's epoch is begun here, at the clock's number.)
        own.epoch.presentEpoch(ACCOUNT);
        expect(await vault(own)).toBe("unlocked");
        expect(await pageStarts(own)).toEqual([ACCOUNT]);
        expect(await vault(own)).toBe("locked");
        expect(await opensOnly(own)).toBe("unlocked");
        expect([await pageStarts(own), await vault(own)]).toEqual([[], "unlocked"]);
    });

    for (const refuses of ["writes", "throws"] as const) {
        it(`THE BROWSER KEEPS NO COOKIE OF THE VAULT'S (a script's write ${refuses === "writes" ? "changes nothing" : "is refused with an error"}): THE VAULT'S OWN UNLOCK OPENS NOTHING AND ENDS WITH THE SENTENCE THAT SAYS WHY, where the vault is made and at an unlock of the vault that is there. No opening is written: the vault is made and left locked, and a page that starts finds nothing to lock. ONCE THE BROWSER KEEPS COOKIES the same unlock opens it, and it stays open across a page's start`, async () => {
            const own = await open("own");
            jar.refuses = refuses;
            expect({ ended: await ending(opensOnly(own)), vault: await vault(own), open: openInStorage(own, ACCOUNT) }, "where the vault is made").toEqual({ ended: NOT_OPENED, vault: "locked", open: false });
            expect({ ended: await ending(opensOnly(own)), vault: await vault(own), open: openInStorage(own, ACCOUNT) }, "at an unlock of the vault that is there").toEqual({ ended: NOT_OPENED, vault: "locked", open: false });
            expect([await pageStarts(own), record(own).locks ?? 0]).toEqual([[], 0]);
            jar.refuses = "nothing";
            expect(await opensOnly(own)).toBe("unlocked");
            expect([await pageStarts(await open("own", own.kept)), await vault(own)]).toEqual([[], "unlocked"]);
        });
    }

    it("AN OPENING WITH NO STAMP IS NOT WRITTEN AGAIN (it was written before an opening was stamped, and no page's start has locked it yet): a phrase is brought in, which keeps the vault's opening again. The phrase is kept, and the opening that is there stays byte for byte as it was, for the next page's start to lock", async () => {
        const own = await open("own");
        const n = accountNumber(ACCOUNT);
        const root = rootOfSeed(CHAIN, seedOf(CHAIN, new Uint8Array(32).fill(PASSKEY)));
        await openVault(own.session, own.store, ACCOUNT, vaultWrapKey(CHAIN, root, n), new Uint8Array(16).fill(PASSKEY), { fresh: true, derived: vaultSecretOf(CHAIN, root, n), foundOwn: true });
        stampTakenOut(own);
        /** The opening as the record keeps it: its nonce and its sealed bytes (a new sealing has a new nonce), and its stamp. */
        const opening = () => {
            const { cache } = record(own);
            return cache && { nonce: bytesToHex(new Uint8Array(cache.iv)), sealed: bytesToHex(new Uint8Array(cache.data)), stamp: cache.epoch };
        };
        const before = opening();
        expect({ open: before !== undefined, stamp: before?.stamp, phrases: record(own).state !== undefined }, "before the phrase").toEqual({ open: true, stamp: undefined, phrases: false });
        await at(own).session.importPhrase(ACCOUNT, "notes", "imported/one", PHRASE);
        expect({ phrases: record(own).state !== undefined, opening: opening() }).toEqual({ phrases: true, opening: before });
        expect([await pageStarts(own), await vault(own)]).toEqual([[ACCOUNT], "locked"]);
    });

    it("THE EPOCH'S COOKIE IS GONE SINCE THE VAULT WAS OPENED (the browser dropped it, or the cookies were cleared and what the vault stores was not): an epoch that cannot be read counts as behind for an opening as for a key, and the first page of the vault that starts locks the vault. The passkey opens it again and leaves the cookie again: it then stays open", async () => {
        const own = await open("own");
        expect(await opensOnly(own)).toBe("created");
        jar.remove(`__Host-VE-${ACCOUNT}`);
        expect(own.epoch.epochs(), "no epoch is read for the account").toEqual({});
        expect([await pageStarts(own), await vault(own)]).toEqual([[ACCOUNT], "locked"]);
        expect(await opensOnly(own)).toBe("unlocked");
        expect([own.epoch.epochs(), await pageStarts(own), await vault(own)]).toEqual([{ [ACCOUNT]: FIRST_EPOCH }, [], "unlocked"]);
    });

    it("THE SAME NAME HAS AN OPEN VAULT FOR ANOTHER CHAIN HERE (the host was moved to a new chain), each opened by its passkey: nobody signed out, and neither is locked; after the sign-out both are, whatever chain each was made for, and the account is named once", async () => {
        const own = await open("own");
        expect(await opensOnly(own)).toBe("created");
        node = OTHER_CHAIN;
        const moved = await open("own", own.kept);
        expect(await opensOnly(moved)).toBe("created");
        node = CHAIN;
        expect({ named: await pageStarts(own), thisChains: await vault(own), otherChains: await vault(moved) }, "before the sign-out").toEqual({ named: [], thisChains: "unlocked", otherChains: "unlocked" });
        await dockSignOut(await open("frame"));
        expect({ named: await pageStarts(own), thisChains: await vault(own), otherChains: await vault(moved) }).toEqual({ named: [ACCOUNT], thisChains: "locked", otherChains: "locked" });
    });

    it("WITH NO NETWORK (the chain's id is not answered) AND KEYS KEPT HERE: the vault whose opening no longer stands is locked all the same, another account's, whose opening stands, is not; the keys' part ends with the network's failure and takes no key. With the network back the key goes", async () => {
        const own = await open("own");
        await signIn(own, PASSKEY);
        await signIn(own, NEW_PASSKEY, "bob");
        await dockSignOut(await open("frame"));
        // (A page of the vault that is loaded with no network: its document has not asked which chain this is.)
        const page = await open("own", own.kept);
        offline = true;
        const ended = await ending(pageStarts(page));
        offline = false;
        expect({ ended, alice: openInStorage(own, ACCOUNT), bob: openInStorage(own, "bob"), keys: keys(own) }).toEqual({ ended: "Failed to fetch", alice: false, bob: true, keys: 2 });
        expect([await pageStarts(own), keys(own), await vault(own, "bob")]).toEqual([[ACCOUNT], 1, "unlocked"]);
    });

    it("A PHRASE IS BROUGHT IN (session.ts `importPhrase`, which keeps the same opening again): the opening is stamped as it was, and a page of the vault that starts locks nothing", async () => {
        const own = await open("own");
        expect(await opensOnly(own)).toBe("created");
        await at(own).session.importPhrase(ACCOUNT, "notes", "imported/one", PHRASE);
        expect([await pageStarts(own), await vault(own)]).toEqual([[], "unlocked"]);
    });

    it("THE EPOCH'S COOKIE IS WRITTEN WHERE A VAULT IS OPENED OR MADE, AND NOT BEFORE: a page that only begins an unlock (all it has is an address with a name in it) leaves no cookie for the name; the passkey that makes the vault leaves it, at the clock's number", async () => {
        const own = await open("own");
        await own.ops.beginUnlock(ACCOUNT);
        const begun = await unlockBegun(own);
        expect(own.epoch.epochs(), "begun, and the passkey not yet answered").toEqual({});
        expect(await begun.open(await own.passkey.unlockWith(usedOf(PASSKEY)), true)).toBe("created");
        expect(own.epoch.epochs()).toEqual({ [ACCOUNT]: FIRST_EPOCH });
    });

    it("NOR DOES A PASSKEY THAT OPENS NOTHING LEAVE THE COOKIE: the account has a locked vault here and no epoch, and a passkey that is not the vault's is used for it; the vault's own passkey then opens it and leaves the cookie", async () => {
        const own = await open("own");
        // (A locked vault and no cookie: it was made while the browser kept none, and so was not opened.)
        jar.refuses = "writes";
        expect(await ending(opensOnly(own))).toBe(NOT_OPENED);
        jar.refuses = "nothing";
        expect({ ended: await ending(opensOnly(own, NEW_PASSKEY)), epochs: own.epoch.epochs(), vault: await vault(own) }).toEqual({ ended: "wrong-passkey", epochs: {}, vault: "locked" });
        expect({ ended: await opensOnly(own), epochs: own.epoch.epochs() }).toEqual({ ended: "unlocked", epochs: { [ACCOUNT]: FIRST_EPOCH } });
    });
});

// AN ACCOUNT'S EPOCH THAT IS BEGUN ANEW, ITS COOKIE BEING GONE (gofractally/psibase#3454). While the cookie is gone,
// every copy that is looked at is removed: missing counts as behind. A copy in a place where nothing looks meanwhile is
// judged by the epoch as the next writer begins it, which is at the device's clock (enter/epoch.ts) and so above the
// epoch that copy was kept at: it goes at its place's next look. WHERE THE EPOCH BEGUN ANEW IS UNDER THE ONE THE COPY
// WAS KEPT AT (the clock was set back since, or raises outran its seconds) THE COPY GOES ALL THE SAME: a copy stands
// only at the very epoch it was kept at (keystore.ts `keptStands`; enter/kept.ts `usable`).
describe("THE ACCOUNT'S EPOCH IS BEGUN ANEW WHERE ITS COOKIE IS GONE, AND NOTHING THAT WAS KEPT AT THE EPOCH BEFORE STANDS BY IT, in places where nothing looked while the cookie was gone: the account's key and its open vault in the vault's own storage, its key and a key file's key under the sign-in page, and its grant under an app's page", () => {
    const COOKIE = `__Host-VE-${ACCOUNT}`;
    /** The device's clock reads `ms` from now on. */
    const clock = (ms: number) => vi.spyOn(Date, "now").mockReturnValue(ms);
    /**
     * THE EPOCH THE ACCOUNT HAS AS ALL OF IT IS KEPT, each with how it came to be (`by`: a document of the host): a
     * small number, as a browser has it from before an epoch was begun at the clock, written here by hand; or one
     * begun at the clock an hour before and raised three times since.
     */
    const BEFORE: [name: string, epoch: number, come: (by: Place) => void][] = [
        ...[1, 2, 7].map((small): [string, number, () => void] => [`${small}, a small number`, small, () => jar.rewrite(COOKIE, String(small))]),
        [
            "one begun at the clock an hour before and raised three times",
            FIRST_EPOCH - 3595,
            (by) => {
                clock(CLOCK_MS - 3_600_000);
                by.epoch.presentEpoch(ACCOUNT);
                for (let raise = 0; raise < 3; ++raise) by.epoch.raiseEpoch(ACCOUNT);
            },
        ],
    ];
    /**
     * THE SAME, FOR AN EPOCH THAT IS ABOVE THE ONE THE CLOCK BEGINS ANEW: one begun while this device's clock was an
     * hour ahead (it was set back since); or one begun at this very second and raised three times, so that the raises
     * outran the clock's seconds.
     */
    const ABOVE: typeof BEFORE = [
        [
            "one begun while the clock was an hour ahead",
            FIRST_EPOCH + 3600,
            (by) => {
                clock(CLOCK_MS + 3_600_000);
                by.epoch.presentEpoch(ACCOUNT);
            },
        ],
        [
            "one begun at this very second and raised three times",
            FIRST_EPOCH + 5,
            (by) => {
                by.epoch.presentEpoch(ACCOUNT);
                for (let raise = 0; raise < 3; ++raise) by.epoch.raiseEpoch(ACCOUNT);
            },
        ],
    ];
    /** The two writers that begin an epoch where the account has none, each in a frame of the vault's under another page, with the epoch it begins by the clock. */
    const ANEW = [
        ["its present epoch is asked (`presentEpoch`)", (frame: Place) => void frame.epoch.presentEpoch(ACCOUNT), FIRST_EPOCH],
        ["the account is signed out (`raiseEpoch`)", (frame: Place) => void frame.epoch.raiseEpoch(ACCOUNT), RAISED_FIRST],
    ] as const;
    /** The key of a key file, made up here. */
    const BROUGHT: PrivateKey = { curve: "k1", secret: new Uint8Array(32).fill(9) };
    /** Every epoch something is kept at in `place`: a key's, each account's that a brought key names, a grant's, and the open vault's own. */
    const stampsIn = (place: Place): number[] =>
        [...rows(place).values()].flatMap((row) => {
            const { epoch, broughtFor, cache } = row as { epoch?: unknown; broughtFor?: { epoch?: unknown }[]; cache?: { epoch?: unknown } };
            return [epoch, ...(broughtFor ?? []).map((named) => named.epoch), cache?.epoch].filter((stamp): stamp is number => typeof stamp === "number");
        });

    /**
     * THREE PLACES, EACH WITH STORAGE OF ITS OWN, and what the vault's own code keeps in each at the epoch the account
     * has: in the vault's own storage its signing key and its open vault (it signed in there); under the sign-in page
     * its signing key and a key file's key; under an app's page its grant. THEN THE COOKIE GOES, NOTHING LOOKS, and the
     * epoch is begun anew by `anew` with the clock at its hour. What each place was stamped with, what each found
     * before the cookie went, the epoch after, and what each finds at its next look.
     */
    const keptThenAnew = async (come: (by: Place) => void, anew: (frame: Place) => void) => {
        // (A browser of its own for each: no cookie is there yet, and the clock is at its hour.)
        jar = fakeJar();
        vi.stubGlobal("document", jar.document());
        clock(CLOCK_MS);
        const own = await open("own");
        const under = await open("frame");
        const app = await open("frame");
        come(own);
        await signIn(own, PASSKEY);
        await signIn(under, PASSKEY);
        await at(under).ops.passkeyOp({ op: "pk/keep-brought", account: ACCOUNT, privateKey: exportedKeyPem(BROUGHT.secret) });
        await at(app).grants.keepGrant({
            chainId: CHAIN,
            account: ACCOUNT,
            app: "notes",
            epoch: app.epoch.presentEpoch(ACCOUNT),
            time: Math.floor(Date.now() / 1000),
            partitionSecret: new Uint8Array(32).fill(1),
            signingKey: signingKey(PASSKEY),
            serviceSecret: new Uint8Array(32).fill(2),
            settingsKey: new Uint8Array(32).fill(3),
            imported: {},
            erasable: {},
        });
        /** What each place finds as it next looks: a page of the vault that starts; the frame under the sign-in page asked whether it keeps the account's key and asked to sign with each key; the frame under the app's page asked whose grants it holds. */
        const looks = async () => ({
            own: { named: await pageStarts(own), keys: [...rows(own).keys()].filter((id) => id.startsWith("key:")).length, vault: await vault(own) },
            under: {
                keeps: ((await at(under).ops.passkeyOp({ op: "pk/keeps-account-key", account: ACCOUNT })) as { kept: boolean }).kept,
                signs: await signs(under, signingKey(PASSKEY)),
                signsBrought: await signs(under, BROUGHT),
            },
            app: { held: (await at(app).grants.heldFor("notes", app.epoch.epochs())).map((held) => held.account) },
        });
        const stamps = { own: stampsIn(own), under: stampsIn(under), app: stampsIn(app) };
        const before = await looks();
        jar.remove(COOKIE);
        clock(CLOCK_MS);
        anew(await open("frame"));
        return { stamps, before, epochNow: jar.value(COOKIE), after: await looks() };
    };

    /** For each epoch of `had`: all of it kept at that epoch, the cookie gone, the epoch begun anew by `anew` at `begun`. Each place stood before the cookie went, and none stands after. */
    const nothingStands = async (had: typeof BEFORE, anew: (frame: Place) => void, begun: number) => {
        const said: unknown[] = [];
        for (const [name, , come] of had) said.push({ name, ...(await keptThenAnew(come, anew)) });
        expect(said).toEqual(
            had.map(([name, then]) => ({
                name,
                stamps: { own: [then, then], under: [then, then], app: [then] },
                before: { own: { named: [], keys: 1, vault: "unlocked" }, under: { keeps: true, signs: true, signsBrought: true }, app: { held: [ACCOUNT] } },
                epochNow: String(begun),
                after: { own: { named: [ACCOUNT], keys: 0, vault: "locked" }, under: { keeps: false, signs: "no-key", signsBrought: "no-key" }, app: { held: [] } },
            })),
        );
    };

    for (const [how, anew, begun] of ANEW) {
        it(`${how}: whatever epoch the account had, the one begun is the clock's and above it; the vault's own page that starts takes the key and locks the vault, the frame under the sign-in page says it keeps no key and signs with neither, and the frame under the app's page holds nobody's grant. Before the cookie went each of them stood`, async () => {
            await nothingStands(BEFORE, anew, begun);
        });

        it(`${how}, AND THE EPOCH BEGUN IS UNDER THE ONE ALL OF IT WAS KEPT AT (the clock was set back since that epoch was begun; or raises outran the clock's seconds): nothing of it stands either, place by place as above. A copy stands only at the very epoch it was kept at`, async () => {
            await nothingStands(ABOVE, anew, begun);
        });
    }
});
