// V COMES FROM THE PASSKEY (decided 2026-12-10; README, "V comes from the passkey"). What a vault's secret is in a
// browser that never saw the account, what becomes of a vault from before, and what the settings key is made from.
//
// The store is the real one over a stand-in for the browser's database (each `browser()` is another device); the
// keys are made by the real functions from a passkey's secret (its PRF output), as passkey/ops.ts makes them.
import { bytesToHex } from "@noble/hashes/utils";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { portableWrapKey, serviceSecret, settingsKey, stateKey } from "./derive";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { accountNumber } from "./derive";

const CHAIN = new Uint8Array(32).fill(7);

/** A device: its own database. `use()` puts it in front (what `indexedDB` is from then on). */
const browser = () => {
    const rows = new Map<string, unknown>();
    const request = <T>(tx: { oncomplete?: () => void }, result: T) => {
        const req = { result };
        queueMicrotask(() => tx.oncomplete?.());
        return req;
    };
    const db = {
        createObjectStore: () => undefined,
        close: () => undefined,
        transaction: () => {
            const tx: { oncomplete?: () => void; objectStore: () => unknown } = {
                objectStore: () => ({
                    get: (id: string) => request(tx, rows.get(id)),
                    put: (row: { id: string }) => (rows.set(row.id, row), request(tx, row.id)),
                    delete: (id: string) => (rows.delete(id), request(tx, undefined)),
                    getAllKeys: () => request(tx, [...rows.keys()]),
                }),
            };
            return tx;
        },
    };
    const idb = {
        open: () => {
            const req: { result: typeof db; onsuccess?: () => void } = { result: db };
            queueMicrotask(() => req.onsuccess?.());
            return req;
        },
    };
    return { rows, use: () => void ((globalThis as { indexedDB?: unknown }).indexedDB = idb) };
};

/** What a passkey unlocks for an account: the wrap key and P, as passkey/ops.ts `openVaultWith` makes them. */
const passkey = (secret: number, account: string) => {
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(secret));
    const n = accountNumber(account);
    return { root, key: vaultWrapKey(CHAIN, root, n), p: vaultSecretOf(CHAIN, root, n), credentialId: new Uint8Array(16).fill(secret) };
};

let session: typeof import("./session");
let store: typeof import("./store");
beforeEach(async () => {
    vi.resetModules();
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(bytesToHex(CHAIN))));
    session = await import("./session");
    store = await import("./store");
});

const idOf = (account: string) => `${bytesToHex(CHAIN)}:${account}`;
const vOf = async (account: string) => bytesToHex((await store.recall(idOf(account)))!);
const settingsOf = async (account: string, app: string) => {
    const v = (await store.recall(idOf(account)))!;
    const key = await session.settingsKeyOf(account, app, v);
    return key && bytesToHex(key);
};
const open = (k: ReturnType<typeof passkey>, account: string, more: { forNewAccount?: boolean; startAgain?: boolean; legacy?: boolean } = {}) =>
    session.openWith(account, k.key, k.credentialId, false, more.forNewAccount ?? false, more.startAgain ?? more.forNewAccount ?? false, more.legacy ? undefined : k.p);

describe("the vault secret from the passkey", () => {
    it("has this value (passkey secret = 2a x64, chain = 07 x32, account alice): 32 bytes, worked out apart from this code", () => {
        const k = passkey(0x2a, "alice");
        expect(bytesToHex(k.p)).toBe("8a87cb11c0ce42a6723a6ccf6ec76a04c3e23409bfc545b57dd155aa5620c268");
    });
    it("is another secret for another account, network and passkey; and is not the root or the wrap key", () => {
        const k = passkey(0x2a, "alice");
        const all = [k.p, k.root, k.key, passkey(0x2a, "bob").p, passkey(0x2b, "alice").p, vaultSecretOf(new Uint8Array(32).fill(8), k.root, accountNumber("alice"))].map(bytesToHex);
        expect(new Set(all).size).toBe(all.length);
    });
});

describe("a vault made by the passkey", () => {
    it("two devices that never saw the account, the same passkey: the same V, the same app secrets, the same settings key", async () => {
        const [a, b] = [browser(), browser()];
        const k = passkey(0x2a, "alice");
        a.use();
        expect(await open(k, "alice")).toBe("created");
        const onA = { v: await vOf("alice"), settings: await settingsOf("alice", "home") };
        b.use();
        expect(await store.load(idOf("alice"))).toBeUndefined();
        expect(await open(k, "alice")).toBe("created");
        expect(await vOf("alice")).toBe(onA.v);
        expect(await settingsOf("alice", "home")).toBe(onA.settings);
        expect(onA.v).toBe(bytesToHex(k.p));
        expect((await store.load(idOf("alice")))?.rooted).toBe(true);
        // (The settings key is the one the derivation always named, K(V_S, 6, service), with V = P.)
        const scope = { chainId: CHAIN, account: "alice" };
        expect(onA.settings).toBe(bytesToHex(settingsKey(serviceSecret(k.p, scope, "home"), scope, "home")));
        expect(onA.settings).toBe("c7d07173c72428d10f4780f832302ac7b96c9d748a01fb92b5eb27a37077b3f4");
    });
    it("another app and another account have other settings keys", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        await open(passkey(0x2a, "bob"), "bob");
        const keys = [await settingsOf("alice", "home"), await settingsOf("alice", "forum"), await settingsOf("bob", "home")];
        expect(new Set(keys).size).toBe(3);
    });
    it("opens again with the passkey and keeps its V", async () => {
        browser().use();
        const k = passkey(0x2a, "alice");
        await open(k, "alice");
        const v = await vOf("alice");
        await store.lock(idOf("alice"));
        expect(await store.recall(idOf("alice"))).toBeUndefined();
        expect(await open(k, "alice")).toBe("unlocked");
        expect(await vOf("alice")).toBe(v);
    });
    it("a sign-up that was given up: the name asked for again with a new passkey starts the vault again, from that passkey", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice", { forNewAccount: true });
        const next = passkey(0x2b, "alice");
        expect(await open(next, "alice", { forNewAccount: true })).toBe("created");
        expect(await vOf("alice")).toBe(bytesToHex(next.p));
    });
});

describe("a vault from before (its V made at random in a browser)", () => {
    const before = async (k: ReturnType<typeof passkey>) => {
        expect(await open(k, "alice", { legacy: true })).toBe("created");
        const v = await vOf("alice");
        expect(v).not.toBe(bytesToHex(k.p));
        return v;
    };
    it("still opens to the V it had, and everything that hung off V is as it was", async () => {
        browser().use();
        const k = passkey(0x2a, "alice");
        const v = await before(k);
        await store.lock(idOf("alice"));
        expect(await open(k, "alice")).toBe("unlocked");
        expect(await vOf("alice")).toBe(v);
        const record = await store.load(idOf("alice"));
        expect(record?.rooted).toBeUndefined();
        expect(record?.wrappers.length).toBe(1);
    });
    it("makes no settings key until the passkey is used; then the one every device with the passkey makes", async () => {
        const [old, fresh] = [browser(), browser()];
        const k = passkey(0x2a, "alice");
        old.use();
        await before(k);
        // (Unlocked from before, the passkey not used since: nothing is made from a V that is not P.)
        expect(await settingsOf("alice", "home")).toBeUndefined();
        await open(k, "alice");
        const here = await settingsOf("alice", "home");
        expect(here).toBeDefined();
        fresh.use();
        await open(k, "alice");
        expect(await settingsOf("alice", "home")).toBe(here);
    });
    it("keeps P sealed under a key of its V, and nothing of P in the clear", async () => {
        const b = browser();
        b.use();
        const k = passkey(0x2a, "alice");
        const v = await before(k);
        await open(k, "alice");
        const record = (await store.load(idOf("alice")))!;
        const kept = bytesToHex(record.portable!.data);
        expect(kept).not.toContain(bytesToHex(k.p));
        const scope = { chainId: CHAIN, account: "alice" };
        const vBytes = (await store.recall(idOf("alice")))!;
        expect(bytesToHex((await store.portableOf(idOf("alice"), vBytes, portableWrapKey(vBytes, scope)))!)).toBe(bytesToHex(k.p));
        // Another key does not open it, and the key is not one the vault uses for anything else.
        await expect(store.portableOf(idOf("alice"), vBytes, stateKey(vBytes, scope))).rejects.toBeDefined();
        expect(v).toBe(bytesToHex(vBytes));
    });
});

describe("more than one passkey", () => {
    it("a second passkey, where the vault is unlocked: it opens the same vault, and the first passkey's P stands", async () => {
        browser().use();
        const [first, second] = [passkey(0x2a, "alice"), passkey(0x2b, "alice")];
        await open(first, "alice");
        const was = { v: await vOf("alice"), settings: await settingsOf("alice", "home") };
        expect(await open(second, "alice")).toBe("unlocked");
        expect((await store.load(idOf("alice")))?.wrappers.length).toBe(2);
        await store.lock(idOf("alice"));
        expect(await open(second, "alice")).toBe("unlocked");
        expect(await vOf("alice")).toBe(was.v);
        expect(await settingsOf("alice", "home")).toBe(was.settings);
    });
    it("a second passkey, where the vault is locked: refused, and the vault is left exactly as it is", async () => {
        const b = browser();
        b.use();
        await open(passkey(0x2a, "alice"), "alice");
        await store.lock(idOf("alice"));
        const before = JSON.stringify([...b.rows.keys()]);
        await expect(open(passkey(0x2b, "alice"), "alice")).rejects.toThrow("wrong-passkey");
        expect(JSON.stringify([...b.rows.keys()])).toBe(before);
    });
    it("a second passkey on a device that never saw the account: ANOTHER V and another settings key (what the wrapper kept with the passkeys is for)", async () => {
        const [a, b] = [browser(), browser()];
        a.use();
        await open(passkey(0x2a, "alice"), "alice");
        const onA = await settingsOf("alice", "home");
        b.use();
        await open(passkey(0x2b, "alice"), "alice");
        expect(await settingsOf("alice", "home")).not.toBe(onA);
    });
});

// ALL ENCRYPTION AND DECRYPTION IS DONE IN THE VAULT AND THE RESULT PASSED BACK (2026-12-10): the frame's two
// operations, as Supervisor's `host` reaches them (answer.ts -> keystore.ts), on the vault's own storage.
describe("an app's data is sealed and opened in the vault, and no key is handed out", () => {
    const hex = (text: string) => bytesToHex(new TextEncoder().encode(text));
    const text = (h: string) => new TextDecoder().decode(Uint8Array.from(h.match(/../g) ?? [], (b) => parseInt(b, 16)));
    let answer: typeof import("./answer").answer;
    beforeEach(async () => {
        // (The vault's own page: its storage is worked on directly. place.ts.)
        const w: Record<string, unknown> = {};
        w.top = w;
        vi.stubGlobal("window", w);
        answer = (await import("./answer")).answer;
    });
    const seal = async (account: string, app: string, name: string, data: string, as = "host") => ((await answer(as, account, { op: "ks/seal", account, app, name, data: hex(data) } as never)) as { sealed: string }).sealed;
    const unseal = async (account: string, app: string, name: string, sealed: string, as = "host") => text(((await answer(as, account, { op: "ks/open", account, app, name, sealed } as never)) as { data: string }).data);

    it("keeps a byte view binary through the vault, checks the envelope, and binds its scope", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        const scope = { account: "alice", app: "notes", name: "settings" };
        const data = new Uint8Array([91, 0, 255, 8, 91]).subarray(1, 4);
        const { sealed } = await answer("host", "alice", { ...scope, op: "ks/seal", data } as never) as {sealed: Uint8Array};
        const {VaultEnvelope} = await import("./sealed-data");
        expect(sealed).toBeInstanceOf(Uint8Array);
        expect(VaultEnvelope.decode(sealed).ciphertext).toHaveLength(data.length + 16);
        const read = (blob: Uint8Array, name = scope.name) => answer("host", "alice", { ...scope, name, op: "ks/open", sealed: blob } as never);
        expect(await read(sealed)).toEqual({data: data.slice()});
        await expect(read(sealed, "other")).rejects.toThrow();
        await expect(read(sealed.subarray(1))).rejects.toThrow();
        const changed = sealed.slice();
        changed[changed.length - 1] ^= 1;
        await expect(read(changed)).rejects.toThrow();
    });
    it("what is sealed opens again, says nothing of itself, and is sealed anew each time", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        const sealed = await seal("alice", "home", "preferences", '{"appearance":"dark"}');
        expect(text(sealed)).not.toContain("appearance");
        expect(Object.keys(JSON.parse(text(sealed)))).toEqual(["v", "alg", "nonce", "data"]);
        expect(await unseal("alice", "home", "preferences", sealed)).toBe('{"appearance":"dark"}');
        expect(await seal("alice", "home", "preferences", '{"appearance":"dark"}')).not.toBe(sealed);
    });
    it("another device with the same passkey opens it", async () => {
        const [a, b] = [browser(), browser()];
        const k = passkey(0x2a, "alice");
        a.use();
        await open(k, "alice");
        const sealed = await seal("alice", "home", "preferences", "light");
        b.use();
        await open(k, "alice");
        expect(await unseal("alice", "home", "preferences", sealed)).toBe("light");
    });
    it("another app cannot open it, nor the same app under another name, nor another account", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        await open(passkey(0x2a, "bob"), "bob");
        const sealed = await seal("alice", "home", "preferences", "light");
        await expect(unseal("alice", "forum", "preferences", sealed)).rejects.toThrow(/not sealed for this app and account/);
        await expect(unseal("alice", "home", "other", sealed)).rejects.toThrow(/not sealed for this app and account/);
        await expect(unseal("bob", "home", "preferences", sealed)).rejects.toThrow(/not sealed for this app and account/);
    });
    it("what was changed is refused", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        const file = JSON.parse(text(await seal("alice", "home", "preferences", "light")));
        const flipped = { ...file, data: (file.data[0] === "0" ? "1" : "0") + file.data.slice(1) };
        await expect(unseal("alice", "home", "preferences", hex(JSON.stringify(flipped)))).rejects.toThrow(/was changed/);
        await expect(unseal("alice", "home", "preferences", hex(JSON.stringify({ ...file, nonce: "00".repeat(12) })))).rejects.toThrow(/was changed/);
        await expect(unseal("alice", "home", "preferences", hex("{}"))).rejects.toThrow(/not sealed data/);
        await expect(unseal("alice", "home", "preferences", hex("not json"))).rejects.toThrow(/not sealed data/);
    });
    it("only Supervisor's host may ask: an app's plugin (any other service) is refused, whatever app it names", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        const sealed = await seal("alice", "home", "preferences", "light");
        await expect(seal("alice", "home", "preferences", "x", "forum")).rejects.toThrow(/not a request an app can make/);
        await expect(unseal("alice", "home", "preferences", sealed, "forum")).rejects.toThrow(/not a request an app can make/);
        await expect(unseal("alice", "home", "preferences", sealed, "home")).rejects.toThrow(/not a request an app can make/);
    });
    it("a locked vault answers that it is locked, and asks nobody anything; an old vault whose passkey was not used since says so", async () => {
        browser().use();
        const k = passkey(0x2a, "alice");
        await open(k, "alice");
        const sealed = await seal("alice", "home", "preferences", "light");
        await store.lock(idOf("alice"));
        await expect(unseal("alice", "home", "preferences", sealed)).rejects.toMatchObject({ code: "locked" });
        browser().use();
        await open(k, "alice", { legacy: true });
        await expect(seal("alice", "home", "preferences", "light")).rejects.toMatchObject({ code: "locked", detail: { passkey: true } });
    });
    it("takes settings, not files: a name of the app's own, and at most 256 KiB", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        await expect(seal("alice", "home", "../x", "light")).rejects.toThrow(/not a name/);
        await expect(seal("alice", "Not An App", "preferences", "light")).rejects.toThrow();
        const big = "00".repeat(session.MAX_SEAL + 1);
        await expect(answer("host", "alice", { op: "ks/seal", account: "alice", app: "home", name: "preferences", data: big } as never)).rejects.toThrow(/more than is sealed at once/);
    });
});
