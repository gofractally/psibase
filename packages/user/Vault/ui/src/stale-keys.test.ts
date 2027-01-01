// AN ACCOUNT'S SIGNING KEY THAT WAS KEPT BEFORE THE ACCOUNT LEFT THIS BROWSER GOES WHEN ANY PAGE OF THE VAULT IS NEXT
// OPENED, and its vault is locked (keystore.ts `forgetStaleKeys`, `keptStands`; own-page.ts; gofractally/psibase#3190).
//
// Where a browser keeps the vault's frames apart, the frame that is told "the account signed out" cannot reach the
// vault's own storage: it raises the account's epoch, and the key stayed here until the page that hands keys to an
// app was next opened for that very account. What is held here is the rule every page now applies as it starts.
//
// The store is the real one over a stand-in for the browser's database, and the vault is opened and its key kept by
// the real functions, as in dock-grant.test.ts. Each test is the vault's own storage in one browser.
import { bytesToHex, randomBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver } from "./browser.testkit";
import { accountNumber } from "./derive";
import type { PrivateKey } from "./keystore-codec";
import { exportedKeyPem, rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { openVault } from "./vault.testkit";

const CHAIN = new Uint8Array(32).fill(7);
const OTHER_CHAIN = bytesToHex(new Uint8Array(32).fill(8));
const hex = bytesToHex;

const browser = () => {
    const rows = new Map<string, unknown>();
    // (The stand-in the vault's tests share: browser.testkit.ts.)
    (globalThis as { indexedDB?: unknown }).indexedDB = fakeIndexedDBOver(rows);
    return rows;
};

const passkey = (secret: number, account: string) => {
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(secret));
    const n = accountNumber(account);
    return { key: vaultWrapKey(CHAIN, root, n), p: vaultSecretOf(CHAIN, root, n), credentialId: new Uint8Array(16).fill(secret) };
};
const signing = (): PrivateKey => ({ curve: "k1", secret: randomBytes(32) });

let rows: Map<string, unknown>;
let chainAsked = 0;
let session: typeof import("./session");
let store: typeof import("./store");
let keystore: typeof import("./keystore");
/** The vault's own storage in a browser, its modules loaded anew. */
beforeEach(async () => {
    chainAsked = 0;
    rows = browser();
    vi.resetModules();
    vi.stubGlobal("fetch", async (url: string) => {
        if (url !== "/common/chainid") return new Response("", { status: 404 });
        ++chainAsked;
        return new Response(JSON.stringify(hex(CHAIN)));
    });
    const w: Record<string, unknown> = {};
    w.top = w;
    vi.stubGlobal("window", w);
    session = await import("./session");
    store = await import("./store");
    keystore = await import("./keystore");
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/**
 * `account`'s vault here, opened with its passkey, and its signing key kept, BOTH AT `epoch`, as the unlock that signs
 * an account in stamps both by one rule (passkey/ops.ts `stampOf`). None: THE KEY IS KEPT WITH NO EPOCH (a key from
 * before one was stamped); the vault's opening has a stamp all the same, the epoch 1 (no opening is written with
 * none: vault.testkit.ts), so that what locks the vault then is the key's fall.
 */
const signedIn = async (account: string, secret: number, epoch?: number) => {
    const k = passkey(secret, account);
    // (The passkey was found to be the account's: where no vault is kept, one is made.)
    await openVault(session, store, account, k.key, k.credentialId, { derived: k.p, foundOwn: true, ...(epoch === undefined ? {} : { stamp: epoch }) });
    await keystore.keepAccountKey(account, signing(), epoch);
};
/** The names of the signing-key records in the storage, by the account each is kept for ("": none named). */
const keysKept = () => [...rows.entries()].filter(([id]) => id.startsWith("key:")).map(([, row]) => (row as { account?: string }).account ?? "").sort();
/** A key a person brought in at the sign-in page for `account` (a key file), kept as the vault keeps one (`keepBroughtKey`), at `epoch`. The key. */
const brought = async (account: string, epoch: number, key = signing()): Promise<PrivateKey> => {
    await keystore.keepBroughtKey(account, exportedKeyPem(key.secret), epoch);
    return key;
};
/** The signing-key records in the storage, each by the accounts its key was brought in for ("": for none). */
const broughtKept = () =>
    [...rows.entries()]
        .filter(([id]) => id.startsWith("key:"))
        .map(([, row]) => ((row as { broughtFor?: { account: string }[] }).broughtFor ?? []).map((b) => b.account).join("+"))
        .sort();
/** The same storage in a document of the vault's that is loaded WITH NO NETWORK: its modules anew, and every request fails as a browser's does off-line. */
const loadedOffline = async () => {
    vi.resetModules();
    chainAsked = 0;
    vi.stubGlobal("fetch", async () => {
        ++chainAsked;
        throw new TypeError("Failed to fetch");
    });
    session = await import("./session");
    store = await import("./store");
    keystore = await import("./keystore");
};

describe("whether a kept signing key still stands (`keptStands`: the epoch it was kept at, the account's present epoch)", () => {
    it("ONLY WHILE THE ACCOUNT'S EPOCH IS THE ONE THE KEY WAS KEPT AT", () => {
        expect(keystore.keptStands(3, 3)).toBe(true);
        expect(keystore.keptStands(1, 1)).toBe(true);
    });
    it("NOT once the epoch has moved (the account was signed out, its vault locked, keys of it destroyed)", () => {
        expect(keystore.keptStands(3, 4)).toBe(false);
        expect(keystore.keptStands(1, 9)).toBe(false);
    });
    it("NOT where the epoch is UNDER the one the key was kept at (the epoch's cookie went and the epoch was begun anew under it; or the cookie is of an older state than the storage): a number that is not the epoch's is one of an epoch the account has no longer", () => {
        expect([keystore.keptStands(3, 2), keystore.keptStands(9, 1), keystore.keptStands(31_536_015, 31_536_010)]).toEqual([false, false, false]);
    });
    it("NOT where the present epoch cannot be read, and NOT for a key that was kept with no epoch: each counts as behind", () => {
        expect(keystore.keptStands(3, undefined)).toBe(false);
        expect(keystore.keptStands(undefined, 3)).toBe(false);
        expect(keystore.keptStands(undefined, 1)).toBe(false);
        expect(keystore.keptStands(undefined, undefined)).toBe(false);
    });
});

describe("what a page of the vault forgets as it starts (`forgetStaleKeys`)", () => {
    it("NOTHING of an account whose key was kept at its present epoch: the key is kept and its vault stays open", async () => {
        await signedIn("bob", 0x2a, 3);
        expect(await keystore.forgetStaleKeys({ bob: 3 })).toEqual([]);
        expect(keysKept()).toEqual(["bob"]);
        expect(await keystore.keepsAccountKey("bob", { bob: 3 })).toBe(true);
        expect(await session.ownStateOf("bob")).toBe("unlocked");
    });

    it("THE ACCOUNT LEFT SINCE ITS KEY WAS KEPT (its epoch moved): the key's record is deleted and the account's vault is locked, not by its holder; ANOTHER ACCOUNT'S key and vault are as they were", async () => {
        await signedIn("bob", 0x2a, 3);
        await signedIn("carol", 0x2b, 5);
        expect(await keystore.forgetStaleKeys({ bob: 4, carol: 5 })).toEqual(["bob"]);
        expect(keysKept()).toEqual(["carol"]);
        // (Asked with the epoch the key was kept at, where one that is still here stands: it is the record that is gone.)
        expect(await keystore.keepsAccountKey("bob", { bob: 3, carol: 5 })).toBe(false);
        expect(await session.ownStateOf("bob")).toBe("locked");
        // (What the vault keeps is still there, sealed: only the passkey opens it. And it was not its holder's lock.)
        const bob = await store.load(await session.idOf("bob"));
        expect(bob).toBeDefined();
        expect(bob?.lockedAt).toBeUndefined();
        expect(await keystore.keepsAccountKey("carol", { bob: 4, carol: 5 })).toBe(true);
        expect(await session.ownStateOf("carol")).toBe("unlocked");
    });

    it("THE ACCOUNT'S PRESENT EPOCH CANNOT BE READ (no cookie for it): behind, and the same is done", async () => {
        await signedIn("bob", 0x2a, 3);
        await signedIn("carol", 0x2b, 5);
        expect(await keystore.forgetStaleKeys({ carol: 5 })).toEqual(["bob"]);
        expect(keysKept()).toEqual(["carol"]);
        expect(await session.ownStateOf("bob")).toBe("locked");
    });

    it("THE ACCOUNT'S EPOCH IS UNDER THE ONE ITS KEY WAS KEPT AT AND ITS VAULT WAS OPENED AT: the key is not said to be kept and is not read out, and the same is done, the key's record deleted and the vault locked. So is A VAULT THAT IS OPEN WITH NO KEY BESIDE IT, its opening stamped above its account's epoch. ANOTHER ACCOUNT'S key and vault, at its present epoch, are as they were", async () => {
        await signedIn("bob", 0x2a, 7);
        await signedIn("carol", 0x2b, 5);
        const k = passkey(0x2c, "dave");
        await openVault(session, store, "dave", k.key, k.credentialId, { derived: k.p, foundOwn: true, stamp: 9 });
        const now = { bob: 6, carol: 5, dave: 8 };
        // (Whether a key is read out, and nothing of the key: it is the vault's to wipe.)
        const asked = { keeps: await keystore.keepsAccountKey("bob", now), readOut: (await keystore.signingKeyForGrant("bob", now)) !== undefined };
        const gone = (await keystore.forgetStaleKeys(now)).sort();
        const vaults = { bob: await session.ownStateOf("bob"), carol: await session.ownStateOf("carol"), dave: await session.ownStateOf("dave") };
        expect({ asked, gone, keys: keysKept(), vaults }).toEqual({
            asked: { keeps: false, readOut: false },
            gone: ["bob", "dave"],
            keys: ["carol"],
            vaults: { bob: "locked", carol: "unlocked", dave: "locked" },
        });
    });

    it("A KEY KEPT WITH NO EPOCH counts as behind, whatever the account's epoch is now", async () => {
        await signedIn("bob", 0x2a);
        await signedIn("carol", 0x2b, 1);
        expect(await keystore.forgetStaleKeys({ bob: 1, carol: 1 })).toEqual(["bob"]);
        expect(keysKept()).toEqual(["carol"]);
        expect(await session.ownStateOf("bob")).toBe("locked");
        expect(await session.ownStateOf("carol")).toBe("unlocked");
    });

    it("A KEY THAT FELL LOCKS ITS ACCOUNT'S VAULT WHATEVER THE VAULT'S OWN STAMP SAYS: the vault was opened again at the account's present epoch (its opening stands), and the key beside it was kept before", async () => {
        await signedIn("bob", 0x2a, 3);
        const k = passkey(0x2a, "bob");
        await openVault(session, store, "bob", k.key, k.credentialId, { derived: k.p, stamp: 4 });
        expect(await keystore.forgetStaleKeys({ bob: 4 })).toEqual(["bob"]);
        expect(keysKept()).toEqual([]);
        expect(await session.ownStateOf("bob")).toBe("locked");
    });

    it("ONLY ACCOUNTS' KEYS ON THIS CHAIN: a key a caller handed in (it names no account) and a key kept for another chain are not touched", async () => {
        await signedIn("bob", 0x2a, 3);
        const given = { id: "key:given", iv: new Uint8Array(12), data: new Uint8Array(4) };
        const elsewhere = { id: "key:elsewhere", account: "bob", chain: OTHER_CHAIN, epoch: 1, iv: new Uint8Array(12), data: new Uint8Array(4) };
        await store.putRecord(given);
        await store.putRecord(elsewhere);
        expect(await keystore.forgetStaleKeys({ bob: 9 })).toEqual(["bob"]);
        expect(rows.get("key:given")).toEqual(given);
        expect(rows.get("key:elsewhere")).toEqual(elsewhere);
        expect(keysKept()).toEqual(["", "bob"]);
    });

    it("nothing is kept here: nobody is named, and the network is not asked which chain this is", async () => {
        expect(await keystore.forgetStaleKeys({ bob: 4 })).toEqual([]);
        expect(chainAsked).toBe(0);
        expect(rows.size).toBe(0);
    });

    // A KEY A PERSON BROUGHT IN AT THE SIGN-IN PAGE (a key file) names the account it was brought in for and that
    // account's epoch (gofractally/psibase#3409): the same rule is asked of it, account by account.
    it("A KEY BROUGHT IN FOR AN ACCOUNT THAT LEFT SINCE (its epoch moved), and one whose account's epoch cannot be read: each record is deleted and its account named; ONE THAT STANDS is not touched", async () => {
        await brought("bob", 3);
        await brought("carol", 5);
        await brought("dave", 2);
        expect(await keystore.forgetStaleKeys({ bob: 4, carol: 5 })).toEqual(["bob", "dave"]);
        expect(broughtKept()).toEqual(["carol"]);
    });

    it("A KEY BROUGHT IN FOR AN ACCOUNT WHOSE EPOCH IS NOW UNDER THE ONE IT WAS BROUGHT IN AT: its record is deleted and the account named; one brought in at its account's present epoch is not touched", async () => {
        await brought("bob", 7);
        await brought("carol", 5);
        expect({ gone: await keystore.forgetStaleKeys({ bob: 6, carol: 5 }), kept: broughtKept() }).toEqual({ gone: ["bob"], kept: ["carol"] });
    });

    it("ONE KEY BROUGHT IN FOR TWO ACCOUNTS goes when EITHER no longer stands, and only that account is named", async () => {
        const key = await brought("bob", 3);
        await brought("carol", 5, key);
        expect(broughtKept()).toEqual(["bob+carol"]);
        expect(await keystore.forgetStaleKeys({ bob: 3, carol: 6 })).toEqual(["carol"]);
        expect(broughtKept()).toEqual([]);
    });

    it("A RECORD THAT NAMES AN ACCOUNT WITH NO EPOCH (none is written so; a damaged one) is behind, whatever the account's epoch is now", async () => {
        await brought("bob", 3);
        for (const [id, row] of rows) if (id.startsWith("key:")) (row as { broughtFor: unknown }).broughtFor = [{ account: "bob" }];
        expect(await keystore.forgetStaleKeys({ bob: 3 })).toEqual(["bob"]);
        expect(broughtKept()).toEqual([]);
    });

    it("THE RECORD IS ANOTHER ACCOUNT'S OWN KEY TOO (derived from that account's passkey): it goes with the account it was brought in for, and NO VAULT IS LOCKED FOR THAT: the owner's vault is as it was", async () => {
        const k = passkey(0x2a, "alice");
        await openVault(session, store, "alice", k.key, k.credentialId, { derived: k.p, stamp: 3, foundOwn: true });
        const key = signing();
        await keystore.keepAccountKey("alice", { curve: key.curve, secret: key.secret.slice() }, 3);
        await brought("bob", 5, key);
        expect(keysKept()).toEqual(["alice"]);
        expect(await keystore.forgetStaleKeys({ alice: 3, bob: 6 })).toEqual(["bob"]);
        expect(keysKept()).toEqual([]);
        expect(await session.ownStateOf("alice")).toBe("unlocked");
    });
});

// WHAT THE VAULT SAYS IT KEEPS IS WHAT STANDS. A frame of the vault that is kept apart is not reached by the sign-out
// another frame is told of: the account's epoch is raised, and the key's record stays in its storage until something
// asks it to sign. Asked meanwhile whether a key of the account is kept, it said yes, for a key that signs nothing: the
// sign-in page then ended an app's session for a login that could not be signed, and said that the passkey is not
// needed again where the passkey was the only way.
describe("whether a signing key is kept for an account (`keepsAccountKey`): ONLY ONE THAT STANDS, by the account's present epoch as the one who asks reads it", () => {
    it("THE ACCOUNT LEFT SINCE ITS KEY WAS KEPT (its epoch moved): NOT kept, though the key's record is still here; another account's, kept at its present epoch, is. Asking forgets nothing: that is `forgetStaleKeys`", async () => {
        await signedIn("bob", 0x2a, 3);
        await signedIn("carol", 0x2b, 5);
        const now = { bob: 4, carol: 5 };
        expect([await keystore.keepsAccountKey("bob", now), await keystore.keepsAccountKey("carol", now)]).toEqual([false, true]);
        expect(keysKept()).toEqual(["bob", "carol"]);
    });

    it("THE ACCOUNT'S PRESENT EPOCH CANNOT BE READ (no cookie for it): behind, not kept", async () => {
        await signedIn("bob", 0x2a, 3);
        expect(await keystore.keepsAccountKey("bob", {})).toBe(false);
    });

    it("A KEY KEPT WITH NO EPOCH is behind, whatever the account's epoch is now: not kept", async () => {
        await signedIn("bob", 0x2a);
        expect(await keystore.keepsAccountKey("bob", { bob: 1 })).toBe(false);
    });
});

// SIGNING OUT WITH NO NETWORK. The vault asked the network which chain this is before it deleted anything, to spare a
// key kept under the same account's name for another chain. Off-line that question fails, and nothing was deleted: the
// key of somebody leaving a shared machine stayed in the browser. The sparing kept nothing worth keeping: keeping a
// key for an account deletes every other key record of that name whatever its chain (`keepAccountKey`), and a record
// that names another chain is still a key the store signs with (`signWithKept` asks no chain).
describe("an account's key is forgotten (`forgetAccountKey`): EVERY key record of the account goes, and the network is not asked which chain this is", () => {
    it("WITH NO NETWORK, in a document of the vault's loaded off-line: the account's key is gone, another account's stays, and nothing was asked of the network", async () => {
        await signedIn("bob", 0x2a, 3);
        await signedIn("carol", 0x2b, 5);
        await loadedOffline();
        await expect(keystore.forgetAccountKey("bob")).resolves.toBeUndefined();
        expect(keysKept()).toEqual(["carol"]);
        expect(chainAsked).toBe(0);
    });

    it("WHATEVER CHAIN THE RECORD NAMES: a key kept under the account's name for another chain (a host moved to a new chain) goes too; a key a caller handed in names no account and stays", async () => {
        const given = { id: "key:given", iv: new Uint8Array(12), data: new Uint8Array(4) };
        await store.putRecord(given);
        await store.putRecord({ id: "key:elsewhere", account: "bob", chain: OTHER_CHAIN, epoch: 1, iv: new Uint8Array(12), data: new Uint8Array(4) });
        await keystore.forgetAccountKey("bob");
        expect([...rows.keys()].filter((id) => id.startsWith("key:"))).toEqual(["key:given"]);
    });

    it("A KEY THAT WAS BROUGHT IN FOR THE ACCOUNT (a key file) GOES TOO, WITH NO NETWORK; one brought in for another account stays, and nothing was asked of the network", async () => {
        await brought("bob", 3);
        await brought("carol", 5);
        await loadedOffline();
        await expect(keystore.forgetAccountKey("bob")).resolves.toBeUndefined();
        expect(broughtKept()).toEqual(["carol"]);
        expect(chainAsked).toBe(0);
    });
});
