// THE KEY ROOTS IN THE VAULT (keystore.ts `ks/roots`, `ks/app-public`, `ks/app-decap`, `ks/app-sign`; README, "Key
// roots"): what each answers, to whom, where, and that no answer and no grant ever holds a private key.
//
// The store is the real one over a stand-in for the browser's database (each `browser()` is another device); the
// keys are made by the real functions from a passkey's secret, as passkey/ops.ts makes them.
import { readFileSync, readdirSync } from "node:fs";

import { secp256k1 } from "@noble/curves/secp256k1";
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex, hexToBytes, randomBytes, utf8ToBytes } from "@noble/hashes/utils";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { accountNumber, serviceSecret } from "./derive";
import { GRANT_VERSION, encodeGrant } from "./enter/grant";
import { type AppScope, appNumber, appPrivate, appSecret, boxOpen, publicOf, rootPrivate, sealTo, verifyFor } from "./key-roots";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";

const CHAIN = new Uint8Array(32).fill(7);
const hex = bytesToHex;
const label = (text: string) => hex(utf8ToBytes(text));
const NOTE = label("note/1");

/** A device: its own database. `use()` puts it in front. */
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

const passkey = (secret: number, account: string) => {
    const root = rootFrom(CHAIN, new Uint8Array(32).fill(secret));
    const n = accountNumber(account);
    return { root, key: vaultWrapKey(CHAIN, root, n), p: vaultSecretOf(CHAIN, root, n), credentialId: new Uint8Array(16).fill(secret) };
};

let session: typeof import("./session");
let store: typeof import("./store");
let answer: typeof import("./answer").answer;
/** The modules anew, as the vault's own page (`own`) or as a frame under another site's page in a browser that keeps storage apart. */
const load = async (own: boolean) => {
    vi.resetModules();
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(hex(CHAIN))));
    const w: Record<string, unknown> = {};
    w.top = own ? w : {};
    vi.stubGlobal("window", w);
    session = await import("./session");
    store = await import("./store");
    answer = (await import("./answer")).answer;
};
beforeEach(() => load(true));

const open = (k: ReturnType<typeof passkey>, account: string, legacy = false) => session.openWith(account, k.key, k.credentialId, false, false, false, legacy ? undefined : k.p);
const ks = <T>(request: Record<string, unknown>, as = "host", account = "host") => answer(as, account, request as never) as Promise<T>;
type Roots = { enc: string; sig: string };
const rootsOf = (account: string) => ks<Roots>({ op: "ks/roots", account });
const appKeys = (account: string, app: string, roots: Roots | null) => ks<Roots>({ op: "ks/app-public", account, app, roots });
const scope = (account: string, app: string): AppScope => ({ chainId: CHAIN, account: accountNumber(account), app: appNumber(app) });
/** What somebody else does with the directory's entry of `to`: a note sealed to its key in `app`. Nothing of `to`'s vault is used. */
const sealFor = async (to: string, app: string, roots: Roots, text: string, context = "note/1") => {
    const key = hexToBytes((await appKeys(to, app, roots)).enc);
    const sealed = await sealTo(key, scope(to, app), utf8ToBytes(context), utf8ToBytes(text), randomBytes(32));
    return { eph: hex(sealed.slice(0, 33)), box: sealed.slice(33) };
};
const decap = async (account: string, app: string, eph: string, context = NOTE, more: Record<string, unknown> = {}) =>
    hexToBytes((await ks<{ secrets: string[] }>({ op: "ks/app-decap", account, app, items: [{ eph, context }], ...more })).secrets[0]);
const read = async (account: string, app: string, sealed: { eph: string; box: Uint8Array }, context = "note/1") =>
    new TextDecoder().decode(await boxOpen(await decap(account, app, sealed.eph, label(context)), utf8ToBytes(context), sealed.box));

describe("ks/roots: the account's two public roots", () => {
    it("are the same on two devices that never saw the account, with the same passkey; and are the public halves of what key-roots.ts makes from P", async () => {
        const [a, b] = [browser(), browser()];
        const k = passkey(0x2a, "bob");
        a.use();
        await open(k, "bob");
        const onA = await rootsOf("bob");
        b.use();
        await open(k, "bob");
        expect(await rootsOf("bob")).toEqual(onA);
        expect(Object.keys(onA).sort()).toEqual(["enc", "sig"]);
        expect(onA.enc).toBe(hex(Uint8Array.from([...publicOf(rootPrivate(k.p, CHAIN, "bob", "enc")).key, ...rootPrivate(k.p, CHAIN, "bob", "enc").chainCode])));
        expect(onA.enc.length).toBe(130);
        expect(onA.enc).not.toBe(onA.sig);
    });
    it("another account, and another passkey of the same account, have other roots", async () => {
        browser().use();
        await open(passkey(0x2a, "bob"), "bob");
        await open(passkey(0x2a, "alice"), "alice");
        const bob = await rootsOf("bob");
        expect((await rootsOf("alice")).enc).not.toBe(bob.enc);
        browser().use();
        await open(passkey(0x2b, "bob"), "bob");
        expect((await rootsOf("bob")).enc).not.toBe(bob.enc);
    });
    it("a locked vault says so; a vault from before whose passkey was not used since says the passkey is needed; nobody is asked anything", async () => {
        browser().use();
        const k = passkey(0x2a, "bob");
        await open(k, "bob");
        await store.lock(`${hex(CHAIN)}:bob`);
        await expect(rootsOf("bob")).rejects.toMatchObject({ code: "locked" });
        await expect(rootsOf("carol")).rejects.toMatchObject({ code: "locked" });
        browser().use();
        await open(k, "bob", true);
        await expect(rootsOf("bob")).rejects.toMatchObject({ code: "locked", detail: { passkey: true } });
        await expect(ks({ op: "ks/app-decap", account: "bob", app: "notes", items: [{ eph: hex(secp256k1.getPublicKey(randomBytes(32), true)), context: NOTE }] })).rejects.toMatchObject({ code: "locked", detail: { passkey: true } });
    });
});

describe("ks/app-public: anybody's key in an app, from the directory's roots", () => {
    it("is the key the account's own vault uses for that app; another app's is another", async () => {
        browser().use();
        const k = passkey(0x2a, "bob");
        await open(k, "bob");
        const roots = await rootsOf("bob");
        // Made on a device that has nothing of bob's: only the two public roots.
        browser().use();
        const notes = await appKeys("bob", "notes", roots);
        expect(notes.enc).toBe(hex(secp256k1.getPublicKey(appPrivate(rootPrivate(k.p, CHAIN, "bob", "enc"), appNumber("notes")), true)));
        expect(notes.sig).toBe(hex(secp256k1.getPublicKey(appPrivate(rootPrivate(k.p, CHAIN, "bob", "sig"), appNumber("notes")), true)));
        const other = await appKeys("bob", "notes2", roots);
        expect([other.enc, other.sig, notes.sig]).not.toContain(notes.enc);
    });
    it("AN ACCOUNT WITH NO ROOTS HAS NO KEY: refused as `no-roots`, and nothing is answered in a root's place", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        await expect(appKeys("bob", "notes", null)).rejects.toMatchObject({ code: "no-roots", detail: { account: "bob" } });
        await expect(ks({ op: "ks/app-public", account: "bob", app: "notes" })).rejects.toMatchObject({ code: "no-roots" });
        // Not the caller's own roots, and not a signing key in a root's place: what is not a root is refused.
        const signingKey = hex(secp256k1.getPublicKey(randomBytes(32), true));
        await expect(appKeys("bob", "notes", { enc: signingKey, sig: signingKey })).rejects.toMatchObject({ code: "invalid-input" });
        const mine = await rootsOf("alice");
        await expect(appKeys("bob", "notes", { enc: mine.enc, sig: "02" + "00".repeat(31) + "05" + "00".repeat(32) })).rejects.toMatchObject({ code: "invalid-input" });
        await expect(appKeys("bob", "Not An App", mine)).rejects.toMatchObject({ code: "invalid-input" });
    });
});

describe("a note sealed to an account's key in an app it has never opened", () => {
    it("opens in that app, on any device with the passkey; another app's operation does not open it; nor does another label", async () => {
        const [first, second, alices] = [browser(), browser(), browser()];
        const k = passkey(0x2a, "bob");
        first.use();
        await open(k, "bob");
        const roots = await rootsOf("bob"); // what bob's platform published, once, before any app
        // alice, on her device, with the directory's entry and nothing else of bob's:
        alices.use();
        await open(passkey(0x11, "alice"), "alice");
        const sealed = await sealFor("bob", "notes", roots, "hello bob");
        // bob opens `notes` for the first time:
        first.use();
        expect(await read("bob", "notes", sealed)).toBe("hello bob");
        // app Y, under the same account, asks the same of the vault and gets a secret that opens nothing:
        await expect(read("bob", "notes2", sealed)).rejects.toThrow(/not sealed to this key/);
        // another message type's label:
        await expect(read("bob", "notes", sealed, "note/2")).rejects.toThrow(/not sealed to this key/);
        // alice's own vault cannot:
        alices.use();
        await expect(read("alice", "notes", sealed)).rejects.toThrow(/not sealed to this key/);
        // bob's second device, which never saw the account before its passkey was used there:
        second.use();
        await open(k, "bob");
        expect(await read("bob", "notes", sealed)).toBe("hello bob");
    });
    it("a device whose passkey is not the one the roots were made with says so, where the caller names the key it expects", async () => {
        browser().use();
        await open(passkey(0x2a, "bob"), "bob");
        const roots = await rootsOf("bob");
        const expected = (await appKeys("bob", "notes", roots)).enc;
        const sealed = await sealFor("bob", "notes", roots, "hello");
        expect((await decap("bob", "notes", sealed.eph, NOTE, { expected })).length).toBe(32);
        browser().use();
        await open(passkey(0x2b, "bob"), "bob"); // a second passkey, on a device that only ever saw that one
        await expect(decap("bob", "notes", sealed.eph, NOTE, { expected })).rejects.toMatchObject({ code: "expected-public-key-mismatch" });
        const sig = (await appKeys("bob", "notes", roots)).sig;
        await expect(ks({ op: "ks/app-sign", account: "bob", app: "notes", expected: sig, items: [{ digest: "11".repeat(32), context: NOTE }] })).rejects.toMatchObject({ code: "expected-public-key-mismatch" });
    });
    it("bounds: 1 to 256 items, a context of at most 256 bytes, a one-time key that is a point of the curve", async () => {
        browser().use();
        await open(passkey(0x2a, "bob"), "bob");
        const eph = hex(secp256k1.getPublicKey(randomBytes(32), true));
        const ask = (items: unknown) => ks({ op: "ks/app-decap", account: "bob", app: "notes", items });
        await expect(ask([])).rejects.toMatchObject({ code: "invalid-input" });
        await expect(ask(Array(257).fill({ eph, context: NOTE }))).rejects.toMatchObject({ code: "invalid-input" });
        expect(((await ask(Array(256).fill({ eph, context: NOTE }))) as { secrets: string[] }).secrets.length).toBe(256);
        await expect(ask([{ eph, context: "00".repeat(257) }])).rejects.toMatchObject({ code: "invalid-input" });
        expect(((await ask([{ eph, context: "00".repeat(256) }])) as { secrets: string[] }).secrets.length).toBe(1);
        await expect(ask([{ eph: "02" + "00".repeat(31) + "05", context: NOTE }])).rejects.toMatchObject({ code: "invalid-input" });
        await expect(ask([{ eph: eph.slice(2), context: NOTE }])).rejects.toMatchObject({ code: "invalid-input" });
        await expect(ask([{ eph }])).rejects.toMatchObject({ code: "invalid-input" });
        await expect(ks({ op: "ks/app-decap", account: "bob", app: "vault", items: [{ eph, context: NOTE }] })).rejects.toMatchObject({ code: "invalid-input" });
        await expect(ks({ op: "ks/app-sign", account: "bob", app: "notes", items: [{ digest: "11".repeat(31), context: NOTE }] })).rejects.toMatchObject({ code: "invalid-input" });
    });
});

describe("a signature under the account's key in an app", () => {
    it("verifies under the key anybody derives for that app and label; not for another app, label or account", async () => {
        browser().use();
        await open(passkey(0x2a, "bob"), "bob");
        const roots = await rootsOf("bob");
        const digest = sha256(utf8ToBytes("a message"));
        const sign = async (app: string, context = NOTE) => hexToBytes((await ks<{ signatures: string[] }>({ op: "ks/app-sign", account: "bob", app, items: [{ digest: hex(digest), context }] })).signatures[0]);
        const signature = await sign("notes");
        const key = hexToBytes((await appKeys("bob", "notes", roots)).sig);
        expect(signature.length).toBe(64);
        expect(verifyFor(key, scope("bob", "notes"), utf8ToBytes("note/1"), digest, signature)).toBe(true);
        expect(verifyFor(key, scope("bob", "notes"), utf8ToBytes("note/2"), digest, signature)).toBe(false);
        expect(verifyFor(key, scope("bob", "notes"), utf8ToBytes("note/1"), digest, await sign("notes", label("note/2")))).toBe(false);
        // What app Y has the vault sign is not a signature in app X, under X's key or Y's.
        const other = await sign("notes2");
        expect(verifyFor(key, scope("bob", "notes"), utf8ToBytes("note/1"), digest, other)).toBe(false);
        expect(verifyFor(hexToBytes((await appKeys("bob", "notes2", roots)).sig), scope("bob", "notes"), utf8ToBytes("note/1"), digest, other)).toBe(false);
        // Never a signature of the bare digest (nothing an app has signed here is a transaction's signature).
        expect(secp256k1.verify(signature, digest, key)).toBe(false);
    });
});

describe("ks/app-secret: the account's own secret in an app", () => {
    const STORE = label("store/1");
    const secretOf = async (account: string, app: string, context = STORE, more: Record<string, unknown> = {}) => (await ks<{ secret: string }>({ op: "ks/app-secret", account, app, context, ...more })).secret;

    it("is the same on two devices that never saw the account, with the same passkey, and is what key-roots.ts makes from the root; another for every app and context", async () => {
        const [first, second] = [browser(), browser()];
        const k = passkey(0x2a, "bob");
        first.use();
        await open(k, "bob");
        const secret = await secretOf("bob", "chat");
        expect(secret).toMatch(/^[0-9a-f]{64}$/);
        expect(secret).toBe(hex(appSecret(rootPrivate(k.p, CHAIN, "bob", "enc"), scope("bob", "chat"), utf8ToBytes("store/1"))));
        expect(await secretOf("bob", "chat", label("store/2"))).not.toBe(secret);
        expect(await secretOf("bob", "mail")).not.toBe(secret);
        second.use();
        await open(k, "bob");
        expect(await secretOf("bob", "chat")).toBe(secret);
        // Another passkey of the same account, and another account: another.
        browser().use();
        await open(passkey(0x2b, "bob"), "bob");
        expect(await secretOf("bob", "chat")).not.toBe(secret);
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        expect(await secretOf("alice", "chat")).not.toBe(secret);
    });
    it("IS NEVER WHAT `ks/app-decap` ANSWERS for that app, whatever one-time key and context are asked, and is no key", async () => {
        browser().use();
        const k = passkey(0x2a, "bob");
        await open(k, "bob");
        const roots = await rootsOf("bob");
        const secret = await secretOf("bob", "chat");
        const enc = rootPrivate(k.p, CHAIN, "bob", "enc");
        const sig = rootPrivate(k.p, CHAIN, "bob", "sig");
        for (const key of [k.p, k.root, k.key, enc.key, enc.chainCode, sig.key, appPrivate(enc, appNumber("chat")), appPrivate(sig, appNumber("chat"))]) expect(secret).not.toBe(hex(key));
        const own = (await appKeys("bob", "chat", roots)).enc;
        const u64 = (v: bigint) => {
            const b = new Uint8Array(8);
            new DataView(b.buffer).setBigUint64(0, v, true);
            return b;
        };
        const imitation = hex(Uint8Array.from([...utf8ToBytes("psibase/vault/app-secret/v1"), ...u64(accountNumber("bob")), ...u64(appNumber("chat")), 7, 0, ...utf8ToBytes("store/1")]));
        const points = [own, roots.enc.slice(0, 66), hex(secp256k1.ProjectivePoint.BASE.toRawBytes(true)), hex(secp256k1.getPublicKey(randomBytes(32), true))];
        const items = points.flatMap((eph) => [STORE, imitation].map((context) => ({ eph, context })));
        const opened = (await ks<{ secrets: string[] }>({ op: "ks/app-decap", account: "bob", app: "chat", items })).secrets;
        expect(opened.length).toBe(8);
        expect(opened).not.toContain(secret);
        const signed = (await ks<{ signatures: string[] }>({ op: "ks/app-sign", account: "bob", app: "chat", items: [{ digest: secret, context: STORE }] })).signatures[0];
        expect(signed).not.toContain(secret);
    });
    it("a device whose passkey is not the one the roots were made with says so; a locked vault says so; bounds", async () => {
        browser().use();
        await open(passkey(0x2a, "bob"), "bob");
        const roots = await rootsOf("bob");
        const expected = (await appKeys("bob", "chat", roots)).enc;
        expect(await secretOf("bob", "chat", STORE, { expected })).toMatch(/^[0-9a-f]{64}$/);
        // (The key of another app as the one expected: not this app's.)
        await expect(secretOf("bob", "mail", STORE, { expected })).rejects.toMatchObject({ code: "expected-public-key-mismatch" });
        await expect(secretOf("bob", "chat", "")).rejects.toMatchObject({ code: "invalid-input" });
        await expect(secretOf("bob", "chat", "00".repeat(257))).rejects.toMatchObject({ code: "invalid-input" });
        expect(await secretOf("bob", "chat", "00".repeat(256))).toMatch(/^[0-9a-f]{64}$/);
        await expect(ks({ op: "ks/app-secret", account: "bob", app: "chat" })).rejects.toMatchObject({ code: "invalid-input" });
        await expect(secretOf("bob", "vault")).rejects.toMatchObject({ code: "invalid-input" });
        await expect(secretOf("bob", "chat", STORE, { expected: expected.slice(2) })).rejects.toMatchObject({ code: "invalid-input" });
        browser().use();
        await open(passkey(0x2b, "bob"), "bob");
        await expect(secretOf("bob", "chat", STORE, { expected })).rejects.toMatchObject({ code: "expected-public-key-mismatch" });
        browser().use();
        await expect(secretOf("bob", "chat")).rejects.toMatchObject({ code: "locked" });
    });
});

describe("who may ask", () => {
    it("only Supervisor's host: an app's plugin (any other service) is refused each of the four, whatever it names", async () => {
        browser().use();
        await open(passkey(0x2a, "bob"), "bob");
        const roots = await rootsOf("bob");
        const eph = hex(secp256k1.getPublicKey(randomBytes(32), true));
        const all = [
            { op: "ks/roots", account: "bob" },
            { op: "ks/app-public", account: "bob", app: "notes", roots },
            { op: "ks/app-decap", account: "bob", app: "notes", items: [{ eph, context: NOTE }] },
            { op: "ks/app-sign", account: "bob", app: "notes", items: [{ digest: "11".repeat(32), context: NOTE }] },
            { op: "ks/app-secret", account: "bob", app: "notes", context: NOTE },
        ];
        for (const request of all) for (const as of ["notes", "notes2", "home", "supervisor"]) await expect(ks(request, as, "bob")).rejects.toThrow(/not a request an app can make/);
    });
});

describe("NEVER A PRIVATE KEY", () => {
    it("nothing any of the operations answers holds a root's private key, a chain code's private use, an app's private key, P or V", async () => {
        browser().use();
        const k = passkey(0x2a, "bob");
        await open(k, "bob");
        const enc = rootPrivate(k.p, CHAIN, "bob", "enc");
        const sig = rootPrivate(k.p, CHAIN, "bob", "sig");
        const secrets = [k.p, k.root, k.key, enc.key, sig.key];
        for (const app of ["notes", "notes2", "home", "chat"]) secrets.push(appPrivate(enc, appNumber(app)), appPrivate(sig, appNumber(app)));
        const roots = await rootsOf("bob");
        const sealed = await sealFor("bob", "notes", roots, "hello");
        const answers: unknown[] = [roots];
        for (const app of ["notes", "notes2", "home", "chat"]) {
            answers.push(await appKeys("bob", app, roots));
            answers.push(await ks({ op: "ks/app-decap", account: "bob", app, items: [{ eph: sealed.eph, context: NOTE }, { eph: sealed.eph, context: "" }] }));
            answers.push(await ks({ op: "ks/app-sign", account: "bob", app, items: [{ digest: "11".repeat(32), context: NOTE }] }));
            answers.push(await ks({ op: "ks/app-secret", account: "bob", app, context: NOTE }));
        }
        const said = JSON.stringify(answers);
        for (const secret of secrets) expect(said).not.toContain(hex(secret));
        // And each answer is exactly its public fields: two roots, two keys, secrets of boxes, signatures.
        expect(answers.map((a) => Object.keys(a as object).sort().join(","))).toEqual(["enc,sig", ...Array(4).fill(["enc,sig", "secrets", "signatures", "secret"]).flat()]);
        // A box's secret is a KDF's output: not the app's key, and not the shared point's x.
        const z = secp256k1.getSharedSecret(appPrivate(enc, appNumber("notes")), hexToBytes(sealed.eph), true).slice(1);
        expect(said).not.toContain(hex(z));
    });
    it("no operation of the key store names a private key of a root or an app in what it returns (the operations are these five)", async () => {
        const source = readFileSync(new URL("./keystore.ts", import.meta.url), "utf8");
        const cases = [...source.matchAll(/case "(ks\/[a-z-]+)"/g)].map((m) => m[1]).filter((op) => /root|app-/.test(op));
        expect(cases.sort()).toEqual(["ks/app-decap", "ks/app-public", "ks/app-secret", "ks/app-sign", "ks/roots"]);
        // The functions that make private keys are used in session.ts (none of them is exported from it), and in the
        // ONE place a root is written out: the record that signs a terminal in (cli-login/terminal-roots.ts), sealed
        // to that terminal's one-time key after the passkey's prompt. No key-store operation reaches that file.
        const all = readdirSync(new URL("./", import.meta.url), { recursive: true }) as string[];
        const users = all.filter((f) => f.endsWith(".ts") && !f.endsWith(".test.ts") && f !== "key-roots.ts").filter((f) => /\b(rootPrivate|appPrivate|ckdPriv)\b/.test(readFileSync(new URL(`./${f}`, import.meta.url), "utf8")));
        expect(users.sort()).toEqual(["cli-login/terminal-roots.ts", "session.ts"]);
        for (const file of ["keystore.ts", "core.ts", "session.ts"]) expect(readFileSync(new URL(`./${file}`, import.meta.url), "utf8")).not.toMatch(/terminal-roots|rootsForTerminal/);
        const exported = Object.keys(session);
        for (const name of ["rootPrivate", "appPrivate", "withRoot", "withAppKey"]) expect(exported).not.toContain(name);
    });
    it("NO GRANT CARRIES ONE: a grant is version 1, with the fields it had, and none of them is a root or an app's key", async () => {
        browser().use();
        const k = passkey(0x2a, "bob");
        await open(k, "bob");
        expect(GRANT_VERSION).toBe(1);
        const v = (await store.recall(`${hex(CHAIN)}:bob`))!;
        const scopeOf = { chainId: CHAIN, account: "bob" };
        // The grant of bob's keys for `notes`, with the fields make-grant.ts fills (a signing key of the account's own).
        const grant = encodeGrant({
            chainId: CHAIN,
            account: "bob",
            app: "notes",
            epoch: 0,
            time: 1,
            partitionSecret: new Uint8Array(32).fill(1),
            signingKey: { curve: "k1", secret: new Uint8Array(32).fill(2) },
            serviceSecret: serviceSecret(v, scopeOf, "notes"),
            settingsKey: (await session.settingsKeyOf("bob", "notes", v))!,
            imported: {},
            erasable: {},
        });
        // Its length is its version's fields and nothing more: there is no room in it for another key.
        expect(grant.length).toBe(1 + 32 + (1 + 3) + (1 + 5) + 4 + 8 + 32 + 1 + 32 + 32 + 32 + 2 + 2);
        const enc = rootPrivate(k.p, CHAIN, "bob", "enc");
        const sig = rootPrivate(k.p, CHAIN, "bob", "sig");
        for (const secret of [enc.key, sig.key, enc.chainCode, sig.chainCode, appPrivate(enc, appNumber("notes")), appPrivate(sig, appNumber("notes")), k.p]) expect(hex(grant)).not.toContain(hex(secret));
        // And the two functions that make a grant do not reach for the roots.
        for (const file of ["./enter/make-grant.ts", "./enter/grant.ts", "./enter/kept.ts"]) expect(readFileSync(new URL(file, import.meta.url), "utf8")).not.toMatch(/key-roots|rootsOf|appDecap|appSign/);
    });
});

describe("WHERE THE BROWSER KEEPS THE VAULT'S STORAGE APART UNDER EACH SITE (a frame that is not on the vault's own storage)", () => {
    /** The frame's own storage under some top-level page: empty but for the grant the vault's page placed there. */
    const partition = async (grantFor: string) => {
        const k = passkey(0x2a, "bob");
        browser().use();
        await load(false);
        const { keepGrant } = await import("./enter/kept");
        const scopeOf = { chainId: CHAIN, account: "bob" };
        await keepGrant({
            chainId: CHAIN,
            account: "bob",
            app: grantFor,
            epoch: 0,
            time: 1,
            partitionSecret: new Uint8Array(32).fill(1),
            signingKey: { curve: "k1", secret: randomBytes(32) },
            serviceSecret: serviceSecret(k.p, scopeOf, grantFor),
            settingsKey: (await import("./derive")).settingsKey(serviceSecret(k.p, scopeOf, grantFor), scopeOf, grantFor),
            imported: {},
            erasable: {},
        });
        return k;
    };
    const asked = (request: Record<string, unknown>) => answer("host", "host", request as never, { bob: 0 });

    it("AS IT IS TODAY for an app's sealed data: the frame serves the ONE app its grant is for, so under the dock (whose grant is `home`'s) another app's data is not sealed or opened", async () => {
        await partition("home");
        const sealed = (await asked({ op: "ks/seal", account: "bob", app: "home", name: "preferences", data: label("dark") })) as { sealed: string };
        expect(sealed.sealed.length).toBeGreaterThan(0);
        await expect(asked({ op: "ks/seal", account: "bob", app: "notes", name: "settings", data: label("x") })).rejects.toMatchObject({ code: "no-key", detail: { partition: true } });
    });
    it("the key roots are not there, whatever grant is: `ks/roots`, `ks/app-decap` and `ks/app-sign` answer `not-here`, for the grant's own app too", async () => {
        for (const grantFor of ["home", "notes"]) {
            await partition(grantFor);
            const eph = hex(secp256k1.getPublicKey(randomBytes(32), true));
            await expect(asked({ op: "ks/roots", account: "bob" })).rejects.toMatchObject({ code: "not-here", detail: { partition: true } });
            await expect(asked({ op: "ks/app-decap", account: "bob", app: "notes", items: [{ eph, context: NOTE }] })).rejects.toMatchObject({ code: "not-here", detail: { partition: true } });
            await expect(asked({ op: "ks/app-sign", account: "bob", app: "notes", items: [{ digest: "11".repeat(32), context: NOTE }] })).rejects.toMatchObject({ code: "not-here", detail: { partition: true } });
            await expect(asked({ op: "ks/app-secret", account: "bob", app: "notes", context: NOTE })).rejects.toMatchObject({ code: "not-here", detail: { partition: true } });
        }
    });
    it("what needs no secret works there: a peer's key in an app from the directory's roots (so a note can be SEALED from such a page)", async () => {
        const k = await partition("notes");
        const enc = rootPrivate(k.p, CHAIN, "bob", "enc");
        const sig = rootPrivate(k.p, CHAIN, "bob", "sig");
        const roots = { enc: hex(Uint8Array.from([...publicOf(enc).key, ...enc.chainCode])), sig: hex(Uint8Array.from([...publicOf(sig).key, ...sig.chainCode])) };
        const keys = (await asked({ op: "ks/app-public", account: "bob", app: "notes", roots })) as Roots;
        expect(keys.enc).toBe(hex(secp256k1.getPublicKey(appPrivate(enc, appNumber("notes")), true)));
    });
});
