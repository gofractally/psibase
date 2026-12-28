// THE BACKUP FILE'S HINT OF WHAT OPENED THE VAULT IT WAS SAVED FROM (session.ts `BackupFile.byKey`;
// gofractally/psibase#3314): `byKey: true`, in the clear beside the network and the account, where the vault was last
// opened with the account's secret key. Where the file is read on a browser that has no vault of the account, the
// unlock that follows asks for the key first, and names no passkey to the device.
//
// A HINT AND NOTHING ELSE: exactly `true` or not there; it decides only which of the two is asked for first; the
// record the unlock makes is marked from what was used there.
//
// The store is the real one over a stand-in for the browser's database; the keys are made by the real functions. The
// password's key function is a stand-in (the real one takes a second or two and 128 MB a time): one key for one
// password and salt.
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { accountNumber } from "./derive";
import { fakeDatabase } from "./fake-database";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { wayAsked } from "./passkey/way-asked";
import { openVault } from "./vault.testkit";

vi.mock("@noble/hashes/scrypt", async () => {
    const { sha256 } = await import("@noble/hashes/sha256");
    const { concatBytes } = await import("@noble/hashes/utils");
    return { scryptAsync: async (password: Uint8Array, salt: Uint8Array) => sha256(concatBytes(password, salt)) };
});

const CHAIN = new Uint8Array(32).fill(7);
const PASSWORD = "correct horse battery";

/** What opens an account's vault: the wrap key and the vault's secret, as passkey/ops.ts `openVaultWith` makes them. */
const opener = (fill: number, account: string) => {
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(fill));
    const n = accountNumber(account);
    return { key: vaultWrapKey(CHAIN, root, n), p: vaultSecretOf(CHAIN, root, n), credentialId: new Uint8Array(16).fill(fill) };
};

let session: typeof import("./session");
let store: typeof import("./store");
/** A browser that keeps nothing yet. */
const anotherBrowser = async () => {
    vi.resetModules();
    vi.stubGlobal("indexedDB", fakeDatabase());
    session = await import("./session");
    store = await import("./store");
};
beforeEach(async () => {
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(bytesToHex(CHAIN))));
    await anotherBrowser();
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

const id = (account: string) => `${bytesToHex(CHAIN)}:${account}`;
/**
 * The vault is made or opened, just now (so that its page may save its file), by the account's key (`byKey`) or by a
 * passkey, which was found to be the account's: where no vault is kept one is made, from what is held from a backup
 * file where something is held.
 */
const open = (fill: number, account: string, byKey: boolean) => {
    const o = opener(fill, account);
    return openVault(session, store, account, o.key, o.credentialId, { fresh: true, derived: o.p, byKey, foundOwn: true });
};
/** The backup file of a vault of `account` that was opened as `byKey` says, as the file's fields. */
const fileOf = async (account: string, byKey: boolean): Promise<Record<string, unknown>> => {
    await open(0x11, account, byKey);
    return JSON.parse(await session.backupFile(account, PASSWORD));
};
/** The file is read on another browser, and held there for the unlock that follows. */
const restoredElsewhere = async (account: string, file: Record<string, unknown>) => {
    await anotherBrowser();
    await session.restoreVault(account, JSON.stringify(file), PASSWORD);
};
/** Which of the two the vault's page asks for first where its address says nothing of it (passkey/page.ts `start`). */
const askedFirst = async (account: string) => wayAsked(null, await store.markOf(id(account)));
const marked = async (account: string) => store.opensByKey(await store.load(id(account)));

describe("the backup file says what opened the vault it was saved from (session.ts `backupFile`)", () => {
    it("A VAULT OPENED WITH THE ACCOUNT'S SECRET KEY: `byKey: true`", async () => {
        expect((await fileOf("kay", true)).byKey).toBe(true);
    });
    it("A VAULT OPENED WITH A PASSKEY: the file says nothing of it", async () => {
        expect("byKey" in (await fileOf("pat", false))).toBe(false);
    });
    it("in the clear, beside the network and the account", async () => {
        expect(Object.keys(await fileOf("kay", true)).slice(0, 5)).toEqual(["kind", "version", "chainId", "account", "byKey"]);
    });
});

describe("the unlock that follows a restore asks by the file's hint (session.ts `restoreVault`, store.ts `markOf`)", () => {
    it("A KEY VAULT'S FILE: the key is asked for first", async () => {
        await restoredElsewhere("kay", await fileOf("kay", true));
        expect(await askedFirst("kay")).toBe("key");
    });
    it("A FILE THAT SAYS NOTHING (a passkey vault's, or one saved before the hint was kept): a passkey, as a record with no mark is asked", async () => {
        await restoredElsewhere("pat", await fileOf("pat", false));
        expect(await askedFirst("pat")).toBe("passkey");
    });
    it.each(["true", 1, {}])("READ AS EXACTLY `true`: %j is no hint", async (said) => {
        await restoredElsewhere("kay", { ...(await fileOf("kay", true)), byKey: said });
        expect(await askedFirst("kay")).toBe("passkey");
    });
    it("THE HINT RUNS OUT WITH WHAT IS HELD: a few minutes later a passkey is asked, as where nothing is held", async () => {
        await restoredElsewhere("kay", await fileOf("kay", true));
        const later = Date.now() + 6 * 60 * 1000;
        vi.spyOn(Date, "now").mockReturnValue(later);
        expect(await askedFirst("kay")).toBe("passkey");
    });
    it("ASKING TAKES NOTHING: the unlock that follows still restores the vault", async () => {
        await restoredElsewhere("kay", await fileOf("kay", true));
        await askedFirst("kay");
        expect(await open(0x11, "kay", true)).toBe("restored");
    });
});

describe("the hint opens nothing and marks nothing: the restored vault's record says what was used at the unlock", () => {
    it("a passkey used after a key vault's file: no mark", async () => {
        await restoredElsewhere("kay", await fileOf("kay", true));
        await open(0x22, "kay", false);
        expect(await marked("kay")).toBe(false);
    });
    it("the key used after a file that says nothing: marked", async () => {
        await restoredElsewhere("pat", await fileOf("pat", false));
        await open(0x22, "pat", true);
        expect(await marked("pat")).toBe(true);
    });
});

describe("a vault that is here is asked by its own record (store.ts `markOf`)", () => {
    it("the key where the record says key", async () => {
        await open(0x11, "kay", true);
        expect(await askedFirst("kay")).toBe("key");
    });
    it("a passkey where it does not, whatever is held beside it", async () => {
        await open(0x11, "pat", false);
        await store.holdRestore(id("pat"), new Uint8Array(32).fill(9), undefined, true);
        expect(await askedFirst("pat")).toBe("passkey");
    });
});
