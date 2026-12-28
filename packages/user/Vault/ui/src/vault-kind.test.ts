// WHAT OPENS A VAULT, AS ITS RECORD KEEPS IT (store.ts `byKey`; gofractally/psibase#3314): the account's secret key,
// typed in a passkey's place, or a passkey. The vault's pages read it while the vault is locked, and ask for the key
// at once where it says key. Written where the vault is made and at every unlock, from what was just used.
//
// The store is the real one over a stand-in for the browser's database; the keys are made by the real functions. The
// browser keeps the vault's cookies (the kit's jar): an unlock opens no vault where it does not (passkey/ops.ts
// `openVaultWith`).
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeJar } from "./browser.testkit";
import { accountNumber } from "./derive";
import { fakeDatabase } from "./fake-database";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { inPlaceOfPasskey } from "./passkey/secret-key";
import { openVault } from "./vault.testkit";

const CHAIN = new Uint8Array(32).fill(7);

/** What opens an account's vault: the wrap key and the vault's secret, as passkey/ops.ts `openVaultWith` makes them. */
const opener = (fill: number, account: string) => {
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(fill));
    const n = accountNumber(account);
    return { key: vaultWrapKey(CHAIN, root, n), p: vaultSecretOf(CHAIN, root, n), credentialId: new Uint8Array(16).fill(fill) };
};

let session: typeof import("./session");
let store: typeof import("./store");
let ops: typeof import("./passkey/ops");
let passkey: typeof import("./passkey/passkey");
beforeEach(async () => {
    vi.resetModules();
    vi.stubGlobal("indexedDB", fakeDatabase());
    vi.stubGlobal("document", fakeJar().document());
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(bytesToHex(CHAIN))));
    session = await import("./session");
    store = await import("./store");
    ops = await import("./passkey/ops");
    passkey = await import("./passkey/passkey");
});
afterEach(() => vi.unstubAllGlobals());

const id = (account: string) => `${bytesToHex(CHAIN)}:${account}`;
/** The account's vault is made, or opened again, with what was found to be the account's: where none is kept it is made; a locked vault that it does not open stays as it is. */
const open = (o: ReturnType<typeof opener>, account: string, byKey: boolean) => openVault(session, store, account, o.key, o.credentialId, { derived: o.p, byKey, foundOwn: true });
/** As the unlock's own road says it of what makes the key the chain names: not for a new account, nothing taken that is held, found to be the account's. */
const FOUND = [false, false, false, true] as const;
const marked = async (account: string) => store.opensByKey(await store.load(id(account)));

describe("the vault's record of what opens it, written where the vault is made and at every unlock (session.ts `openWith`)", () => {
    it("MADE WITH THE ACCOUNT'S SECRET KEY: marked", async () => {
        await open(opener(0x11, "kay"), "kay", true);
        expect(await marked("kay")).toBe(true);
    });
    it("MADE WITH A PASSKEY: no mark", async () => {
        await open(opener(0x22, "pat"), "pat", false);
        expect(await marked("pat")).toBe(false);
    });
    it("A VAULT FROM BEFORE THE MARK WAS KEPT gets it at its next unlock with the key", async () => {
        await open(opener(0x11, "kay"), "kay", false);
        await store.lock(id("kay"));
        await open(opener(0x11, "kay"), "kay", true);
        expect(await marked("kay")).toBe(true);
    });
    it("A PASSKEY THAT OPENS THE SAME VAULT LATER TAKES THE MARK AWAY", async () => {
        await open(opener(0x11, "kay"), "kay", true);
        await store.lock(id("kay"));
        await open(opener(0x11, "kay"), "kay", false);
        expect(await marked("kay")).toBe(false);
    });
    it("THE MARK STAYS WHILE THE VAULT IS LOCKED: that is when the pages read it", async () => {
        await open(opener(0x11, "kay"), "kay", true);
        await store.lock(id("kay"));
        expect(await marked("kay")).toBe(true);
    });
    it("A KEY THAT DOES NOT OPEN THE VAULT WRITES NO MARK", async () => {
        await open(opener(0x22, "pat"), "pat", false);
        await store.lock(id("pat"));
        await open(opener(0x11, "pat"), "pat", true).catch(() => undefined);
        expect(await marked("pat")).toBe(false);
    });
    it("and a passkey that does not open it takes none away", async () => {
        await open(opener(0x11, "kay"), "kay", true);
        await store.lock(id("kay"));
        await open(opener(0x22, "kay"), "kay", false).catch(() => undefined);
        expect(await marked("kay")).toBe(true);
    });
});

describe("what was just used says which kind it is (passkey/ops.ts `openVaultWith`)", () => {
    it("the account's secret key, typed: the vault is marked", async () => {
        // (What the unlock reads where it begins, as a page reads it before it asks: `unlockBegins`.)
        await ops.openVaultWith(await passkey.unlockWith(inPlaceOfPasskey(new Uint8Array(64).fill(0x11))), "kay", false, await ops.unlockBegins("kay"), ...FOUND);
        expect(await marked("kay")).toBe(true);
    });
    it("a passkey: no mark", async () => {
        await ops.openVaultWith(await passkey.unlockWith({ credentialId: new Uint8Array(32).fill(0x5c), secret: new Uint8Array(64).fill(0x22), secretIs: "passkey" }), "pat", false, await ops.unlockBegins("pat"), ...FOUND);
        expect(await marked("pat")).toBe(false);
    });
});
