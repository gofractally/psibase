// @vitest-environment node
// A VAULT'S RECORD KEEPS A CHECK VALUE OF ITS SECRET (gofractally/psibase#3461; store.ts `VaultRecord.check`).
//
// A locked vault's record holds nothing that a secret handed in from outside can be checked against: its wrappers
// open only under a passkey's key, and a state is kept only once there is something to keep. THE CHECK VALUE tells
// whether a secret is this vault's own while the vault is locked (store.ts `opensCheck`). It is written by the opening
// that has the secret at hand (session.ts `openWith`): at the making, and at the next opening of a record that has
// none. Once, and never replaced. It stays in this browser's record.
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
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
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
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(secret));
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
/** THE RECORD HAS NO CHECK: taken out of the stored row by hand. (A record that no opening has written one for.) */
const checkTakenOut = () => {
    const { check: _none, ...rest } = record()!;
    rows.set(ID, rest);
};

describe("A VAULT'S RECORD KEEPS A CHECK VALUE OF ITS SECRET, written by the opening that has the secret at hand", () => {
    it("A VAULT THAT IS MADE has it from its making: the vault's own secret opens it, another secret does not, and it opens for no other vault's id", async () => {
        expect(await opened(OWN)).toBe("created");
        const check = record()!.check;
        expect([check?.nonce.length, check?.tag.length]).toEqual([12, 16]);
        const own = await keyOfOpenVault();
        const another = stateKey(new Uint8Array(32).fill(9), { chainId: CHAIN, account: "alice" });
        expect([await store.opensCheck(ID, own, check), await store.opensCheck(ID, another, check), await store.opensCheck(`${bytesToHex(CHAIN)}:bob`, own, check)]).toEqual([true, false, false]);
    });

    it("A VAULT RESTORED FROM ITS BACKUP FILE IN ANOTHER BROWSER has it from its making there: the secret of the vault the file was saved from opens it", async () => {
        await opened(OWN, { fresh: true });
        const own = await keyOfOpenVault();
        const file = await session.backupFile("alice", PASSWORD);
        await anotherBrowser();
        await session.restoreVault("alice", file, PASSWORD);
        expect(await opened(LATER)).toBe("restored");
        const check = record()!.check;
        expect([check?.nonce.length, check?.tag.length]).toEqual([12, 16]);
        expect(await store.opensCheck(ID, own, check)).toBe(true);
    });

    it("A RECORD THAT HAS NONE gets it at its next opening: the vault's own secret opens it", async () => {
        await opened(OWN);
        const own = await keyOfOpenVault();
        checkTakenOut();
        await store.lock(ID);
        expect(record()!.check).toBeUndefined();
        expect(await opened(OWN)).toBe("unlocked");
        const check = record()!.check;
        expect([check?.nonce.length, check?.tag.length]).toEqual([12, 16]);
        expect(await store.opensCheck(ID, own, check)).toBe(true);
    });

    it("WHERE IT CANNOT BE KEPT THE VAULT OPENS ALL THE SAME, and the next opening keeps it", async () => {
        const keeping = vi.spyOn(store, "keepCheck").mockRejectedValueOnce(new Error("the store failed"));
        expect(await opened(OWN)).toBe("created");
        expect([keeping.mock.calls.length, record()!.check, record()!.cache !== undefined]).toEqual([1, undefined, true]);
        await store.lock(ID);
        expect(await opened(OWN)).toBe("unlocked");
        expect([keeping.mock.calls.length, record()!.check !== undefined]).toEqual([2, true]);
    });

    it("A RECORD WITH NO CHECK TELLS NOTHING: no secret opens it, the vault's own neither", async () => {
        await opened(OWN);
        expect(await store.opensCheck(ID, await keyOfOpenVault(), undefined)).toBe(false);
    });

    it("ONCE: the next opening leaves its bytes, and so does the unlock that gives a later passkey its wrapper; neither seals one", async () => {
        const keeping = vi.spyOn(store, "keepCheck");
        await opened(OWN);
        const first = bytesOf(record()!.check);
        expect(first).toBeDefined();
        await store.lock(ID);
        await opened(OWN);
        const second = bytesOf(record()!.check);
        // (The vault is open: the later passkey opens no wrapper and is given one.)
        await opened(LATER);
        expect([record()!.wrappers.length, second, bytesOf(record()!.check), keeping.mock.calls.length]).toEqual([2, first, first, 1]);
    });

    it("ANOTHER TAB'S OPENING WROTE ONE MEANWHILE: this opening leaves that one, whichever of its reads the other came before", async () => {
        /** A record with no check, locked, and the check an opening wrote for it before. */
        const lockedWithNone = async () => {
            rows.clear();
            await opened(OWN);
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
        await opened(OWN);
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
        await opened(OWN, { fresh: true });
        expect(record()!.check).toBeDefined();
        const file = JSON.parse(await session.backupFile("alice", PASSWORD)) as Record<string, unknown>;
        const unit = await store.wrapperUnit(ID, passkey(OWN).credentialId);
        expect([Object.keys(file), Object.keys(unit!)]).toEqual([
            ["kind", "version", "chainId", "account", "kdf", "nonce", "data"],
            ["version", "chain", "account", "revision", "wrapper", "state"],
        ]);
    });
});
