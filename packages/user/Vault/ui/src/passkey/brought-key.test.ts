// @vitest-environment node
// A KEY A PERSON BROUGHT IN AT THE SIGN-IN PAGE (a key file) IS KEPT UNDER THE NAME OF THE ACCOUNT IT WAS BROUGHT IN
// FOR, AND GOES WHEN THAT ACCOUNT IS SIGNED OUT OF THIS BROWSER (gofractally/psibase#3409; ops.ts `pk/keep-brought`,
// `pk/drop-brought`; keystore.ts `keepBroughtKey`, `forgetAccountKey`, `signWithKept`).
//
// The pasted key reached the vault through the plugins alone (`ks/import`), which name no account: the record said
// nothing of whose it was, every rule that forgets asks the record for its account, and so neither sign-out reached
// it. The key stayed and signed the next login of the account that had just signed out.
//
// WHAT IS HELD HERE IS HELD AT THE VAULT'S OWN TWO DOORS: the key comes in by the passkey door (ops.ts `passkeyOp`,
// which the frame's page answers to the supervisor's own page alone: ../frame.test.ts) and is asked to sign at the key
// store's door (../answer.ts `answer`, as the frame's worker answers the supervisor's `host` service).
//
// DOCUMENTS OF ONE HOST, as in carried-key.test.ts: the vault's own page and frames of it, each with the real store
// over a stand-in for the browser's database OF ITS OWN and with its modules loaded anew. They share what one host's
// documents share: the node (the chain's id) and the cookies (an account's epoch).
import { bytesToHex, hexToBytes, randomBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { accountNumber } from "../derive";
import { leftDockAs } from "../enter/dock";
import { type PrivateKey, idOfPrivate, publicSpki, signedBy } from "../keystore-codec";
import { exportedKeyPem, privateKeyPem, rootFrom, vaultSecretOf, vaultWrapKey } from "./account-keys";

const CHAIN = new Uint8Array(32).fill(7);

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
            const tx: { oncomplete?: () => void; onerror?: () => void; objectStore: () => unknown } = {
                objectStore: () => ({
                    get: (id: string) => request(tx, rows.get(id)),
                    put: (row: { id: string }) => (rows.set(row.id, row), request(tx, row.id)),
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
    };
    return {
        open: () => {
            const req: { result: typeof db; onsuccess?: () => void } = { result: db };
            queueMicrotask(() => req.onsuccess?.());
            return req;
        },
    };
};

/** One document of the vault's host. */
interface Place {
    rows: Rows;
    window: Record<string, unknown>;
    ops: typeof import("./ops");
    answer: typeof import("../answer");
    keystore: typeof import("../keystore");
    session: typeof import("../session");
    epoch: typeof import("../enter/epoch");
}

/** What one host's documents share. */
let cookies: Map<string, string>;
/** The browser does not keep what a script of the vault's writes into the cookies: a write changes nothing. */
let jarRefuses: boolean;
/** What was asked of the node, but which chain this is. */
let asked: string[];
/** The node cannot be reached: every request fails as a browser's does off-line. */
let offline: boolean;

/** Everything that follows runs in `place`: its window and its database are the ones found. */
const at = (place: Place): Place => {
    (globalThis as { indexedDB?: unknown }).indexedDB = database(place.rows);
    vi.stubGlobal("window", place.window);
    return place;
};

/**
 * A document of the vault's host, its modules loaded anew: the vault's own page (`"own"`), a frame that sees the
 * vault's own storage (`"shared"`: the vault's own page left its mark there, ../place.ts), or a frame whose storage
 * the browser keeps apart (`"apart"`).
 */
const open = async (kind: "own" | "shared" | "apart"): Promise<Place> => {
    const window: Record<string, unknown> = {};
    window.top = kind === "own" ? window : {};
    vi.resetModules();
    const place = { rows: new Map(), window } as Place;
    if (kind === "shared") place.rows.set("own-page", { id: "own-page", at: 1 });
    at(place);
    place.ops = await import("./ops");
    place.answer = await import("../answer");
    place.keystore = await import("../keystore");
    place.session = await import("../session");
    place.epoch = await import("../enter/epoch");
    return place;
};

beforeEach(() => {
    cookies = new Map();
    jarRefuses = false;
    asked = [];
    offline = false;
    vi.stubGlobal("document", {
        get cookie() {
            return [...cookies].map(([name, value]) => `${name}=${value}`).join("; ");
        },
        set cookie(text: string) {
            if (jarRefuses) return;
            const [name, value] = text.split(";")[0].split("=");
            cookies.set(name.trim(), value);
        },
    });
    vi.stubGlobal("fetch", async (url: string, init?: RequestInit) => {
        if (offline) throw new TypeError("Failed to fetch");
        if (url === "/common/chainid") return new Response(JSON.stringify(bytesToHex(CHAIN)));
        asked.push(`${init?.method ?? "GET"} ${url}`);
        return new Response("", { status: 404 });
    });
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

const signing = (): PrivateKey => ({ curve: "k1", secret: randomBytes(32) });
/** The key as a key file holds it, the text a person pastes: PKCS #8 in PEM armor. */
const keyFile = (key: PrivateKey): string => exportedKeyPem(key.secret);

/** The sign-in page hands the vault a key the person pasted for `account` (`pk/keep-brought`): the name of its public key, as the vault answers. */
const bring = async (place: Place, account: string, key: PrivateKey): Promise<string> =>
    ((await at(place).ops.passkeyOp({ op: "pk/keep-brought", account, privateKey: keyFile(key) })) as { publicKey: string }).publicKey;
/** The plugins refused the account: the sign-in page has the vault take the name off again (`pk/drop-brought`). */
const drop = (place: Place, account: string, publicKey: string) => at(place).ops.passkeyOp({ op: "pk/drop-brought", account, publicKey });
/** What the plugins' key store is asked, as the frame's worker answers the supervisor's `host` service, with the accounts' epochs as the frame's page reads them at that moment (../frame.ts). */
const host = (place: Place, request: Record<string, unknown>) => at(place).answer.answer("host", "host", request as never, place.epoch.epochs());
const DIGEST = "11".repeat(32);
/** A signature by the key kept under `key`'s public key, asked as host:crypto asks (`ks/sign`). */
const sign = (place: Place, key: PrivateKey) => host(place, { op: "ks/sign", digest: DIGEST, publicKey: bytesToHex(publicSpki(key)) });
/** Whether what `ks/sign` answers is that key's signature over the digest. */
const signs = async (place: Place, key: PrivateKey): Promise<boolean> =>
    signedBy(key, hexToBytes(DIGEST), hexToBytes(((await sign(place, key)) as { signature: string }).signature));
/** The plugins hand a key in, as host:crypto does once it has checked the name and the key (`ks/import`). */
const pluginsImport = (place: Place, key: PrivateKey) => host(place, { op: "ks/import", privateKey: keyFile(key) });
/** "Sign out" in the dock, told to a frame of the vault's under the dock's pages, as that frame's page does it (../frame.ts): the account's epoch is raised, then its worker is told (`ks/left`). */
const dockSignOut = (place: Place, account: string) => {
    at(place);
    const request = { op: "ks/left", app: "home", account };
    if (leftDockAs(request)) place.epoch.raiseEpoch(account);
    return host(place, request);
};
/** "Sign out" on the sign-in page, told to the frame of the vault's under it (`pk/forget-account`). */
const pageSignOut = (place: Place, account: string) => at(place).ops.passkeyOp({ op: "pk/forget-account", account });
/** The signing-key records a place keeps: each by the name of its public key, the account whose own it is, and the accounts it was brought in for. */
const kept = (place: Place) =>
    [...place.rows.entries()]
        .filter(([id]) => id.startsWith("key:"))
        .map(([id, row]) => ({ key: id.slice("key:".length), own: (row as { account?: string }).account, broughtFor: (row as { broughtFor?: unknown }).broughtFor }));
/** How `run` failed: its code and its words. Nothing where it did not fail. */
const failure = (run: Promise<unknown>): Promise<{ code: unknown; message: string } | undefined> =>
    run.then(
        () => undefined,
        (e) => ({ code: (e as { code?: unknown }).code, message: (e as Error).message }),
    );
/** In the vault's own storage: `account`'s vault, opened with its passkey, and `key` kept as its own signing key at its present epoch. */
const ownKey = async (place: Place, account: string, secret: number, key: PrivateKey) => {
    at(place);
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(secret));
    const n = accountNumber(account);
    await place.session.openWith(account, vaultWrapKey(CHAIN, root, n), new Uint8Array(16).fill(secret), false, false, false, vaultSecretOf(CHAIN, root, n));
    await place.keystore.keepAccountKey(account, { curve: key.curve, secret: key.secret.slice() }, place.epoch.presentEpoch(account));
};

describe("A KEY BROUGHT IN FOR AN ACCOUNT (`pk/keep-brought`) is kept under that account's name, at the account's present epoch", () => {
    it("the vault answers the name of its public key, keeps the key for that account, and signs with it as host:crypto asks", async () => {
        const frame = await open("shared");
        const key = signing();
        expect(await bring(frame, "alice", key)).toBe(idOfPrivate(key));
        expect(kept(frame)).toEqual([{ key: idOfPrivate(key), own: undefined, broughtFor: [{ account: "alice", epoch: 1 }] }]);
        expect(await signs(frame, key)).toBe(true);
    });

    it("AT THE EPOCH THE ACCOUNT HAS NOW, where it has one already (it was signed out of this browser before): the key stands from there", async () => {
        const frame = await open("apart");
        frame.epoch.presentEpoch("alice");
        frame.epoch.raiseEpoch("alice");
        const key = signing();
        await bring(frame, "alice", key);
        expect(kept(frame)).toEqual([{ key: idOfPrivate(key), own: undefined, broughtFor: [{ account: "alice", epoch: 2 }] }]);
        expect(await signs(frame, key)).toBe(true);
    });

    it("THE PLUGINS HAND THE SAME KEY IN AFTERWARDS (`ks/import`): they are answered as before, and the record keeps the account's name and its epoch", async () => {
        const frame = await open("shared");
        const key = signing();
        await bring(frame, "alice", key);
        expect(await pluginsImport(frame, key)).toEqual({ publicKey: idOfPrivate(key) });
        expect(kept(frame)).toEqual([{ key: idOfPrivate(key), own: undefined, broughtFor: [{ account: "alice", epoch: 1 }] }]);
        expect(await signs(frame, key)).toBe(true);
    });

    it("A KEY THE PLUGINS HANDED IN BEFORE, kept under no name, is named when the person brings it for the account", async () => {
        const frame = await open("shared");
        const key = signing();
        await pluginsImport(frame, key);
        expect(kept(frame)).toEqual([{ key: idOfPrivate(key), own: undefined, broughtFor: undefined }]);
        await bring(frame, "alice", key);
        expect(kept(frame)).toEqual([{ key: idOfPrivate(key), own: undefined, broughtFor: [{ account: "alice", epoch: 1 }] }]);
        expect(await signs(frame, key)).toBe(true);
    });

    it("BROUGHT AGAIN FOR THE SAME ACCOUNT after the account's epoch moved: the account is named once, at the epoch it has now", async () => {
        const frame = await open("apart");
        const key = signing();
        await bring(frame, "alice", key);
        frame.epoch.raiseEpoch("alice");
        await bring(frame, "alice", key);
        expect(kept(frame)).toEqual([{ key: idOfPrivate(key), own: undefined, broughtFor: [{ account: "alice", epoch: 2 }] }]);
        expect(await signs(frame, key)).toBe(true);
    });
});

describe("WHAT THE VAULT REFUSES TO KEEP, IN FIXED WORDS THAT HOLD NOTHING OF THE KEY", () => {
    const NOT_A_KEY = { code: "invalid-input", message: "That is not a private key the vault can keep." };
    const keep = (place: Place, account: unknown, privateKey: unknown) => failure(at(place).ops.passkeyOp({ op: "pk/keep-brought", account, privateKey } as never));

    it("what is no account's name: refused as every request of this door that names one is, and nothing is kept", async () => {
        const frame = await open("shared");
        const text = keyFile(signing());
        for (const account of ["Not A Name", "alice-", "al--ice", "a".repeat(25), "", 7]) expect(await keep(frame, account, text), String(account)).toEqual({ code: "invalid-input", message: "not an account" });
        expect(kept(frame)).toEqual([]);
    });

    it("what is no private key, whatever is wrong with it: ONE sentence, the same for each", async () => {
        const frame = await open("shared");
        const key = signing();
        const text = keyFile(key);
        const armor = (body: string) => `-----BEGIN PRIVATE KEY-----\n${body}\n-----END PRIVATE KEY-----\n`;
        const damaged: [string, unknown][] = [
            ["the file cut off before its last line", text.slice(0, text.indexOf("-----END"))],
            ["the key's bytes as bare text, in no armor", bytesToHex(key.secret)],
            ["armor around what is not base64", armor(`${bytesToHex(key.secret)}!!`)],
            ["armor around the PUBLIC key", armor(btoa(String.fromCharCode(...publicSpki(key))))],
            ["a key that is no point's (all zero)", privateKeyPem(new Uint8Array(32))],
            ["no text at all", 7],
            ["nothing", undefined],
        ];
        for (const [what, given] of damaged) expect(await keep(frame, "alice", given), what).toEqual(NOT_A_KEY);
        // (And the whole file is a key the vault keeps: what was refused above was each damage, not the key.)
        expect(await bring(frame, "alice", key)).toBe(idOfPrivate(key));
    });

    it("`pk/drop-brought`: what is no account's name, and what is not the name of a public key as the vault answered it, in fixed words", async () => {
        const frame = await open("shared");
        const key = signing();
        const id = await bring(frame, "alice", key);
        expect(await failure(drop(frame, "Not A Name", id))).toEqual({ code: "invalid-input", message: "not an account" });
        for (const name of [keyFile(key), bytesToHex(key.secret), `k1:${bytesToHex(key.secret)}`, "", 7])
            expect(await failure(drop(frame, "alice", name as string)), String(name).slice(0, 12)).toEqual({ code: "invalid-input", message: "not the name of a public key" });
    });
});

describe("THE BROWSER DOES NOT KEEP WHAT THE VAULT HAS TO REMEMBER ABOUT THE ACCOUNT (its cookie is refused): the key is NOT kept, and the vault says so", () => {
    // (The words go to the person as they are: the sign-in page shows a failure of this door's that has no code of
    // the door's own by its message, as it shows the sign-out's in such a browser. A code would have them replaced.)
    const NOT_KEPT = { code: undefined, message: "This browser did not keep what the vault has to remember about alice, so the key was not kept here." };

    it("`pk/keep-brought` fails in words that name the account and hold nothing of the key; no record is written", async () => {
        const frame = await open("shared");
        jarRefuses = true;
        expect(await failure(at(frame).ops.passkeyOp({ op: "pk/keep-brought", account: "alice", privateKey: keyFile(signing()) }))).toEqual(NOT_KEPT);
        expect(kept(frame)).toEqual([]);
    });

    it("the same in a frame kept apart, where a key kept with nothing to judge it by would sign out of reach of every sign-out", async () => {
        const frame = await open("apart");
        const key = signing();
        jarRefuses = true;
        expect(await failure(at(frame).ops.passkeyOp({ op: "pk/keep-brought", account: "alice", privateKey: keyFile(key) }))).toEqual(NOT_KEPT);
        expect(kept(frame)).toEqual([]);
    });

    it("WHERE THE BROWSER KEEPS IT the key is kept: the refusal above was the cookie's", async () => {
        const frame = await open("shared");
        const key = signing();
        expect(await bring(frame, "alice", key)).toBe(idOfPrivate(key));
        expect(cookies.get("__Host-VE-alice")).toBe("1");
    });
});

describe("SIGNED OUT: the vault keeps no key that was brought in for the account, and another account's stays", () => {
    it('"Sign out" IN THE DOCK (`ks/left` with the account): the key signed before; it signs nothing after, its record is gone, and the other account\'s key is kept as before', async () => {
        const frame = await open("shared");
        const [alice, bob] = [signing(), signing()];
        await bring(frame, "alice", alice);
        await bring(frame, "bob", bob);
        expect(await signs(frame, alice)).toBe(true);
        await dockSignOut(frame, "alice");
        await expect(sign(frame, alice)).rejects.toMatchObject({ code: "no-key" });
        expect(kept(frame)).toEqual([{ key: idOfPrivate(bob), own: undefined, broughtFor: [{ account: "bob", epoch: 1 }] }]);
    });

    it('"Sign out" ON THE SIGN-IN PAGE (`pk/forget-account`): the same', async () => {
        const frame = await open("shared");
        const [alice, bob] = [signing(), signing()];
        await bring(frame, "alice", alice);
        await bring(frame, "bob", bob);
        expect(await signs(frame, alice)).toBe(true);
        await pageSignOut(frame, "alice");
        await expect(sign(frame, alice)).rejects.toMatchObject({ code: "no-key" });
        expect(kept(frame)).toEqual([{ key: idOfPrivate(bob), own: undefined, broughtFor: [{ account: "bob", epoch: 1 }] }]);
    });

    it("AFTER THE PLUGINS TOOK THE KEY TOO (`ks/import`), as a whole sign-in with a key file leaves it: the sign-out still takes it", async () => {
        const frame = await open("shared");
        const key = signing();
        await bring(frame, "alice", key);
        await pluginsImport(frame, key);
        await dockSignOut(frame, "alice");
        await expect(sign(frame, key)).rejects.toMatchObject({ code: "no-key" });
    });

    it("WITH NO NETWORK the sign-in page's sign-out takes it all the same: the node could not be asked anything", async () => {
        const frame = await open("shared");
        const key = signing();
        await bring(frame, "alice", key);
        offline = true;
        await expect(pageSignOut(frame, "alice")).resolves.toEqual({});
        expect(kept(frame)).toEqual([]);
    });

    it("WHERE THE BROWSER DOES NOT KEEP THE RAISED EPOCH the sign-in page's sign-out fails in the vault's words, HAVING TAKEN THE KEY HERE: said, not silent", async () => {
        const frame = await open("shared");
        const key = signing();
        await bring(frame, "alice", key);
        jarRefuses = true;
        await expect(pageSignOut(frame, "alice")).rejects.toThrow("This browser did not keep what the vault has to remember about alice");
        expect(kept(frame)).toEqual([]);
    });
});

describe("ONE KEY FOR TWO ACCOUNTS: the vault signs by public key and cannot tell for whom, so the key goes when EITHER signs out", () => {
    const both = async () => {
        const frame = await open("shared");
        const key = signing();
        await bring(frame, "alice", key);
        await bring(frame, "bob", key);
        return { frame, key };
    };

    it("the one record names both accounts, each with its own epoch", async () => {
        const { frame, key } = await both();
        expect(kept(frame)).toEqual([
            {
                key: idOfPrivate(key),
                own: undefined,
                broughtFor: [
                    { account: "alice", epoch: 1 },
                    { account: "bob", epoch: 1 },
                ],
            },
        ]);
        expect(await signs(frame, key)).toBe(true);
    });

    it("the account it was brought in for FIRST signs out: the key signs nothing", async () => {
        const { frame, key } = await both();
        await dockSignOut(frame, "alice");
        await expect(sign(frame, key)).rejects.toMatchObject({ code: "no-key" });
    });

    it("the account it was brought in for LAST signs out: the same", async () => {
        const { frame, key } = await both();
        await dockSignOut(frame, "bob");
        await expect(sign(frame, key)).rejects.toMatchObject({ code: "no-key" });
    });
});

describe("THE KEY BROUGHT IN IS ONE THE VAULT KEEPS AS AN ACCOUNT'S OWN (derived from that account's passkey)", () => {
    it("brought in for THAT account: the record stays the account's own, as it was; its sign-out takes it as before", async () => {
        const own = await open("own");
        const key = signing();
        await ownKey(own, "alice", 0x2a, key);
        expect(await bring(own, "alice", key)).toBe(idOfPrivate(key));
        expect(kept(own)).toEqual([{ key: idOfPrivate(key), own: "alice", broughtFor: undefined }]);
        await pageSignOut(own, "alice");
        expect(kept(own)).toEqual([]);
    });

    it("brought in for ANOTHER account: the record is still the first account's own, and names the other; THE OTHER'S SIGN-OUT TAKES IT (the first one's passkey brings its key back)", async () => {
        const own = await open("own");
        const key = signing();
        await ownKey(own, "alice", 0x2a, key);
        await bring(own, "bob", key);
        expect(kept(own)).toEqual([{ key: idOfPrivate(key), own: "alice", broughtFor: [{ account: "bob", epoch: 1 }] }]);
        await pageSignOut(own, "bob");
        expect(kept(own)).toEqual([]);
    });

    it("and the first account's key KEPT ANEW by its passkey (`keepAccountKey`) keeps the other's name: the other's sign-out still takes it", async () => {
        const own = await open("own");
        const key = signing();
        await ownKey(own, "alice", 0x2a, key);
        await bring(own, "bob", key);
        await at(own).keystore.keepAccountKey("alice", { curve: key.curve, secret: key.secret.slice() }, own.epoch.presentEpoch("alice"));
        expect(kept(own)).toEqual([{ key: idOfPrivate(key), own: "alice", broughtFor: [{ account: "bob", epoch: 1 }] }]);
        await pageSignOut(own, "bob");
        expect(kept(own)).toEqual([]);
    });
});

describe("KEPT APART: the frame that is told of the sign-out cannot reach this frame's storage; the account's epoch is all that crosses", () => {
    /** The sign-out, told to another frame of the vault's (its own storage, the same cookies). */
    const signedOutElsewhere = async (account: string) => void (await pageSignOut(await open("apart"), account));

    it("THE COPY SIGNS NOTHING ONCE THE ACCOUNT'S EPOCH HAS MOVED: it is deleted at its next use, and the old number does not bring it back; another account's brought key signs as before", async () => {
        const frame = await open("apart");
        const [alice, carol] = [signing(), signing()];
        await bring(frame, "alice", alice);
        await bring(frame, "carol", carol);
        expect(await signs(frame, alice)).toBe(true);
        // (This frame is told nothing: the record is still in its storage when it is next asked to sign.)
        await signedOutElsewhere("alice");
        await expect(sign(frame, alice)).rejects.toMatchObject({ code: "no-key" });
        cookies.set("__Host-VE-alice", "1");
        await expect(sign(frame, alice)).rejects.toMatchObject({ code: "no-key" });
        expect(await signs(frame, carol)).toBe(true);
    });

    it("AN EPOCH THAT CANNOT BE READ counts as moved: the copy signs nothing and is deleted", async () => {
        const frame = await open("apart");
        const key = signing();
        await bring(frame, "alice", key);
        cookies.delete("__Host-VE-alice");
        await expect(sign(frame, key)).rejects.toMatchObject({ code: "no-key" });
        expect(kept(frame)).toEqual([]);
    });

    it("ONE KEY FOR TWO ACCOUNTS, kept apart: it signs nothing once EITHER account's epoch has moved", async () => {
        const frame = await open("apart");
        const key = signing();
        await bring(frame, "alice", key);
        await bring(frame, "bob", key);
        expect(await signs(frame, key)).toBe(true);
        await signedOutElsewhere("bob");
        await expect(sign(frame, key)).rejects.toMatchObject({ code: "no-key" });
        expect(kept(frame)).toEqual([]);
    });

    it("A RECORD THAT NAMES AN ACCOUNT WITH NO EPOCH (none is written so; a damaged one) is behind: it signs nothing and is deleted", async () => {
        const frame = await open("apart");
        const key = signing();
        const id = await bring(frame, "alice", key);
        (frame.rows.get(`key:${id}`) as { broughtFor: unknown }).broughtFor = [{ account: "alice" }];
        await expect(sign(frame, key)).rejects.toMatchObject({ code: "no-key" });
        expect(kept(frame)).toEqual([]);
    });
});

describe("THE PLUGINS REFUSED THE ACCOUNT (`pk/drop-brought`): the name comes off again", () => {
    it("a record left naming nobody is deleted", async () => {
        const frame = await open("shared");
        const key = signing();
        const id = await bring(frame, "alice", key);
        expect(await drop(frame, "alice", id)).toEqual({});
        expect(kept(frame)).toEqual([]);
    });

    it("AFTER THE PLUGINS HAD TAKEN THE KEY (`ks/import`) and then failed: nothing of it is left under no name either", async () => {
        const frame = await open("shared");
        const key = signing();
        const id = await bring(frame, "alice", key);
        await pluginsImport(frame, key);
        await drop(frame, "alice", id);
        expect(kept(frame)).toEqual([]);
    });

    it("ANOTHER ACCOUNT the key was brought in for stays named, and the key signs", async () => {
        const frame = await open("shared");
        const key = signing();
        const id = await bring(frame, "alice", key);
        await bring(frame, "bob", key);
        await drop(frame, "bob", id);
        expect(kept(frame)).toEqual([{ key: id, own: undefined, broughtFor: [{ account: "alice", epoch: 1 }] }]);
        expect(await signs(frame, key)).toBe(true);
    });

    it("A RECORD THAT IS AN ACCOUNT'S OWN stays that account's, without the name that came off", async () => {
        const own = await open("own");
        const key = signing();
        await ownKey(own, "alice", 0x2a, key);
        const id = await bring(own, "bob", key);
        await drop(own, "bob", id);
        expect(kept(own)).toEqual([{ key: id, own: "alice", broughtFor: undefined }]);
        expect(await at(own).keystore.keepsAccountKey("alice", own.epoch.epochs())).toBe(true);
    });

    it("NAMING AN ACCOUNT THE KEY WAS NOT BROUGHT IN FOR, or a key that is not kept, changes nothing", async () => {
        const frame = await open("shared");
        const [key, other] = [signing(), signing()];
        const id = await bring(frame, "alice", key);
        expect(await drop(frame, "carol", id)).toEqual({});
        expect(await drop(frame, "alice", idOfPrivate(other))).toEqual({});
        expect(kept(frame)).toEqual([{ key: id, own: undefined, broughtFor: [{ account: "alice", epoch: 1 }] }]);
        // (Nor is a key the plugins handed in under no name taken by it.)
        await pluginsImport(frame, other);
        await drop(frame, "alice", idOfPrivate(other));
        expect(kept(frame).map((k) => k.key).sort()).toEqual([id, idOfPrivate(other)].sort());
    });
});

// THE PAGE CLOSED BETWEEN THE TWO STEPS. The sign-in page hands the key to the vault first and tells the plugins
// after, so that an account is never signed in with its key under no name. Where the page is closed in between, the
// plugins' check of the name and the key never came, and nobody asks for the name to come off.
describe("A KEY BROUGHT IN WHOSE PLUGINS' CHECK NEVER CAME (the page was closed in between)", () => {
    it("STAYS, NAMED, WHILE THE ACCOUNT'S EPOCH STANDS: a page of the vault that starts does not take it, and it signs. As an account's own key the vault kept before the plugins were told does", async () => {
        const own = await open("own");
        const key = signing();
        await bring(own, "alice", key);
        expect(await at(own).keystore.forgetStaleKeys(own.epoch.epochs())).toEqual([]);
        expect(kept(own)).toEqual([{ key: idOfPrivate(key), own: undefined, broughtFor: [{ account: "alice", epoch: 1 }] }]);
        expect(await signs(own, key)).toBe(true);
    });

    it("IT GOES AT THAT ACCOUNT'S NEXT SIGN-OUT HERE, by the dock's or the sign-in page's", async () => {
        const [byDock, byPage] = [await open("shared"), await open("shared")];
        const key = signing();
        await bring(byDock, "alice", key);
        await dockSignOut(byDock, "alice");
        expect(kept(byDock)).toEqual([]);
        await bring(byPage, "alice", key);
        await pageSignOut(byPage, "alice");
        expect(kept(byPage)).toEqual([]);
    });

    it("OR WHEN ITS EPOCH MOVES: the next page of the vault that starts takes it", async () => {
        const own = await open("own");
        const key = signing();
        await bring(own, "alice", key);
        own.epoch.raiseEpoch("alice");
        expect(await at(own).keystore.forgetStaleKeys(own.epoch.epochs())).toEqual(["alice"]);
        expect(kept(own)).toEqual([]);
    });
});
