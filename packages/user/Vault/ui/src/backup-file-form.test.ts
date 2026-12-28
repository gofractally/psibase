// A BACKUP FILE IS INPUT FROM OUTSIDE: ITS FORM IS CHECKED WHOLE BEFORE ITS PASSWORD IS USED (session.ts `restoreVault`;
// gofractally/psibase#3461).
//
// EVERY FAULT OF THE FILE SAYS THE FILE'S SENTENCE: no key function named, numbers the hashing does not take, text
// that is not hex where bytes belong. No password could open such a file, so the password's sentence would send the
// person to look for another password. The password is not used at all for it, and no number of a file reaches the
// hashing unchecked. The password's sentence is left for what only the password can tell: a file that is well formed
// and does not open.
//
// The store is the real one over a stand-in for the browser's database. THE PASSWORD'S KEY FUNCTION IS A STAND-IN
// THAT COUNTS (the real one takes a second or two and 128 MB a time): one key for one password, salt and set of
// numbers, as the real one gives; `hashed` says how often a password was put through it, and `numbers` what numbers
// it was last handed. WHAT THE REAL ONE REFUSES IS NOT ITS PART: that no number it would refuse reaches it is held by
// the rows below (each fault: no password hashed), and that the reader's lines cover what the real one checks is by
// reading it (@noble/hashes 1.8.0 scrypt.js `scryptInit`).
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { accountNumber } from "./derive";
import { fakeDatabase } from "./fake-database";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { openVault } from "./vault.testkit";

/** How often a password was put through the key function, the numbers it was last handed, and what it fails with (nothing: it answers). */
const hashing = vi.hoisted(() => ({ hashed: 0, numbers: undefined as unknown, fails: undefined as string | undefined }));
vi.mock("@noble/hashes/scrypt", async () => {
    const { sha256 } = await import("@noble/hashes/sha256");
    const { concatBytes, utf8ToBytes } = await import("@noble/hashes/utils");
    return {
        scryptAsync: async (password: Uint8Array, salt: Uint8Array, numbers: { N: number; r: number; p: number; dkLen: number }) => {
            ++hashing.hashed;
            hashing.numbers = { ...numbers };
            if (hashing.fails !== undefined) throw new Error(hashing.fails);
            return sha256(concatBytes(password, salt, utf8ToBytes(`${numbers.N}/${numbers.r}/${numbers.p}/${numbers.dkLen}`)));
        },
    };
});

const CHAIN = new Uint8Array(32).fill(7);
const PASSWORD = "correct horse battery";
/** What the reader says of a file it cannot read, and of a file its password does not open. */
const THE_FILE = "This backup was made in a way this version cannot read.";
const THE_PASSWORD = "The password does not open that backup.";

let session: typeof import("./session");
let store: typeof import("./store");
/** A browser that keeps nothing yet. */
const anotherBrowser = async () => {
    vi.resetModules();
    vi.stubGlobal("indexedDB", fakeDatabase());
    session = await import("./session");
    store = await import("./store");
};
/** The network the browser is on, from the next browser on. */
const onNetwork = (chain: Uint8Array) => vi.stubGlobal("fetch", async () => new Response(JSON.stringify(bytesToHex(chain))));
beforeEach(async () => {
    hashing.hashed = 0;
    hashing.fails = undefined;
    onNetwork(CHAIN);
    await anotherBrowser();
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

const id = (account: string) => `${bytesToHex(CHAIN)}:${account}`;
/** What opens an account's vault: the wrap key and the vault's secret, as passkey/ops.ts `openVaultWith` makes them. */
const opener = (account: string) => {
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(0x11));
    const n = accountNumber(account);
    return { key: vaultWrapKey(CHAIN, root, n), p: vaultSecretOf(CHAIN, root, n), credentialId: new Uint8Array(16).fill(0x11) };
};
/** The account's passkey, found to be the account's, is used: its vault is made or opened, just now. What became of it. */
const passkeyUsed = (account: string) => {
    const o = opener(account);
    return openVault(session, store, account, o.key, o.credentialId, { fresh: true, derived: o.p, foundOwn: true });
};

type Fields = Record<string, unknown>;
/** The backup file of `account`'s vault, as the vault writes it: its fields. With something kept in the vault, so that the file carries a state. */
const fileOf = async (account: string): Promise<Fields> => {
    await passkeyUsed(account);
    await session.createErasable(account, "notes", "erasable/diary");
    const file = JSON.parse(await session.backupFile(account, PASSWORD)) as Fields;
    expect(Object.keys(file)).toEqual(["kind", "version", "chainId", "account", "kdf", "nonce", "data", "state"]);
    return file;
};
/**
 * `file` is given on THE BROWSER THAT IS THERE, with `password`: what the reader ended with (nothing: it took the
 * file), how often a password was hashed for it, and whether a vault is held from it for the passkey. WHAT IS HELD IS
 * TAKEN HERE, so nothing of this file is held when the next one is given.
 */
const givenHere = async (file: unknown, password = PASSWORD) => {
    hashing.hashed = 0;
    const ended = await session.restoreVault("alice", typeof file === "string" ? file : JSON.stringify(file), password).then(
        () => undefined,
        (e: unknown) => (e instanceof Error ? e.message : String(e)),
    );
    const hashed = hashing.hashed;
    return { ended, hashed, held: (await store.takeRestore(id("alice"))) !== undefined };
};
/** The same on a browser of its own, which has no vault of alice's and holds nothing. */
const given = async (file: unknown, password = PASSWORD) => {
    await anotherBrowser();
    return givenHere(file, password);
};

const kdfOf = (file: Fields) => file.kdf as Fields;
const stateOf = (file: Fields) => file.state as Fields;
/** A FAULT OF THE FILE: what it is, and the file with it. Everything else of the file is as the vault wrote it. */
const FAULTS: [string, (file: Fields) => Fields][] = [
    ["no key function is named", ({ kdf: _gone, ...rest }) => rest],
    ["the key function is no object", (file) => ({ ...file, kdf: "scrypt" })],
    ["the key function is none", (file) => ({ ...file, kdf: null })],
    ["a key function this version does not know", (file) => ({ ...file, kdf: { ...kdfOf(file), name: "argon2id" } })],
    ["N is text", (file) => ({ ...file, kdf: { ...kdfOf(file), N: "131072" } })],
    ["N is not there", (file) => ({ ...file, kdf: { ...kdfOf(file), N: undefined } })],
    ["N is no whole number", (file) => ({ ...file, kdf: { ...kdfOf(file), N: 131072.5 } })],
    ["N is no power of two", (file) => ({ ...file, kdf: { ...kdfOf(file), N: 98304 } })],
    ["N is 1", (file) => ({ ...file, kdf: { ...kdfOf(file), N: 1 } })],
    ["N is 0", (file) => ({ ...file, kdf: { ...kdfOf(file), N: 0 } })],
    ["N is below 0", (file) => ({ ...file, kdf: { ...kdfOf(file), N: -131072 } })],
    ["N is above 2^20", (file) => ({ ...file, kdf: { ...kdfOf(file), N: 2 ** 21, r: 1 } })],
    ["r is 0", (file) => ({ ...file, kdf: { ...kdfOf(file), r: 0 } })],
    ["r is no whole number", (file) => ({ ...file, kdf: { ...kdfOf(file), r: 1.5 } })],
    ["r is text", (file) => ({ ...file, kdf: { ...kdfOf(file), r: "8" } })],
    ["r is above 16", (file) => ({ ...file, kdf: { ...kdfOf(file), N: 1024, r: 32 } })],
    ["p is 0", (file) => ({ ...file, kdf: { ...kdfOf(file), p: 0 } })],
    ["p is no whole number", (file) => ({ ...file, kdf: { ...kdfOf(file), p: 2.5 } })],
    ["p is above 4", (file) => ({ ...file, kdf: { ...kdfOf(file), p: 8 } })],
    ["N times r is above 2^21: N 2^20, r 4", (file) => ({ ...file, kdf: { ...kdfOf(file), N: 2 ** 20, r: 4 } })],
    ["N times r is above 2^21: N 2^18, r 16", (file) => ({ ...file, kdf: { ...kdfOf(file), N: 2 ** 18, r: 16 } })],
    ["the salt is not hex", (file) => ({ ...file, kdf: { ...kdfOf(file), salt: "not hex at all!!" } })],
    ["the salt is half a byte too long", (file) => ({ ...file, kdf: { ...kdfOf(file), salt: `${String(kdfOf(file).salt)}a` } })],
    ["the salt is no text", (file) => ({ ...file, kdf: { ...kdfOf(file), salt: 7 } })],
    ["the nonce is not hex", (file) => ({ ...file, nonce: "zz".repeat(12) })],
    ["the nonce is a byte short", (file) => ({ ...file, nonce: String(file.nonce).slice(2) })],
    ["the nonce is a byte long", (file) => ({ ...file, nonce: `${String(file.nonce)}00` })],
    ["the nonce is not there", ({ nonce: _gone, ...rest }) => rest],
    ["the sealed bytes are not hex", (file) => ({ ...file, data: `zz${String(file.data).slice(2)}` })],
    ["the sealed bytes are no text", (file) => ({ ...file, data: [1, 2, 3] })],
    ["the state is none", (file) => ({ ...file, state: null })],
    ["the state is no object", (file) => ({ ...file, state: false })],
    ["the state's nonce is not hex", (file) => ({ ...file, state: { ...stateOf(file), nonce: "zz".repeat(12) } })],
    ["the state's bytes are not hex", (file) => ({ ...file, state: { ...stateOf(file), data: "zz" } })],
    ["the state's bytes are not there", (file) => ({ ...file, state: { nonce: stateOf(file).nonce } })],
];

describe("A BACKUP FILE WITH A FAULT OF ITS OWN, given with the right password: the reader says the FILE's sentence, no password is hashed for it, and nothing is held", () => {
    it("each fault, the rest of the file as the vault wrote it. (The file as it was written is taken, and so is one with no state: one password hashed, a vault held from it.)", async () => {
        const file = await fileOf("alice");
        expect(await given(file)).toEqual({ ended: undefined, hashed: 1, held: true });
        // (So is a file with no state at all, as a vault that keeps nothing writes it.)
        const { state: _none, ...bare } = file;
        expect(await given(bare)).toEqual({ ended: undefined, hashed: 1, held: true });
        // ONE BROWSER FOR ALL THE FAULTS, with no vault of alice's and nothing held. What a fault's file would leave
        // there does not hide in the next row: a vault HELD from it is taken with its own row; a vault MADE from it
        // has every file after it refused in another sentence, and is looked for once more after the last.
        await anotherBrowser();
        const said: unknown[] = [];
        for (const [fault, withIt] of FAULTS) said.push({ fault, ...(await givenHere(withIt(file))) });
        expect({ said, vaultLeft: await store.load(id("alice")) }).toEqual({ said: FAULTS.map(([fault]) => ({ fault, ended: THE_FILE, hashed: 0, held: false })), vaultLeft: undefined });
    });
});

describe("A FILE WHOSE NUMBERS ARE AT THE BOUNDS IS STILL READ: its form is no fault, and the password is hashed once, with the file's own numbers", () => {
    it("the least the hashing takes (N 2, r 1, p 1), the most work this version reads (N 2^20 with r 2, and N 2^17 with r 16), and the most p (4): each ends with the password's sentence, since a key made with other numbers than the file was sealed with does not open it", async () => {
        const file = await fileOf("alice");
        const ROWS = [
            { N: 2, r: 1, p: 1 },
            { N: 2 ** 20, r: 2, p: 1 },
            { N: 2 ** 17, r: 16, p: 1 },
            { N: 2 ** 17, r: 8, p: 4 },
        ];
        const said: unknown[] = [];
        for (const numbers of ROWS) said.push({ ...(await given({ ...file, kdf: { ...kdfOf(file), ...numbers } })), numbers: hashing.numbers });
        expect(said).toEqual(ROWS.map((numbers) => ({ ended: THE_PASSWORD, hashed: 1, held: false, numbers: { ...numbers, dkLen: 32 } })));
    });
});

describe("WHAT ONLY THE PASSWORD CAN TELL keeps the password's sentence", () => {
    it("A FILE AS THE VAULT WROTE IT AND A WRONG PASSWORD: the password's sentence; the password was hashed once; nothing is held", async () => {
        expect(await given(await fileOf("alice"), "correct horse battery?")).toEqual({ ended: THE_PASSWORD, hashed: 1, held: false });
    });

    it("ANOTHER ACCOUNT'S FILE WITH THIS ACCOUNT'S NAME WRITTEN INTO IT, and the right password: the password's sentence (the account is bound to what the password seals), nothing held", async () => {
        const bobs = await fileOf("bob");
        expect(await given({ ...bobs, account: "alice" })).toEqual({ ended: THE_PASSWORD, hashed: 1, held: false });
    });

    it("ANOTHER NETWORK'S FILE WITH THIS NETWORK'S ID WRITTEN INTO IT, and the right password: the password's sentence (the network is bound to what the password seals), nothing held", async () => {
        onNetwork(new Uint8Array(32).fill(8));
        await anotherBrowser();
        const theirs = await fileOf("alice");
        expect(theirs.chainId).toBe("08".repeat(32));
        onNetwork(CHAIN);
        expect(await given({ ...theirs, chainId: bytesToHex(CHAIN) })).toEqual({ ended: THE_PASSWORD, hashed: 1, held: false });
    });

    it("SEALED BYTES THAT WERE CHANGED OR CUT (they are hex still): the password's sentence", async () => {
        const file = await fileOf("alice");
        const data = String(file.data);
        const changed = `${data.slice(0, -2)}${data.endsWith("00") ? "01" : "00"}`;
        expect([await given({ ...file, data: changed }), await given({ ...file, data: data.slice(0, -2) })]).toEqual([
            { ended: THE_PASSWORD, hashed: 1, held: false },
            { ended: THE_PASSWORD, hashed: 1, held: false },
        ]);
    });

    it("THE KEY FUNCTION ITSELF FAILS for a well-formed file: the password's sentence", async () => {
        const file = await fileOf("alice");
        hashing.fails = "the hashing failed";
        expect(await given(file)).toEqual({ ended: THE_PASSWORD, hashed: 1, held: false });
    });
});

describe("THE FILE'S HEAD is read first: what the file is, and whose", () => {
    it("text that is no file; a file of another kind; of a later version; of another network; of another account: each its own sentence, no password hashed, nothing held", async () => {
        const file = await fileOf("alice");
        const said = [];
        for (const it of ["not a file", "null", { ...file, kind: "something-else" }, { ...file, version: 2 }, { ...file, chainId: "08".repeat(32) }, { ...file, account: "bob" }]) said.push(await given(it));
        const NO_FILE = { ended: "That is not a vault backup file.", hashed: 0, held: false };
        expect(said).toEqual([NO_FILE, NO_FILE, NO_FILE, NO_FILE, { ...NO_FILE, ended: "That backup is of a vault on another network." }, { ...NO_FILE, ended: "That backup is of bob's vault, not alice's." }]);
    });
});
