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
// HELD ELSEWHERE, and not said twice here: an open vault takes a new passkey at that passkey's first use, and a locked
// one refuses it (portable.test.ts, "more than one passkey"); the holder's own Lock (own-keys.test.ts, "use nothing of
// a vault that is locked").
import { bytesToHex, hexToBytes, utf8ToBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { accountNumber } from "./derive";
import { DOCK_APP, leftDockAs } from "./enter/dock";
import { type PrivateKey, publicSpki, signedBy } from "./keystore-codec";
import { activeSecret, exportedKeyPem, rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import type { Adopted } from "./passkey/wire";
import type { VaultRecord } from "./store";

const CHAIN = new Uint8Array(32).fill(7);
/** Another chain's id: the host was moved to a new chain, and what the browser kept for the old one is still in it. */
const OTHER_CHAIN = new Uint8Array(32).fill(8);
/** The name of the database the vault's records are in (store.ts). */
const VAULT_DB = "psibase-vault";

type Rows = Map<string, unknown>;
/** What a browser keeps for the vault's host in ONE storage: each database's rows, by the database's name. */
type Kept = Map<string, Rows>;
/** The browser's databases over `kept`, as far as the vault uses them. (No cursor: what is swept with one before a passkey's use is held fails, and the holding goes on, passkey/held.ts.) */
const databases = (kept: Kept) => {
    const request = <T>(tx: { oncomplete?: () => void }, result: T) => {
        const req = { result };
        queueMicrotask(() => tx.oncomplete?.());
        return req;
    };
    const database = (rows: Rows) => ({
        createObjectStore: () => undefined,
        close: () => undefined,
        transaction: () => {
            const tx: { oncomplete?: () => void; onerror?: () => void; objectStore: () => unknown } = {
                objectStore: () => ({
                    get: (id: string) => request(tx, rows.get(id)),
                    // (A row is kept under its own id, or under the key given beside it: what a passkey unlocked, passkey/held.ts.)
                    put: (row: { id?: string }, key = String(row.id)) => (rows.set(key, row), request(tx, key)),
                    // (As the browser's: a row of that id is there already, and the transaction fails.)
                    add: (row: { id: string }) => {
                        if (!rows.has(row.id)) return rows.set(row.id, row), request(tx, row.id);
                        queueMicrotask(() => tx.onerror?.());
                        return { result: undefined };
                    },
                    delete: (id: string) => (rows.delete(id), request(tx, undefined)),
                    getAllKeys: () => request(tx, [...rows.keys()]),
                }),
            };
            return tx;
        },
    });
    return {
        open: (name: string) => {
            if (!kept.has(name)) kept.set(name, new Map());
            const req: { result: ReturnType<typeof database>; onsuccess?: () => void } = { result: database(kept.get(name)!) };
            queueMicrotask(() => req.onsuccess?.());
            return req;
        },
    };
};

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
}

/** What one host's documents share: the cookies. */
let cookies: Map<string, string>;
/** The chain the node says this is, to a document that asks it. */
let node: Uint8Array;
/** The node cannot be reached: every request fails as a browser's does off-line. */
let offline: boolean;
/** Everything that was asked of the node, reached or not. */
let asked: string[];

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
    if (kind === "own") await place.store.markOwnPage();
    return place;
};

beforeEach(() => {
    cookies = new Map();
    node = CHAIN;
    offline = false;
    asked = [];
    vi.stubGlobal("document", {
        get cookie() {
            return [...cookies].map(([name, value]) => `${name}=${value}`).join("; ");
        },
        set cookie(text: string) {
            const [name, value] = text.split(";")[0].split("=");
            cookies.set(name.trim(), value);
        },
    });
    vi.stubGlobal("fetch", async (url: string, init?: RequestInit) => {
        asked.push(`${init?.method ?? "GET"} ${url}`);
        if (offline) throw new TypeError("Failed to fetch");
        if (url === "/common/chainid") return new Response(JSON.stringify(bytesToHex(node)));
        return new Response("", { status: 404 });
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
    secret: activeSecret(CHAIN, rootFrom(CHAIN, new Uint8Array(64).fill(secret)), accountNumber(account), 0n, 0n),
});

/**
 * THE ACCOUNT IS SIGNED IN WITH A PASSKEY, as the sign-in page does it through the frame of the vault's under it: the
 * passkey is used ONCE (what it unlocked is held under a handle), and the vault takes the account in by that handle
 * (`pk/adopt`). What the vault says became of the account's vault.
 */
const signIn = async (place: Place, secret: number, account = ACCOUNT): Promise<Adopted["vault"]> => {
    at(place);
    const used = { credentialId: new Uint8Array(16).fill(secret), secret: new Uint8Array(64).fill(secret), secretIs: "passkey" as const };
    const { handle } = await place.ops.holdAndDescribe(await place.passkey.unlockWith(used));
    return ((await place.ops.passkeyOp({ op: "pk/adopt", handle, account, ownerSeq: "0", activeSeq: "0" })) as Adopted).vault;
};
/** What the plugins' key store is asked, as the frame's worker answers the supervisor's `host` service, with the accounts' epochs as the frame's page reads them at that moment (frame.ts). */
const host = (place: Place, request: Record<string, unknown>) => at(place).answer.answer("host", "host", request as never, place.epoch.epochs());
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
const vault = (place: Place, account = ACCOUNT) => at(place).session.stateOf(account);
/** The account's vault on this chain as its storage keeps it. */
const record = (place: Place) => place.kept.get(VAULT_DB)?.get(`${bytesToHex(CHAIN)}:${ACCOUNT}`) as VaultRecord;
/** A page of the vault starts in `place` (own-page.ts): the accounts whose kept key it took. */
const pageStarts = (place: Place) => at(place).keystore.forgetStaleKeys(place.epoch.epochs());

/** "Sign out" in the dock, told to a frame of the vault's under the dock's pages, as that frame's page does it (frame.ts): the account's epoch is raised, then its worker is told (`ks/left`). */
const dockSignOut = (told: Place) => {
    at(told);
    const request = { op: "ks/left", app: DOCK_APP, account: ACCOUNT };
    if (leftDockAs(request)) told.epoch.raiseEpoch(ACCOUNT);
    return host(told, request);
};
/** "Sign out of this browser" on the sign-in page, told to the frame of the vault's under it (`pk/forget-account`). */
const pageSignOut = (told: Place) => at(told).ops.passkeyOp({ op: "pk/forget-account", account: ACCOUNT });
/** The two sign-outs, each with what it asks of the node for itself: the sign-in page's has the node end the host's session. */
const SIGN_OUTS = [
    ['"Sign out" IN THE DOCK (`ks/left` with the account)', dockSignOut, []],
    ['"Sign out of this browser" ON THE SIGN-IN PAGE (`pk/forget-account`)', pageSignOut, ["POST /common/end-session"]],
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

    for (const [name, out, toldNode] of SIGN_OUTS) {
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

        it(`${name}, WITH NO NETWORK AT ALL, told to a frame that was loaded without it: the account's vault is locked, and so is one kept under the account's name for ANOTHER CHAIN (the host was moved to a new one). The node is not asked which chain this is`, async () => {
            const own = await open("own");
            await signIn(await open("frame", own.kept), PASSKEY);
            // (The same name's vault for another chain, open too: made in a document of this storage that the node told the other id.)
            node = OTHER_CHAIN;
            const moved = await open("own", own.kept);
            const n = accountNumber(ACCOUNT);
            const root = rootFrom(OTHER_CHAIN, new Uint8Array(64).fill(PASSKEY));
            await moved.session.openWith(ACCOUNT, vaultWrapKey(OTHER_CHAIN, root, n), new Uint8Array(16).fill(PASSKEY), false, false, false, vaultSecretOf(OTHER_CHAIN, root, n));
            node = CHAIN;
            expect([await vault(own), await vault(moved)], "before the sign-out").toEqual(["unlocked", "unlocked"]);
            offline = true;
            asked = [];
            await out(await open("frame", own.kept));
            expect(asked).toEqual(toldNode);
            offline = false;
            expect([await vault(own), await vault(moved)]).toEqual(["locked", "locked"]);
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
