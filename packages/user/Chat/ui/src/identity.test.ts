// The steps from "started" to "has the account's keys" (./identity.ts
// `bootstrap`), over a plugin and a seed store that only say what a test
// told them to: the paths a page test cannot reach by itself.
import { describe, expect, it } from "vitest";

import { type Memo, type SeedRead, type SeedStore, SeedNotSaved, bootstrap, publishThisDevice, vaultSeedStore } from "@/identity";
import type { ChatPlugin, Status } from "@/plugin";
import { FakePlugin } from "@/test/fake-plugin";

const SEED_A = "aa".repeat(32);
const SEED_B = "bb".repeat(32);
const random = () => new Uint8Array(32).fill(0xaa);

/** A plugin of four calls: the chain has the keys of `chain` (null: none). */
const pluginOf = (chain: string | null, more: { user?: string; held?: string | null; publishes?: boolean } = {}) => {
    const state = { held: more.held ?? null, chain, version: chain ? 1 : 0, calls: [] as string[] };
    const call = async (method: string, args: { seed?: string }) => {
        state.calls.push(method);
        if (method === "make_seed_needed") return state.chain === null;
        if (method === "unlock") state.held = args.seed!;
        if (method === "publish_keys" && more.publishes !== false) {
            state.chain = state.held;
            state.version++;
        }
        if (method !== "status" && method !== "unlock" && method !== "publish_keys") return null;
        const published = state.held !== null && state.held === state.chain;
        return { user: more.user ?? "alice", unlocked: state.held !== null, published, mismatch: state.held !== null && state.chain !== null && !published, key_version: state.version, device: "", introducer: "none", pending: 0 } satisfies Status;
    };
    return { plugin: { call } as unknown as Pick<ChatPlugin, "call">, state };
};

/** A store that answers each read with the next of `reads` (the last one again after that); `save`: what a save does, and the seed it answers with where that is not the one handed in. */
const storeOf = (reads: SeedRead[], save: (seed: string) => string | void = () => undefined) => {
    const log: string[] = [];
    const store: SeedStore = {
        read: async () => (log.push("read"), reads.length > 1 ? reads.shift()! : reads[0]),
        save: async (seed) => (log.push(`save ${seed}`), save(seed) ?? seed),
    };
    return { store, log };
};

describe("bootstrap", () => {
    it("makes a seed where there is none, once the person pressed: saved, unlocked, published, in that order", async () => {
        const { plugin, state } = pluginOf(null);
        const { store, log } = storeOf([{ kind: "none" }]);
        const memo: Memo = { setup: true };
        expect(await bootstrap(plugin, store, memo, random)).toEqual({ kind: "ready" });
        expect(log).toEqual(["read", `save ${SEED_A}`]);
        expect(state.calls).toEqual(["status", "make_seed_needed", "unlock", "publish_keys"]);
        expect(state.chain).toBe(SEED_A);
        // The press was for that key: it is over.
        expect(memo.setup).toBe(false);
    });

    it("makes, saves and publishes nothing before the press: it says that Chat is to be set up", async () => {
        const { plugin, state } = pluginOf(null);
        const { store, log } = storeOf([{ kind: "none" }]);
        expect(await bootstrap(plugin, store, {}, random)).toEqual({ kind: "setup" });
        expect(log).toEqual(["read"]);
        expect(state.calls).toEqual(["status", "make_seed_needed"]);
        expect(state.chain).toBeNull();
        // A seed that is in the files already is opened (nothing is signed for that), and not published.
        const kept = pluginOf(null);
        expect(await bootstrap(kept.plugin, storeOf([{ kind: "seed", seed: SEED_B }]).store, {}, random)).toEqual({ kind: "setup" });
        expect(kept.state.calls).toEqual(["status", "unlock"]);
        expect(kept.state.chain).toBeNull();
    });

    it("uses the file's seed and publishes nothing when it is the chain's", async () => {
        const { plugin, state } = pluginOf(SEED_B);
        const { store, log } = storeOf([{ kind: "seed", seed: SEED_B }]);
        expect(await bootstrap(plugin, store, {}, random)).toEqual({ kind: "ready" });
        expect(log).toEqual(["read"]);
        expect(state.calls).toEqual(["status", "unlock"]);
    });

    it("is signed out without asking for anything else", async () => {
        const { plugin, state } = pluginOf(null, { user: "" });
        const { store, log } = storeOf([{ kind: "none" }]);
        expect(await bootstrap(plugin, store)).toEqual({ kind: "signed-out" });
        expect(log).toEqual([]);
        expect(state.calls).toEqual(["status"]);
    });

    it("stops at a locked vault, on reading and on saving", async () => {
        const reading = pluginOf(SEED_B);
        expect(await bootstrap(reading.plugin, storeOf([{ kind: "locked" }]).store)).toEqual({ kind: "locked" });
        expect(reading.state.calls).toEqual(["status"]);
        const saving = pluginOf(null);
        const { store } = storeOf([{ kind: "none" }], () => {
            throw new SeedNotSaved("locked", true);
        });
        expect(await bootstrap(saving.plugin, store, { setup: true }, random)).toEqual({ kind: "locked" });
        expect(saving.state.calls).toEqual(["status", "make_seed_needed"]);
    });

    it("makes no seed over a file it could not read", async () => {
        const { plugin, state } = pluginOf(SEED_B);
        const { store, log } = storeOf([{ kind: "unreadable", text: "the node did not answer" }]);
        expect(await bootstrap(plugin, store, {}, random)).toEqual({ kind: "error", text: "Your chat key could not be read from your files: the node did not answer" });
        expect(log).toEqual(["read"]);
        expect(state.calls).toEqual(["status"]);
    });

    it("hands on Files' question when the file may not be written yet, and gives the plugin no seed", async () => {
        const { plugin, state } = pluginOf(null);
        const { store } = storeOf([{ kind: "none" }], () => {
            throw new SeedNotSaved("needs-user", false, { sentence: "Let Chat keep up to 64 KB in your files?", hop: "h1" });
        });
        expect(await bootstrap(plugin, store, { setup: true }, random)).toEqual({ kind: "grant", grant: { sentence: "Let Chat keep up to 64 KB in your files?", hop: "h1" } });
        expect(state.calls).toEqual(["status", "make_seed_needed"]);
    });

    it("reads the file again once when the chain has other keys, and takes the seed that won", async () => {
        // This device holds A (it made it a moment ago); the other device's B landed on the chain and in the file.
        const { plugin, state } = pluginOf(SEED_B, { held: SEED_A });
        const { store, log } = storeOf([{ kind: "seed", seed: SEED_B }]);
        expect(await bootstrap(plugin, store, { handed: SEED_A }, random)).toEqual({ kind: "ready" });
        expect(log).toEqual(["read"]);
        expect(state.calls).toEqual(["status", "unlock"]);
        expect(state.held).toBe(SEED_B);
    });

    it("makes no seed when the chain has keys and the files have none: the seed is elsewhere, or lost", async () => {
        const { plugin, state } = pluginOf(SEED_B);
        const { store, log } = storeOf([{ kind: "none" }]);
        expect(await bootstrap(plugin, store, {}, random)).toEqual({ kind: "mismatch", lost: true });
        expect(log).toEqual(["read"]);
        expect(state.calls).toEqual(["status", "make_seed_needed"]);
        // The one press: a seed is made and saved, then published over the other keys.
        expect(await publishThisDevice(plugin, store, {}, random)).toEqual({ kind: "ready" });
        expect(log).toEqual(["read", `save ${SEED_A}`]);
        expect(state.calls).toEqual(["status", "make_seed_needed", "status", "unlock", "publish_keys"]);
        expect(state.chain).toBe(SEED_A);
    });

    it("says mismatch and publishes nothing when the file's seed is still not the chain's; asked again, it reads nothing more", async () => {
        const { plugin, state } = pluginOf(SEED_B);
        const { store, log } = storeOf([{ kind: "seed", seed: SEED_A }]);
        const memo: Memo = {};
        expect(await bootstrap(plugin, store, memo, random)).toEqual({ kind: "mismatch", lost: false });
        expect(log).toEqual(["read", "read"]);
        expect(state.calls).toEqual(["status", "unlock"]);
        // (The plugin said its status changed when it was unlocked: the page asks again.)
        expect(await bootstrap(plugin, store, memo, random)).toEqual({ kind: "mismatch", lost: false });
        expect(log).toEqual(["read", "read"]);
        expect(state.calls).toEqual(["status", "unlock", "status"]);
        expect(state.chain).toBe(SEED_B);
        // The one press: nothing is made, this device's key is published.
        expect(await publishThisDevice(plugin, store, memo, random)).toEqual({ kind: "ready" });
        expect(log).toEqual(["read", "read"]);
        expect(state.chain).toBe(SEED_A);
    });

    it("stays on the mismatch screen when the one press did not publish", async () => {
        const { plugin } = pluginOf(SEED_B, { held: SEED_A, publishes: false });
        expect(await publishThisDevice(plugin, storeOf([{ kind: "seed", seed: SEED_A }]).store)).toEqual({ kind: "mismatch", lost: false });
    });

    it("a seed that is in the file by the time the new one is to be saved is the one used: handed to the plugin, and the one made here is dropped", async () => {
        // Another device of the account saved B between this page's read and its save: the store answers the save with B.
        const { plugin, state } = pluginOf(null);
        const { store, log } = storeOf([{ kind: "none" }], () => SEED_B);
        const memo: Memo = { setup: true };
        expect(await bootstrap(plugin, store, memo, random)).toEqual({ kind: "ready" });
        expect(log).toEqual(["read", `save ${SEED_A}`]);
        expect(state.calls).toEqual(["status", "make_seed_needed", "unlock", "publish_keys"]);
        expect([state.held, state.chain, memo.handed]).toEqual([SEED_B, SEED_B, SEED_B]);
        // The one press of the screen that says the key is not in the files: the same.
        const lost = pluginOf(SEED_B);
        expect(await publishThisDevice(lost.plugin, storeOf([{ kind: "none" }], () => SEED_B).store, {}, random)).toEqual({ kind: "ready" });
        expect([lost.state.held, lost.state.chain]).toEqual([SEED_B, SEED_B]);
    });

    it("says what went wrong when the plugin refuses", async () => {
        const plugin = { call: async () => Promise.reject(new Error("the plugin stopped")) } as unknown as Pick<ChatPlugin, "call">;
        expect(await bootstrap(plugin, storeOf([{ kind: "none" }]).store)).toEqual({ kind: "error", text: "the plugin stopped" });
    });
});

describe("the seed's file (the vault's two calls and the plugin's two)", () => {
    const vaultOf = () => ({
        locked: false,
        async seal(name: string, bytes: Uint8Array, account: string) {
            if (this.locked) throw Object.assign(new Error("locked"), { code: "locked" });
            return new TextEncoder().encode(`${name}/${account}:${new TextDecoder().decode(bytes)}`);
        },
        async unseal(name: string, sealed: Uint8Array, account: string) {
            if (this.locked) throw Object.assign(new Error("locked"), { code: "locked" });
            const text = new TextDecoder().decode(sealed);
            if (!text.startsWith(`${name}/${account}:`)) throw Object.assign(new Error("not sealed for this app, account and name"), { code: "refused" });
            return new TextEncoder().encode(text.slice(`${name}/${account}:`.length));
        },
    });
    /** The file as the plugin holds it (hex), as text; and a text put there as the played vault seals it for alice. */
    const kept = (plugin: FakePlugin) => (plugin.file === null ? null : new TextDecoder().decode(Uint8Array.from(plugin.file.match(/../g)!, (h) => parseInt(h, 16))));
    const put = (plugin: FakePlugin, text: string) => void (plugin.file = Array.from(new TextEncoder().encode(`identity/alice:${text}`), (b) => b.toString(16).padStart(2, "0")).join(""));
    /** The calls that reached the file, in order. */
    const filed = (plugin: FakePlugin) => plugin.calls.map((c) => c.method).filter((m) => m.startsWith("settings_"));
    /** The device's clock, held still. */
    const NOW = 1_800_000_000_000;
    const now = () => NOW;

    it("has no seed before one is saved, and the saved one on every later read, sealed as `identity` of the account", async () => {
        const plugin = new FakePlugin("alice");
        const vault = vaultOf();
        const store = vaultSeedStore(plugin, vault, "alice");
        expect(await store.read()).toEqual({ kind: "none" });
        const before = Date.now();
        expect(await store.save(SEED_A)).toBe(SEED_A);
        expect(plugin.made("settings_write")).toHaveLength(1);
        const stored = kept(plugin)!;
        expect(stored.startsWith("identity/alice:")).toBe(true);
        const document_ = JSON.parse(stored.slice("identity/alice:".length));
        expect(document_.values).toEqual({ seed: SEED_A });
        // (Written at this device's time.)
        expect(document_.at).toBeGreaterThanOrEqual(before);
        expect(document_.at).toBeLessThanOrEqual(Date.now());
        // Another page of the account (another device): a store of its own, the same file.
        expect(await vaultSeedStore(plugin, vault, "alice").read()).toEqual({ kind: "seed", seed: SEED_A });
        expect(await store.read()).toEqual({ kind: "seed", seed: SEED_A });
    });

    it("THE FILE'S BYTES ARE WHAT THEY ALWAYS WERE: one line of text, `v`, when it was written, and the seed under `values`", async () => {
        const plugin = new FakePlugin("alice");
        await vaultSeedStore(plugin, vaultOf(), "alice", now).save(SEED_A);
        expect(kept(plugin)).toBe(`identity/alice:{"v":1,"at":1800000000000,"values":{"seed":"${SEED_A}"}}`);
    });

    it("over a file that holds no seed: written later than that file whatever this device's clock says, and what else the file held stays where it was", async () => {
        const plugin = new FakePlugin("alice");
        const store = vaultSeedStore(plugin, vaultOf(), "alice", now);
        put(plugin, JSON.stringify({ v: 1, at: NOW + 7, values: { seed: "xyz", other: 1 } }));
        expect(await store.save(SEED_A)).toBe(SEED_A);
        expect(kept(plugin)).toBe(`identity/alice:{"v":1,"at":1800000000008,"values":{"seed":"${SEED_A}","other":1}}`);
        // An older file: the device's own time.
        put(plugin, JSON.stringify({ v: 1, at: 9, values: { other: "x", seed: "" } }));
        expect(await store.save(SEED_A)).toBe(SEED_A);
        expect(kept(plugin)).toBe(`identity/alice:{"v":1,"at":1800000000000,"values":{"other":"x","seed":"${SEED_A}"}}`);
    });

    it("A SEED THAT IS THERE IS NEVER WRITTEN OVER: the save writes nothing and answers with the seed that is there", async () => {
        const plugin = new FakePlugin("alice");
        const vault = vaultOf();
        const store = vaultSeedStore(plugin, vault, "alice", now);
        expect(await store.save(SEED_A)).toBe(SEED_A);
        const file = plugin.file;
        // The store that wrote it, handed another:
        expect(await store.save(SEED_B)).toBe(SEED_A);
        // Another device's, later, which read it; and one that never read:
        const other = vaultSeedStore(plugin, vault, "alice", () => NOW + 60_000);
        expect(await other.read()).toEqual({ kind: "seed", seed: SEED_A });
        expect(await other.save(SEED_B)).toBe(SEED_A);
        expect(await vaultSeedStore(plugin, vault, "alice", () => NOW + 120_000).save(SEED_B)).toBe(SEED_A);
        // The same seed again is not written again: the file is as it was first written.
        await other.save(SEED_A);
        expect(plugin.file).toBe(file);
    });

    it("EACH SAVE BEGINS WITH THE FILE AS IT IS THEN: a seed another device wrote after this page read is found, and taken", async () => {
        const plugin = new FakePlugin("alice");
        const vault = vaultOf();
        const store = vaultSeedStore(plugin, vault, "alice", now);
        expect(await store.read()).toEqual({ kind: "none" });
        // (Another device of the account, meanwhile.)
        put(plugin, JSON.stringify({ v: 1, at: NOW - 5, values: { seed: SEED_B } }));
        expect(await store.save(SEED_A)).toBe(SEED_B);
        expect(filed(plugin)).toEqual(["settings_read", "settings_read"]);
        // Where there is none, the file is read and then written: once each.
        const fresh = new FakePlugin("alice");
        expect(await vaultSeedStore(fresh, vault, "alice", now).save(SEED_A)).toBe(SEED_A);
        expect(filed(fresh)).toEqual(["settings_read", "settings_write"]);
    });

    it("tells a locked vault from a file that cannot be read, and a refused write from a locked one", async () => {
        const plugin = new FakePlugin("alice");
        const vault = vaultOf();
        await vaultSeedStore(plugin, vault, "alice").save(SEED_A);
        vault.locked = true;
        expect(await vaultSeedStore(plugin, vault, "alice").read()).toEqual({ kind: "locked" });
        await expect(vaultSeedStore(plugin, vault, "alice").save(SEED_B)).rejects.toMatchObject({ name: "SeedNotSaved", locked: true });
        vault.locked = false;
        // A file sealed for somebody else: not opened, not taken for "no file", and nothing is written over it.
        expect(await vaultSeedStore(plugin, vault, "bob").read()).toEqual({ kind: "unreadable", text: "not sealed for this app, account and name" });
        await expect(vaultSeedStore(plugin, vault, "bob").save(SEED_B)).rejects.toMatchObject({ name: "SeedNotSaved", message: "not sealed for this app, account and name" });
        expect(plugin.made("settings_write")).toHaveLength(1);
        // No file, and the vault locked: nothing can be sealed.
        plugin.file = null;
        vault.locked = true;
        await expect(vaultSeedStore(plugin, vault, "alice").save(SEED_B)).rejects.toMatchObject({ name: "SeedNotSaved", locked: true });
        vault.locked = false;
        // Files asks the person first: the sentence and what the button hands back.
        const call = plugin.call.bind(plugin);
        plugin.call = ((method: string, args: never) =>
            method === "settings_write"
                ? Promise.reject(Object.assign(new Error("needs-user: ipfs 7: Let Chat keep up to 64 KB in your files?"), { needs: { app: "ipfs", hop: "h7" } }))
                : call(method as "status", args)) as typeof plugin.call;
        await expect(vaultSeedStore(plugin, vault, "alice").save(SEED_B)).rejects.toMatchObject({ locked: false, grant: { sentence: "Let Chat keep up to 64 KB in your files?", hop: "h7" } });
        // IN THE DOCK the dock showed Files' question and the person put it off: the same refusal, with no hop
        // (seen on the scratch chain). It is the same screen, not "Chat could not start".
        plugin.call = ((method: string, args: never) =>
            method === "settings_write"
                ? Promise.reject(new Error("needs-user: ipfs grant-chat: whether chat may keep files for you is yours to decide, in Files"))
                : call(method as "status", args)) as typeof plugin.call;
        const store = vaultSeedStore(plugin, vault, "alice");
        await expect(store.save(SEED_B)).rejects.toMatchObject({ locked: false, grant: { sentence: "whether chat may keep files for you is yours to decide, in Files", hop: "" } });
        plugin.chainSeed = null;
        plugin.keyVersion = 0;
        expect(await bootstrap(plugin, store, { setup: true }, () => new Uint8Array(32).fill(7))).toEqual({ kind: "grant", grant: { sentence: "whether chat may keep files for you is yours to decide, in Files", hop: "" } });
        // Any other failure of the write is still said as it is.
        plugin.call = ((method: string, args: never) => (method === "settings_write" ? Promise.reject(new Error("no fuel")) : call(method as "status", args))) as typeof plugin.call;
        await expect(vaultSeedStore(plugin, vault, "alice").save(SEED_B)).rejects.toMatchObject({ locked: false, grant: undefined });
        // After a write that was refused the next one is made afresh, by the same store.
        plugin.call = call as typeof plugin.call;
        expect(await store.save(SEED_B)).toBe(SEED_B);
        expect(await vaultSeedStore(plugin, vault, "alice").read()).toEqual({ kind: "seed", seed: SEED_B });
    });

    it("never takes something that is not 32 bytes of hex for a seed; and what is not the file's form is neither read as no file nor written over", async () => {
        const plugin = new FakePlugin("alice");
        const vault = vaultOf();
        put(plugin, JSON.stringify({ v: 1, at: 5, values: { seed: "xyz" } }));
        expect(await vaultSeedStore(plugin, vault, "alice").read()).toEqual({ kind: "none" });
        for (const text of ["not a document", "null", JSON.stringify({ v: 2, at: 5, values: { seed: SEED_A } }), JSON.stringify({ v: 1, at: "5", values: { seed: SEED_A } }), JSON.stringify({ v: 1, at: 5, values: [SEED_A] }), JSON.stringify({ v: 1, at: 5 })]) {
            put(plugin, text);
            const store = vaultSeedStore(plugin, vault, "alice");
            expect(await store.read(), text).toEqual({ kind: "unreadable", text: "the file could not be read" });
            await expect(store.save(SEED_B), text).rejects.toMatchObject({ name: "SeedNotSaved", message: "the file could not be read", locked: false, grant: undefined });
        }
    });
});
