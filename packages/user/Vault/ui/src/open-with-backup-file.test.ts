// @vitest-environment node
// A LOCKED VAULT THAT NO PASSKEY AT HAND OPENS IS OPENED WITH ITS BACKUP FILE (gofractally/psibase#3461).
//
// THE CHECK VALUE (store.ts `VaultRecord.check`). A locked vault's record holds nothing that a secret handed in from
// outside can be checked against: its wrappers open only under a passkey's key, and a state is kept only once there
// is something to keep. The check value tells whether a secret is this vault's own while the vault is locked (store.ts
// `opensCheck`). It is written by the write that makes the vault (store.ts `create`; session.ts `openWith` seals it with
// the secret at hand), so a record has it from its first write; a record from before, which has none, is given it at
// its next opening. Once, and never replaced. It stays in this browser's record.
//
// THE ROAD. The file and its password are given where the account has a vault (session.ts `restoreVault`): a file
// whose secret opens the record's check is this vault's own and its secret is held for a few minutes; any other is
// refused in words, with nothing written and nothing held, and so is every file where the record has no check. The
// account's passkey is then used. Where it opens no wrapper of the locked vault, THE VAULT'S OWN UNLOCK AND NO OTHER
// (passkey/ops.ts `openOwnWith`) looks whether the passkey is the account's, and only then is what is held taken,
// checked again against the record, and wrapped under that passkey BESIDE the wrappers that are there (session.ts
// `openWith`). Nothing of the record is replaced or removed, and the file's state is never taken: the record's own
// stands.
//
// THE STORE IS THE REAL ONE over the stand-in the vault's tests share (browser.testkit.ts); the test keeps the vault's
// rows itself and changes them as somebody with the browser's own tools can. WHAT ANOTHER TAB DOES BETWEEN TWO STEPS
// is done as the record is about to be read for the n-th time, for every read the step under test makes. The
// password's key function is a stand-in (the real one takes a second or two and 128 MB a time): one key for one
// password and salt.
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver, fakeJar } from "./browser.testkit";
import { accountNumber, stateKey } from "./derive";
import { activeSecret, ownerSecret, publicKeyHex, rootOfSeed, seedOf, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { userIdFor } from "./passkey/labels";
import type { VaultRecord } from "./store";
import { type OpenedHow, openVault } from "./vault.testkit";

vi.mock("@noble/hashes/scrypt", async () => {
    const { sha256 } = await import("@noble/hashes/sha256");
    const { concatBytes } = await import("@noble/hashes/utils");
    return { scryptAsync: async (password: Uint8Array, salt: Uint8Array) => sha256(concatBytes(password, salt)) };
});

const CHAIN = new Uint8Array(32).fill(7);
const ID = `${bytesToHex(CHAIN)}:alice`;
const PASSWORD = "correct horse battery";

/** The vault's rows, as its storage keeps them. */
let rows: Map<string, unknown>;
/** Told the id of each of the vault's rows as it is about to be read. */
let reads: ((id: string) => void) | undefined;
let session: typeof import("./session");
let store: typeof import("./store");
let keystore: typeof import("./keystore");
let ops: typeof import("./passkey/ops");
let passkeys: typeof import("./passkey/passkey");

/** A browser that keeps nothing yet: its rows, and the vault's modules loaded anew. */
const anotherBrowser = async () => {
    vi.resetModules();
    rows = new Map();
    reads = undefined;
    vi.stubGlobal(
        "indexedDB",
        fakeIndexedDBOver(rows, (id) => reads?.(id)),
    );
    session = await import("./session");
    store = await import("./store");
    keystore = await import("./keystore");
    ops = await import("./passkey/ops");
    passkeys = await import("./passkey/passkey");
};
beforeEach(async () => {
    // (The vault's own page: its window is the top one.)
    const window: Record<string, unknown> = {};
    window.top = window;
    vi.stubGlobal("window", window);
    vi.stubGlobal("document", fakeJar().document());
    vi.stubGlobal("fetch", async (url: string) => (url === "/common/chainid" ? new Response(JSON.stringify(bytesToHex(CHAIN))) : new Response("", { status: 404 })));
    await anotherBrowser();
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/** What a passkey makes for alice: her vault's wrap key and P, as passkey/ops.ts `openVaultWith` makes them. */
const passkey = (secret: number) => {
    const root = rootOfSeed(CHAIN, seedOf(CHAIN, new Uint8Array(32).fill(secret)));
    const n = accountNumber("alice");
    return { key: vaultWrapKey(CHAIN, root, n), p: vaultSecretOf(CHAIN, root, n), credentialId: new Uint8Array(16).fill(secret) };
};
/** The passkey alice's vault is made with, and one she was given later. */
const OWN = 0x2a;
const LATER = 0x2b;

const record = () => rows.get(ID) as VaultRecord | undefined;
/** Alice's vault is made or opened with what the passkey `secret` makes, through the door the vault's tests share. */
const opened = (secret: number, how: OpenedHow = {}) => {
    const k = passkey(secret);
    return openVault(session, store, "alice", k.key, k.credentialId, { derived: k.p, ...how });
};
/** The key a check is kept under, made from the secret of alice's vault, which is open here. */
const keyOfOpenVault = async () => {
    const v = await store.recall(ID);
    if (!v) throw new Error("the vault is not open");
    try {
        return stateKey(v, { chainId: CHAIN, account: "alice" });
    } finally {
        v.fill(0);
    }
};
/** A check's bytes, to compare. */
const bytesOf = (check: VaultRecord["check"]) => check && { nonce: bytesToHex(check.nonce), tag: bytesToHex(check.tag) };
/** THE RECORD HAS NO CHECK: taken out of the stored row by hand. (A record from before the making wrote one, which no opening has given one since.) */
const checkTakenOut = () => {
    const { check: _none, ...rest } = record()!;
    rows.set(ID, rest);
};

/** The passkey another vault of alice's is made with, in another browser; and a passkey that is not alice's. */
const ELSEWHERE = 0x2c;
const STRANGER = 0x3d;
/** What the form says of a file that is another vault's, and of a vault whose record has nothing to check a file against. */
const ANOTHER_VAULT = "That backup is of another vault of alice's. Nothing was changed.";
const NO_CHECK = "This vault cannot be checked against a backup file here. Nothing was changed. The file can restore it in another browser.";

/** How `run` ended: what it answered, or the words it failed with. */
const ending = (run: Promise<unknown>): Promise<unknown> =>
    run.then(
        (answered) => answered,
        (e: unknown) => (e instanceof Error ? e.message : String(e)),
    );
/** Whether a vault is held from a backup file for alice's vault, waiting for the passkey. */
const held = () => store.holdsRestore(ID);
/** The file and its password are given for alice's vault: how that ended (nothing: the file was taken, and its secret is held). */
const given = (file: string, password = PASSWORD) => ending(session.restoreVault("alice", file, password));
/** Alice's record as the storage keeps it now: a copy, to compare with later. (Of a locked vault: it holds no key of the browser's.) */
const copied = () => structuredClone(record());
/** ALICE'S VAULT AS IT IS WHEN ITS PASSKEY IS LOST: made with her first passkey, a backup file of it saved, locked. The file. */
const lockedWithItsFile = async () => {
    await opened(OWN, { fresh: true, foundOwn: true });
    const file = await session.backupFile("alice", PASSWORD);
    await store.lock(ID);
    return file;
};
/** One of an app's public keys under alice's vault, which is open here. */
const appKey = async () => bytesToHex((await session.keysOf("alice"))!.publicKey("notes", { seed: "bitcoin", suite: "bip39-bip32-k1-v1", path: [0] }));
/**
 * What a use of the passkey `secret` unlocks, as the vault's pages have it after the passkey's answer. `says`: the
 * account the passkey says it is for (its user id); it says nothing where none is given.
 */
const used = (secret: number, says?: string) =>
    passkeys.unlockWith({
        credentialId: new Uint8Array(16).fill(secret),
        secret: new Uint8Array(32).fill(secret),
        secretIs: "answer",
        ...(says ? { userId: userIdFor(says, bytesToHex(CHAIN)) } : {}),
    });
/** The chain's record of alice, her keys being those the passkey `secret` makes (passkey/whose.ts reads it). */
const chainNaming = (secret: number) => {
    const root = rootOfSeed(CHAIN, seedOf(CHAIN, new Uint8Array(32).fill(secret)));
    const n = accountNumber("alice");
    return { owner: { key: publicKeyHex(ownerSecret(CHAIN, root, n, 0n)), seq: 0n }, active: { key: publicKeyHex(activeSecret(CHAIN, root, n, 0n, 0n)), seq: 0n } };
};
/**
 * The chain's record of alice cannot be read: the node does not answer. The node refuses the read: it does not know
 * this browser. And the chain answers that it has no account alice.
 */
const UNREAD = "unread";
const REFUSED = "refused";
const NO_ACCOUNT = "no such account";
/**
 * THE VAULT'S OWN UNLOCK with what the passkey `secret` unlocked (passkey/ops.ts `beginUnlock`): what became of it.
 * `chain`: alice's record as the chain has it, `UNREAD`, `REFUSED` or `NO_ACCOUNT`. `says`: the account the passkey
 * says it is for.
 */
const ownUnlock = async (secret: number, chain: ReturnType<typeof chainNaming> | typeof UNREAD | typeof REFUSED | typeof NO_ACCOUNT, says?: string) => {
    const begun = await ops.beginUnlock("alice");
    const kept = await used(secret, says);
    // (The refusal as the read itself throws it, of the modules this test loaded.)
    const { NotSignedIn } = await import("./cli-login/chain-record");
    try {
        return await begun.openOwn(kept, false, async () => {
            if (chain === REFUSED) throw new NotSignedIn();
            if (chain === UNREAD) throw new Error("the node did not answer");
            return chain === NO_ACCOUNT ? undefined : chain;
        });
    } finally {
        kept.wipe();
    }
};

describe("A VAULT'S RECORD KEEPS A CHECK VALUE OF ITS SECRET, written by the write that makes the vault, and for a record from before by its next opening", () => {
    it("A VAULT THAT IS MADE has it from its making: the vault's own secret opens it, another secret does not, and it opens for no other vault's id", async () => {
        expect(await opened(OWN, { foundOwn: true })).toBe("created");
        const check = record()!.check;
        expect([check?.nonce.length, check?.tag.length]).toEqual([12, 16]);
        const own = await keyOfOpenVault();
        const another = stateKey(new Uint8Array(32).fill(9), { chainId: CHAIN, account: "alice" });
        expect([await store.opensCheck(ID, own, check), await store.opensCheck(ID, another, check), await store.opensCheck(`${bytesToHex(CHAIN)}:bob`, own, check)]).toEqual([true, false, false]);
    });

    it("IT IS IN THE RECORD FROM THE WRITE THAT MAKES THE VAULT (store.ts `create`): the record as that write left it, before any other write of the making touched it, has a check that the vault's own secret opens and another secret does not", async () => {
        /** Alice's record as each making's own write left it. */
        const left: (VaultRecord | undefined)[] = [];
        const create = store.create;
        vi.spyOn(store, "create").mockImplementation(async (...handed: Parameters<typeof create>) => {
            const count = await create(...handed);
            left.push(record());
            return count;
        });
        expect(await opened(OWN, { foundOwn: true })).toBe("created");
        const own = await keyOfOpenVault();
        const another = stateKey(new Uint8Array(32).fill(9), { chainId: CHAIN, account: "alice" });
        expect([left.length, await store.opensCheck(ID, own, left[0]?.check), await store.opensCheck(ID, another, left[0]?.check)]).toEqual([1, true, false]);
    });

    it("A VAULT RESTORED FROM ITS BACKUP FILE IN ANOTHER BROWSER has it from its making there: the secret of the vault the file was saved from opens it", async () => {
        await opened(OWN, { fresh: true, foundOwn: true });
        const own = await keyOfOpenVault();
        const file = await session.backupFile("alice", PASSWORD);
        await anotherBrowser();
        await session.restoreVault("alice", file, PASSWORD);
        expect(await opened(LATER, { takesHeld: true })).toBe("restored");
        const check = record()!.check;
        expect([check?.nonce.length, check?.tag.length]).toEqual([12, 16]);
        expect(await store.opensCheck(ID, own, check)).toBe(true);
    });

    it("A RECORD THAT HAS NONE gets it at its next opening: the vault's own secret opens it", async () => {
        await opened(OWN, { foundOwn: true });
        const own = await keyOfOpenVault();
        checkTakenOut();
        await store.lock(ID);
        expect(record()!.check).toBeUndefined();
        expect(await opened(OWN)).toBe("unlocked");
        const check = record()!.check;
        expect([check?.nonce.length, check?.tag.length]).toEqual([12, 16]);
        expect(await store.opensCheck(ID, own, check)).toBe(true);
    });

    it("A RECORD THAT HAS NONE, AND IT CANNOT BE KEPT AT ITS NEXT OPENING: THE VAULT OPENS ALL THE SAME, and the opening after that keeps it", async () => {
        await opened(OWN, { foundOwn: true });
        checkTakenOut();
        await store.lock(ID);
        const keeping = vi.spyOn(store, "keepCheck").mockRejectedValueOnce(new Error("the store failed"));
        expect(await opened(OWN)).toBe("unlocked");
        expect([keeping.mock.calls.length, record()!.check, record()!.cache !== undefined]).toEqual([1, undefined, true]);
        await store.lock(ID);
        expect(await opened(OWN)).toBe("unlocked");
        expect([keeping.mock.calls.length, record()!.check !== undefined]).toEqual([2, true]);
    });

    it("A RECORD WITH NO CHECK TELLS NOTHING: no secret opens it, the vault's own neither", async () => {
        await opened(OWN, { foundOwn: true });
        expect(await store.opensCheck(ID, await keyOfOpenVault(), undefined)).toBe(false);
    });

    it("ONCE: the next opening leaves its bytes, and so does the unlock that gives a later passkey its wrapper; neither seals one", async () => {
        const keeping = vi.spyOn(store, "keepCheck");
        await opened(OWN, { foundOwn: true });
        const first = bytesOf(record()!.check);
        expect(first).toBeDefined();
        await store.lock(ID);
        await opened(OWN);
        const second = bytesOf(record()!.check);
        // (The vault is open: the later passkey, found to be alice's, opens no wrapper and is given one.)
        await opened(LATER, { foundOwn: true });
        // (Nor is one kept by a later write of the making: its check is in the write that made the record.)
        expect([record()!.wrappers.length, second, bytesOf(record()!.check), keeping.mock.calls.length]).toEqual([2, first, first, 0]);
    });

    it("ANOTHER TAB'S OPENING WROTE ONE MEANWHILE: this opening leaves that one, whichever of its reads the other came before", async () => {
        /** A record with no check, locked, and the check an opening wrote for it before. */
        const lockedWithNone = async () => {
            rows.clear();
            await opened(OWN, { foundOwn: true });
            const written = record()!.check;
            expect(written).toBeDefined();
            checkTakenOut();
            await store.lock(ID);
            return written;
        };
        // (How often an opening of such a record reads it.)
        await lockedWithNone();
        let n = 0;
        reads = (id) => void (id === ID && ++n);
        await opened(OWN);
        reads = undefined;
        expect(n).toBeGreaterThan(1);
        const kept: unknown[] = [];
        const others: unknown[] = [];
        for (let nth = 1; nth <= n; ++nth) {
            const other = await lockedWithNone();
            let seen = 0;
            reads = (id) => {
                if (id === ID && ++seen === nth) rows.set(ID, { ...record()!, check: other });
            };
            await opened(OWN);
            reads = undefined;
            kept.push(bytesOf(record()!.check));
            others.push(bytesOf(other));
        }
        expect(kept).toEqual(others);
    });

    it("A LOCK LEAVES IT, its holder's and a sign-out's: a locked vault is where it is needed", async () => {
        await opened(OWN, { foundOwn: true });
        const first = bytesOf(record()!.check);
        expect(first).toBeDefined();
        await store.lock(ID);
        const afterHolder = bytesOf(record()!.check);
        await opened(OWN);
        await store.lock(ID, false);
        expect([afterHolder, bytesOf(record()!.check), record()!.cache]).toEqual([first, first, undefined]);
    });

    it("A VAULT THAT A SIGN-UP LEFT AND A NEW SIGN-UP STARTS AGAIN has the check of its new secret: the old one's is gone with the old vault", async () => {
        expect(await opened(OWN, { forNewAccount: true })).toBe("created");
        const old = { key: await keyOfOpenVault(), check: bytesOf(record()!.check) };
        expect(old.check).toBeDefined();
        expect(await opened(LATER, { forNewAccount: true })).toBe("created");
        const check = record()!.check;
        expect(bytesOf(check)).not.toEqual(old.check);
        expect([await store.opensCheck(ID, await keyOfOpenVault(), check), await store.opensCheck(ID, old.key, check)]).toEqual([true, false]);
    });

    it("IT STAYS IN THIS BROWSER'S RECORD: a backup file carries none, and a wrapper handed out as a unit carries none", async () => {
        await opened(OWN, { fresh: true, foundOwn: true });
        expect(record()!.check).toBeDefined();
        const file = JSON.parse(await session.backupFile("alice", PASSWORD)) as Record<string, unknown>;
        const unit = await store.wrapperUnit(ID, passkey(OWN).credentialId);
        expect([Object.keys(file), Object.keys(unit!)]).toEqual([
            ["kind", "version", "chainId", "account", "kdf", "nonce", "data"],
            ["version", "chain", "account", "revision", "wrapper", "state"],
        ]);
    });
});

describe("A LOCKED VAULT WHOSE PASSKEY IS LOST: its backup file and the file's password, then a new passkey of the account", () => {
    it("HER OWN FILE AND A NEW PASSKEY OF HERS: the vault opens, the new passkey's wrapper stands beside the old one, and an app's key is the one it was", async () => {
        await opened(OWN, { fresh: true, foundOwn: true });
        const before = await appKey();
        const file = await session.backupFile("alice", PASSWORD);
        await store.lock(ID);
        // (With nothing held, the new passkey opens nothing.)
        expect(await ending(opened(LATER, { takesHeld: true }))).toBe("wrong-passkey");
        expect([await given(file), await held()]).toEqual([undefined, true]);
        expect(await opened(LATER, { takesHeld: true })).toBe("unlocked");
        expect([record()!.wrappers.length, await appKey(), await held()]).toEqual([2, before, false]);
    });

    it("AFTERWARDS, LOCKED AGAIN: the new passkey alone opens it, to the app's key it had, and so does the old one", async () => {
        await opened(OWN, { fresh: true, foundOwn: true });
        const before = await appKey();
        const file = await session.backupFile("alice", PASSWORD);
        await store.lock(ID);
        expect(await given(file)).toBeUndefined();
        await opened(LATER, { takesHeld: true });
        await store.lock(ID);
        const withNew = [await ending(opened(LATER)), await ending(appKey())];
        await store.lock(ID);
        expect([withNew, await ending(opened(OWN)), record()!.wrappers.map((w) => w.credentialId[0])]).toEqual([["unlocked", before], "unlocked", [OWN, LATER]]);
    });

    it("A SUB-SEED DESTROYED AFTER THE FILE WAS SAVED STAYS DESTROYED: what is held carries no state, and the record's own state is as it was", async () => {
        await opened(OWN, { fresh: true, foundOwn: true });
        await session.createErasable("alice", "notes", "erasable/diary");
        const file = await session.backupFile("alice", PASSWORD);
        expect(Object.keys(JSON.parse(file) as object)).toContain("state");
        // (The passkey again, for the destroying.)
        await store.lock(ID);
        await opened(OWN, { fresh: true });
        await session.destroyErasable("alice", "notes", "erasable/diary");
        await store.lock(ID);
        const state = structuredClone(record()!.state);
        expect(state).toBeDefined();
        expect(await given(file)).toBeUndefined();
        const waiting = rows.get(`restore:${ID}`) as { state?: unknown };
        expect(await opened(LATER, { takesHeld: true })).toBe("unlocked");
        expect([waiting.state, record()!.state, (await session.keysOf("alice"))!.listErasable("notes")]).toEqual([undefined, state, []]);
    });

    it("WHAT COMES FROM THE FIRST PASSKEY'S SECRET STAYS: the account's public key roots are the same after the opening, and a box sealed under an app's settings key before the loss opens", async () => {
        /** With alice's vault open: her two public key roots, and her settings key in an app. */
        const fromP = async () => {
            const v = (await store.recall(ID))!;
            try {
                const roots = (await session.rootsOf("alice", v))!;
                return { roots: [bytesToHex(roots.enc), bytesToHex(roots.sig)], settings: (await session.settingsKeyOf("alice", "home", v))! };
            } finally {
                v.fill(0);
            }
        };
        await opened(OWN, { fresh: true, foundOwn: true });
        const before = await fromP();
        const box = await session.sealBytes(before.settings, "alice", "home", "note", new TextEncoder().encode("kept"));
        const file = await session.backupFile("alice", PASSWORD);
        await store.lock(ID);
        expect(await given(file)).toBeUndefined();
        expect(await opened(LATER, { takesHeld: true })).toBe("unlocked");
        const after = await fromP();
        const opens = await ending(session.openBytes(after.settings, "alice", "home", "note", box).then((plain) => new TextDecoder().decode(plain)));
        expect([after.roots, opens, record()!.rooted, record()!.portable]).toEqual([before.roots, "kept", true, undefined]);
    });

    it("A FILE OF ANOTHER VAULT OF HERS (the same network and account, the right password): refused at the form in words, nothing is held, the record is as it was, and the passkey still opens nothing", async () => {
        // (Made in another browser, with another passkey of hers.)
        await opened(ELSEWHERE, { fresh: true, foundOwn: true });
        const theirs = await session.backupFile("alice", PASSWORD);
        await anotherBrowser();
        await lockedWithItsFile();
        const before = copied();
        expect([await given(theirs), await held()]).toEqual([ANOTHER_VAULT, false]);
        expect([await ending(opened(LATER, { takesHeld: true })), record()]).toEqual(["wrong-passkey", before]);
    });

    it("THE SECRET OF ANOTHER VAULT, HELD (put there by hand): the passkey adds nothing, the record is as it was, and what was held is gone", async () => {
        await lockedWithItsFile();
        const before = copied();
        await store.holdRestore(ID, passkey(ELSEWHERE).p);
        expect([await ending(opened(LATER, { takesHeld: true })), record(), await held()]).toEqual(["wrong-passkey", before, false]);
    });

    it("A RECORD WITH NO CHECK: the form refuses in the words of that, whatever is given, and holds nothing; and the vault's own secret, held by hand, is not taken either", async () => {
        const file = await lockedWithItsFile();
        checkTakenOut();
        const before = copied();
        expect([await given(file), await given("no file at all"), await held()]).toEqual([NO_CHECK, NO_CHECK, false]);
        // (The vault's secret is its first passkey's own.)
        await store.holdRestore(ID, passkey(OWN).p);
        expect([await ending(opened(LATER, { takesHeld: true })), record()]).toEqual(["wrong-passkey", before]);
    });

    it("THE SCREENS OFFER THE FILE EXACTLY WHERE THE FORM TAKES IT (store.ts `hasCheck`): of a record with a check it is said, and the vault's own file is taken; with the check taken out it is not said, and the form refuses; and of no vault at all it is not said", async () => {
        const file = await lockedWithItsFile();
        const withCheck = [store.hasCheck(record()), await given(file), await held()];
        checkTakenOut();
        expect([withCheck, store.hasCheck(record()), await given(file), store.hasCheck(undefined)]).toEqual([[true, undefined, true], false, NO_CHECK, false]);
    });

    it("WHAT THE FILE'S READER REFUSES IS REFUSED HERE AS WHERE THERE IS NO VAULT, each in its own words: nothing is held, and the record is as it was", async () => {
        const file = await lockedWithItsFile();
        const fields = JSON.parse(file) as Record<string, unknown>;
        const before = copied();
        const said = [
            await given(JSON.stringify({ ...fields, account: "bob" })),
            await given(JSON.stringify({ ...fields, chainId: "08".repeat(32) })),
            await given(file, "correct horse battery?"),
            await given("no file at all"),
            await given(JSON.stringify({ ...fields, kdf: { ...(fields.kdf as object), N: 2 ** 20, r: 4 } })),
        ];
        expect(said).toEqual([
            "That backup is of bob's vault, not alice's.",
            "That backup is of a vault on another network.",
            "The password does not open that backup.",
            "That is not a vault backup file.",
            "This backup was made in a way this version cannot read.",
        ]);
        expect([await held(), record()]).toEqual([false, before]);
    });

    it("THE HELD SECRET RUNS OUT AFTER FIVE MINUTES: a moment before, it is held; then it is not, the passkey opens nothing, and the record is as it was", async () => {
        const file = await lockedWithItsFile();
        const before = copied();
        const at = Date.now();
        const clock = vi.spyOn(Date, "now").mockReturnValue(at);
        expect(await given(file)).toBeUndefined();
        clock.mockReturnValue(at + 5 * 60 * 1000 - 1);
        const aMomentBefore = await held();
        clock.mockReturnValue(at + 5 * 60 * 1000);
        expect([aMomentBefore, await held(), await ending(opened(LATER, { takesHeld: true })), record()]).toEqual([true, false, "wrong-passkey", before]);
    });

    it("THE RECORD IS ANOTHER ONE BY THE TIME THE WRAPPER IS WRITTEN (a sign-up in another tab started the vault again): nothing is added to it, whichever of the opening's reads the other came before", async () => {
        // (The record a new sign-up makes for the name, with another passkey: another secret, another check.)
        await opened(ELSEWHERE, { forNewAccount: true });
        await store.lock(ID);
        const theirs = copied()!;
        const fileGiven = async () => {
            await anotherBrowser();
            expect(await given(await lockedWithItsFile())).toBeUndefined();
        };
        // (How often the opening reads the record.)
        await fileGiven();
        let n = 0;
        reads = (id) => void (id === ID && ++n);
        expect(await opened(LATER, { takesHeld: true })).toBe("unlocked");
        reads = undefined;
        expect(n).toBeGreaterThan(1);
        const wrappers: unknown[] = [];
        for (let nth = 1; nth <= n; ++nth) {
            await fileGiven();
            let seen = 0;
            reads = (id) => {
                // (Put there WITH THE COUNT OF THE VAULT IT REPLACES, which a vault that is started again moves: store.ts
                // `create`. So it is the look at the record's check inside the write that leaves this record alone,
                // and not the count.)
                if (id === ID && ++seen === nth) rows.set(ID, { ...structuredClone(theirs), locks: record()!.locks });
            };
            await ending(opened(LATER, { takesHeld: true }));
            reads = undefined;
            wrappers.push(record()!.wrappers.map((w) => w.credentialId[0]));
        }
        expect(wrappers).toEqual(Array.from({ length: n }, () => [ELSEWHERE]));
    });
});

describe("A VAULT WHOSE MAKING WAS CUT SHORT right after the write that made its record (store.ts `create`) IS A LOCKED VAULT LIKE ANY OTHER: its record has its check value, and its backup file opens it", () => {
    /**
     * What ended the making there. (The maker is told the vault's count right after that write, store.ts `Begun.made`:
     * what is done then comes before every other write of the making.)
     */
    const CUT = ["the tab was closed", "the account was signed out in another tab"] as const;
    /** What an opening ends with where a lock landed since it began. */
    const LOCKED_MEANWHILE = "The vault was locked while it was being opened. Use the passkey again.";

    it("for each way it was cut: THE VAULT IS LOCKED AND ITS RECORD HAS ITS CHECK. A file of another vault of hers is refused in the words of that, nothing is held and the record is as it was. A file that holds this vault's own secret is taken and its secret held, and a new passkey of hers then opens the vault, with its wrapper beside the first and an app's key as that secret makes it", async () => {
        const said: unknown[] = [];
        const expected: unknown[] = [];
        for (const cut of CUT) {
            // (Another vault of hers, made in another browser with another passkey: its file.)
            await anotherBrowser();
            await opened(ELSEWHERE, { fresh: true, foundOwn: true });
            const anothers = await session.backupFile("alice", PASSWORD);
            // (The vault her own passkey makes in another browser: its file holds the secret that passkey makes wherever
            // it makes her vault. One of an app's keys under it.)
            await anotherBrowser();
            await opened(OWN, { fresh: true, foundOwn: true });
            const itsOwn = await session.backupFile("alice", PASSWORD);
            const key = await appKey();
            // HERE THE SAME PASSKEY MAKES HER VAULT, AND THE MAKING IS CUT SHORT.
            await anotherBrowser();
            const ended = await ending(
                opened(OWN, {
                    foundOwn: true,
                    begun: {
                        locks: 0,
                        made: () => {
                            if (cut === CUT[0]) throw new Error(CUT[0]);
                            void store.lock(ID, false);
                        },
                    },
                }),
            );
            const v = await store.recall(ID);
            v?.fill(0);
            const left = { ended, open: v !== undefined, hasCheck: store.hasCheck(record()) };
            const before = copied();
            const ofAnother = { said: await given(anothers), held: await held(), record: record() };
            const ofItsOwn = { said: await given(itsOwn), held: await held() };
            const then = { opened: await ending(opened(LATER, { takesHeld: true })), wrappers: record()!.wrappers.map((w) => w.credentialId[0]), key: await ending(appKey()), held: await held() };
            said.push({ cut, left, ofAnother, ofItsOwn, then });
            expected.push({
                cut,
                left: { ended: cut === CUT[0] ? CUT[0] : LOCKED_MEANWHILE, open: false, hasCheck: true },
                ofAnother: { said: ANOTHER_VAULT, held: false, record: before },
                ofItsOwn: { said: undefined, held: true },
                then: { opened: "unlocked", wrappers: [OWN, LATER], key, held: false },
            });
        }
        expect(said).toEqual(expected);
    });
});

describe("WHO TAKES WHAT IS HELD, AND WHAT ENDS IT", () => {
    it("THE FILE AND ITS PASSWORD ARE RIGHT AND THE PASSKEY AT HAND IS NOT ALICE'S: the vault's own unlock adds nothing, the secret stays held, and her own passkey then opens the vault", async () => {
        expect(await given(await lockedWithItsFile())).toBeUndefined();
        const before = copied();
        // (The chain names the keys her new passkey makes.)
        const chain = chainNaming(LATER);
        expect([await ownUnlock(STRANGER, chain), record(), await held()]).toEqual([{ outcome: "not-its-passkey", read: true }, before, true]);
        expect([await ownUnlock(LATER, chain), record()!.wrappers.length, await held()]).toEqual([{ outcome: "unlocked" }, 2, false]);
    });

    it("THE CHAIN STILL NAMES THE LOST PASSKEY'S KEYS, AND THE NEW PASSKEY SAYS ALICE: the vault opens, as a vault may be made with such a passkey; one that says bob adds nothing", async () => {
        expect(await given(await lockedWithItsFile())).toBeUndefined();
        const before = copied();
        const chain = chainNaming(OWN);
        expect([await ownUnlock(STRANGER, chain, "bob"), record(), await held()]).toEqual([{ outcome: "not-its-passkey", read: true }, before, true]);
        expect([await ownUnlock(LATER, chain, "alice"), record()!.wrappers.length]).toEqual([{ outcome: "unlocked" }, 2]);
    });

    it("THE CHAIN'S RECORD OF ALICE CANNOT BE READ: a passkey that does not say alice adds nothing, and the answer says the record was not read; one that says alice opens the vault", async () => {
        expect(await given(await lockedWithItsFile())).toBeUndefined();
        const before = copied();
        expect([await ownUnlock(STRANGER, UNREAD), record(), await held()]).toEqual([{ outcome: "not-its-passkey", read: false }, before, true]);
        expect([await ownUnlock(LATER, UNREAD, "alice"), record()!.wrappers.length]).toEqual([{ outcome: "unlocked" }, 2]);
    });

    it("THE NODE REFUSES THE READ OF ALICE'S RECORD (it does not know this browser): a passkey that does not say alice adds nothing, and THE ANSWER SAYS THAT THE READ WAS REFUSED, apart from one that could not be made; one that says alice opens the vault", async () => {
        expect(await given(await lockedWithItsFile())).toBeUndefined();
        const before = copied();
        expect([await ownUnlock(STRANGER, REFUSED), record(), await held()]).toEqual([{ outcome: "not-its-passkey", read: false, refused: true }, before, true]);
        expect([await ownUnlock(LATER, REFUSED, "alice"), record()!.wrappers.length]).toEqual([{ outcome: "unlocked" }, 2]);
    });

    it("THE CHAIN ANSWERS THAT IT HAS NO ACCOUNT ALICE: a passkey that does not say alice adds nothing, and THE ANSWER SAYS THAT THE RECORD WAS READ AND NAMES NO KEY; one that says alice opens the vault that is kept here, as where the record is not read", async () => {
        expect(await given(await lockedWithItsFile())).toBeUndefined();
        const before = copied();
        expect([await ownUnlock(STRANGER, NO_ACCOUNT), record(), await held()]).toEqual([{ outcome: "not-its-passkey", read: true, none: true }, before, true]);
        expect([await ownUnlock(LATER, NO_ACCOUNT, "alice"), record()!.wrappers.length]).toEqual([{ outcome: "unlocked" }, 2]);
    });

    it("THE VAULT'S OWN UNLOCK WITH NOTHING HELD: a passkey that opens no wrapper opens nothing, as ever, whoever's it is; and the passkey that opens a wrapper opens the vault", async () => {
        await lockedWithItsFile();
        const before = copied();
        const chain = chainNaming(LATER);
        expect([await ownUnlock(LATER, chain), await ownUnlock(STRANGER, chain), record()]).toEqual([{ outcome: "wrong-passkey" }, { outcome: "wrong-passkey" }, before]);
        expect(await ownUnlock(OWN, chain)).toEqual({ outcome: "unlocked" });
    });

    it("THE SIGN-IN'S OPENING (`adopt`) DOES NOT TAKE WHAT IS HELD, also where its caller found the passkey to be alice's: a passkey that opens nothing adds nothing there, and the secret stays held for the vault's own unlock", async () => {
        expect(await given(await lockedWithItsFile())).toBeUndefined();
        const before = copied();
        const kept = await used(LATER);
        const adopted = await ops.adopt(kept, "alice", 0n, 0n, await ops.unlockBegins("alice"), true).finally(() => kept.wipe());
        expect([adopted.vault, record(), await held()]).toEqual(["wrong-passkey", before, true]);
    });

    it("AN ORDINARY UNLOCK LEAVES NOTHING HELD: the passkey that opens a wrapper has no use for the file", async () => {
        expect(await given(await lockedWithItsFile())).toBeUndefined();
        const wasHeld = await held();
        expect([wasHeld, await opened(OWN), await held(), record()!.wrappers.length]).toEqual([true, "unlocked", false, 1]);
    });

    it("A SIGN-OUT LEAVES NOTHING HELD FOR THE ACCOUNT'S VAULTS, also where a restore waits and there is no vault yet; what is held for another account stays", async () => {
        const BOBS = `${bytesToHex(CHAIN)}:bob`;
        const file = await lockedWithItsFile();
        expect(await given(file)).toBeUndefined();
        await store.holdRestore(BOBS, new Uint8Array(32).fill(5));
        const wasHeld = await held();
        await keystore.signedOutHere("alice");
        expect([wasHeld, await held(), await store.holdsRestore(BOBS)]).toEqual([true, false, true]);
        // (A browser with no vault of hers: the file is read to restore it, and she is signed out before the passkey.)
        await anotherBrowser();
        expect(await given(file)).toBeUndefined();
        const waited = await held();
        await keystore.signedOutHere("alice");
        expect([waited, await held(), await opened(LATER, { foundOwn: true })]).toEqual([true, false, "created"]);
    });
});

describe("NO VAULT OF THE ACCOUNT IS KEPT IN THIS BROWSER, AND THE SECRET OF HER VAULT IS HELD FROM ITS BACKUP FILE: who takes it and makes the vault with it", () => {
    /** What the chain says of alice, as the vault's own unlock is handed it. */
    type Chain = Parameters<typeof ownUnlock>[1];
    /**
     * ALICE'S VAULT, MADE IN ANOTHER BROWSER, AND ITS BACKUP FILE READ IN THIS ONE, which keeps no vault of hers: the
     * file's secret is held here. One of an app's keys under the vault the file was saved from.
     */
    const heldAlone = async () => {
        await opened(OWN, { fresh: true, foundOwn: true });
        const key = await appKey();
        const file = await session.backupFile("alice", PASSWORD);
        await anotherBrowser();
        expect([await given(file), await held(), record()]).toEqual([undefined, true, undefined]);
        return key;
    };
    /** What is here now: whether a vault of hers is kept, whether the file's secret is still held, and the app's key under the vault where one is kept (it is open). */
    const left = async () => ({ kept: record() !== undefined, held: await held(), key: record() ? await appKey() : undefined });
    const NOTHING_MADE = { kept: false, held: true, key: undefined };
    /** How many signing keys the vault's key store keeps. */
    const keysKept = () => [...rows.keys()].filter((id) => id.startsWith("key:")).length;

    it("THE OPENING OF THE VAULT'S OWN UNLOCK, WHICH TAKES WHAT IS HELD (session.ts `openWith`): the vault is made with the file's secret, and nothing is held any more", async () => {
        const key = await heldAlone();
        expect([await opened(LATER, { takesHeld: true }), await left()]).toEqual(["restored", { kept: true, held: false, key }]);
    });

    it("AN OPENING THAT IS TOLD NOTHING: the key opens nothing, no record is made, AND WHAT IS HELD STAYS HELD: the vault's own unlock's opening then makes the vault with it", async () => {
        const key = await heldAlone();
        expect([await ending(opened(LATER)), await left()]).toEqual(["wrong-passkey", NOTHING_MADE]);
        expect([await opened(LATER, { takesHeld: true }), await left()]).toEqual(["restored", { kept: true, held: false, key }]);
    });

    it("AN OPENING THAT IS TOLD THE PASSKEY WAS FOUND TO BE ALICE'S: the vault is made with the file's secret", async () => {
        const key = await heldAlone();
        expect([await opened(LATER, { foundOwn: true }), await left()]).toEqual(["restored", { kept: true, held: false, key }]);
    });

    it("THE OPENING OF A SIGN-IN AND OF THE PAGE ON THE WAY INTO AN APP (`adopt`), ITS CALLER NOT HAVING FOUND THE PASSKEY TO BE ALICE'S, whatever the passkey says of itself: nothing is made, what is held stays held, and no key is kept", async () => {
        await heldAlone();
        const kept = await used(LATER, "alice");
        const adopted = await ops.adopt(kept, "alice", 0n, 0n, await ops.unlockBegins("alice"), false).finally(() => kept.wipe());
        expect([adopted.vault, await left(), keysKept()]).toEqual(["wrong-passkey", NOTHING_MADE, 0]);
    });

    it("THE SAME OPENING, ITS CALLER HAVING FOUND THE PASSKEY TO MAKE THE KEY THE CHAIN NAMES: the vault is made with the file's secret, and her key is kept", async () => {
        const key = await heldAlone();
        const kept = await used(LATER);
        const adopted = await ops.adopt(kept, "alice", 0n, 0n, await ops.unlockBegins("alice"), true).finally(() => kept.wipe());
        expect([adopted.vault, await left(), keysKept()]).toEqual(["restored", { kept: true, held: false, key }, 1]);
    });

    it("THE VAULT'S OWN UNLOCK, THE CHAIN NAMES THE KEY THE PASSKEY MAKES: the vault is made with the file's secret, whatever the passkey says of itself", async () => {
        const key = await heldAlone();
        expect([await ownUnlock(LATER, chainNaming(LATER)), await left()]).toEqual([{ outcome: "restored" }, { kept: true, held: false, key }]);
    });

    it.each<[string, () => Chain]>([
        ["THE CHAIN STILL NAMES THE LOST PASSKEY'S KEYS", () => chainNaming(OWN)],
        ["THE CHAIN'S RECORD OF ALICE CANNOT BE READ", () => UNREAD],
        ["THE NODE REFUSES THE READ OF ALICE'S RECORD", () => REFUSED],
    ])("THE VAULT'S OWN UNLOCK, %s, AND THE PASSKEY SAYS ALICE: the vault is made with the file's secret. Whoever brought the file and its password has the vault's secret already, and the test keeps another account's passkey off it", async (_what, chain) => {
        const key = await heldAlone();
        expect([await ownUnlock(LATER, chain(), "alice"), await left()]).toEqual([{ outcome: "restored" }, { kept: true, held: false, key }]);
    });

    it("THE VAULT'S OWN UNLOCK, THE CHAIN ANSWERS THAT IT HAS NO ACCOUNT ALICE, AND THE PASSKEY SAYS ALICE: no vault is made for a name that no key controls. The answer says that the record was read and names no key, and what is held stays held", async () => {
        await heldAlone();
        expect([await ownUnlock(LATER, NO_ACCOUNT, "alice"), await left()]).toEqual([{ outcome: "not-its-passkey", read: true, none: true }, NOTHING_MADE]);
    });

    it.each<[string, () => Chain, object]>([
        ["THE CHAIN NAMES ANOTHER KEY", () => chainNaming(OWN), { outcome: "not-its-passkey", read: true }],
        ["THE CHAIN'S RECORD OF ALICE CANNOT BE READ", () => UNREAD, { outcome: "not-its-passkey", read: false }],
        ["THE NODE REFUSES THE READ OF ALICE'S RECORD", () => REFUSED, { outcome: "not-its-passkey", read: false, refused: true }],
        ["THE CHAIN ANSWERS THAT IT HAS NO ACCOUNT ALICE", () => NO_ACCOUNT, { outcome: "not-its-passkey", read: true, none: true }],
    ])("THE VAULT'S OWN UNLOCK, %s, AND THE PASSKEY IS NOT ALICE'S (it does not make the key the chain names, and says bob): nothing is made, what is held stays held, and the answer says how the read ended", async (_what, chain, outcome) => {
        await heldAlone();
        expect([await ownUnlock(STRANGER, chain(), "bob"), await left()]).toEqual([outcome, NOTHING_MADE]);
    });
});
