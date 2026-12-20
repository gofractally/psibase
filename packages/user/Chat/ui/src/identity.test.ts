// The steps from "started" to "has the account's keys" (./identity.ts
// `bootstrap`), over how the account stands, a plugin and a seed store that
// only say what a test told them to: the paths a page test cannot reach by
// itself. HOW THE ACCOUNT STANDS IS HANDED IN (the page's live query of it
// says it): `bootstrap` asks the plugin nothing for it, and a call of
// `status` here is a failure.
import { describe, expect, it } from "vitest";

import { type Memo, type SeedRead, type SeedStore, SeedNotSaved, bootstrap, publishThisDevice, vaultSeedStore } from "@/identity";
import type { ChatPlugin } from "@/plugin";
import type { Stand } from "@/reads";
import { FakePlugin } from "@/test/fake-plugin";

const SEED_A = "aa".repeat(32);
const SEED_B = "bb".repeat(32);
const random = () => new Uint8Array(32).fill(0xaa);

/** A plugin of three calls: the chain has the keys of `chain` (null: none). `stands`: how the account stands now, as the page's live query would say. */
const pluginOf = (chain: string | null, more: { user?: string; held?: string | null; publishes?: boolean } = {}) => {
    const state = { held: more.held ?? null, chain, version: chain ? 1 : 0, calls: [] as string[] };
    const stands = (): Stand => {
        const published = state.held !== null && state.held === state.chain;
        return { user: more.user ?? "alice", unlocked: state.held !== null, published, mismatch: state.held !== null && state.chain !== null && !published, key_version: state.version, pending: 0 };
    };
    const call = async (method: string, args: { seed?: string }) => {
        state.calls.push(method);
        if (method === "status") throw new Error("how the account stands is not asked for by a call");
        if (method === "make_seed_needed") return state.chain === null;
        if (method === "unlock") state.held = args.seed!;
        if (method === "publish_keys" && more.publishes !== false) {
            state.chain = state.held;
            state.version++;
        }
        if (method !== "unlock" && method !== "publish_keys") return null;
        return { ...stands(), device: "", introducer: "none" };
    };
    return { plugin: { call } as unknown as Pick<ChatPlugin, "call">, state, stands };
};

/** An account that is signed in and has opened nothing on this device. */
const UNOPENED: Stand = { user: "alice", unlocked: false, published: false, mismatch: false, key_version: 0, pending: 0 };

/** A store that answers each read with the next of `reads` (the last one again after that). */
const storeOf = (reads: SeedRead[], save: (seed: string) => void = () => undefined) => {
    const log: string[] = [];
    const store: SeedStore = {
        read: async () => (log.push("read"), reads.length > 1 ? reads.shift()! : reads[0]),
        save: async (seed) => (log.push(`save ${seed}`), save(seed)),
    };
    return { store, log };
};

describe("bootstrap", () => {
    it("makes a seed where there is none, once the person pressed: saved, unlocked, published, in that order", async () => {
        const { plugin, state, stands } = pluginOf(null);
        const { store, log } = storeOf([{ kind: "none" }]);
        const memo: Memo = { setup: true };
        expect(await bootstrap(plugin, stands(), store, memo, random)).toEqual({ kind: "ready" });
        expect(log).toEqual(["read", `save ${SEED_A}`]);
        expect(state.calls).toEqual(["make_seed_needed", "unlock", "publish_keys"]);
        expect(state.chain).toBe(SEED_A);
        // The press was for that key: it is over.
        expect(memo.setup).toBe(false);
    });

    it("makes, saves and publishes nothing before the press: it says that Chat is to be set up", async () => {
        const { plugin, state, stands } = pluginOf(null);
        const { store, log } = storeOf([{ kind: "none" }]);
        expect(await bootstrap(plugin, stands(), store, {}, random)).toEqual({ kind: "setup" });
        expect(log).toEqual(["read"]);
        expect(state.calls).toEqual(["make_seed_needed"]);
        expect(state.chain).toBeNull();
        // A seed that is in the files already is opened (nothing is signed for that), and not published.
        const kept = pluginOf(null);
        expect(await bootstrap(kept.plugin, kept.stands(), storeOf([{ kind: "seed", seed: SEED_B }]).store, {}, random)).toEqual({ kind: "setup" });
        expect(kept.state.calls).toEqual(["unlock"]);
        expect(kept.state.chain).toBeNull();
    });

    it("uses the file's seed and publishes nothing when it is the chain's", async () => {
        const { plugin, state, stands } = pluginOf(SEED_B);
        const { store, log } = storeOf([{ kind: "seed", seed: SEED_B }]);
        expect(await bootstrap(plugin, stands(), store, {}, random)).toEqual({ kind: "ready" });
        expect(log).toEqual(["read"]);
        expect(state.calls).toEqual(["unlock"]);
    });

    it("takes the standing it is handed: an account that stands unlocked and published is ready, and nothing is read, asked or made", async () => {
        const { plugin, state, stands } = pluginOf(SEED_B, { held: SEED_B });
        const { store, log } = storeOf([{ kind: "none" }]);
        expect(await bootstrap(plugin, stands(), store, {}, random)).toEqual({ kind: "ready" });
        expect(log).toEqual([]);
        expect(state.calls).toEqual([]);
    });

    it("is signed out without asking for anything else", async () => {
        const { plugin, state, stands } = pluginOf(null, { user: "" });
        const { store, log } = storeOf([{ kind: "none" }]);
        expect(await bootstrap(plugin, stands(), store)).toEqual({ kind: "signed-out" });
        expect(log).toEqual([]);
        expect(state.calls).toEqual([]);
    });

    it("stops at a locked vault, on reading and on saving", async () => {
        const reading = pluginOf(SEED_B);
        expect(await bootstrap(reading.plugin, reading.stands(), storeOf([{ kind: "locked" }]).store)).toEqual({ kind: "locked" });
        expect(reading.state.calls).toEqual([]);
        const saving = pluginOf(null);
        const { store } = storeOf([{ kind: "none" }], () => {
            throw new SeedNotSaved("locked", true);
        });
        expect(await bootstrap(saving.plugin, saving.stands(), store, { setup: true }, random)).toEqual({ kind: "locked" });
        expect(saving.state.calls).toEqual(["make_seed_needed"]);
    });

    it("makes no seed over a file it could not read", async () => {
        const { plugin, state, stands } = pluginOf(SEED_B);
        const { store, log } = storeOf([{ kind: "unreadable", text: "the node did not answer" }]);
        expect(await bootstrap(plugin, stands(), store, {}, random)).toEqual({ kind: "error", text: "Your chat key could not be read from your files: the node did not answer" });
        expect(log).toEqual(["read"]);
        expect(state.calls).toEqual([]);
    });

    it("hands on Files' question when the file may not be written yet, and gives the plugin no seed", async () => {
        const { plugin, state, stands } = pluginOf(null);
        const { store } = storeOf([{ kind: "none" }], () => {
            throw new SeedNotSaved("needs-user", false, { sentence: "Let Chat keep up to 64 KB in your files?", hop: "h1" });
        });
        expect(await bootstrap(plugin, stands(), store, { setup: true }, random)).toEqual({ kind: "grant", grant: { sentence: "Let Chat keep up to 64 KB in your files?", hop: "h1" } });
        expect(state.calls).toEqual(["make_seed_needed"]);
    });

    it("reads the file again once when the chain has other keys, and takes the seed that won", async () => {
        // This device holds A (it made it a moment ago); the other device's B landed on the chain and in the file.
        const { plugin, state, stands } = pluginOf(SEED_B, { held: SEED_A });
        const { store, log } = storeOf([{ kind: "seed", seed: SEED_B }]);
        expect(await bootstrap(plugin, stands(), store, { handed: SEED_A }, random)).toEqual({ kind: "ready" });
        expect(log).toEqual(["read"]);
        expect(state.calls).toEqual(["unlock"]);
        expect(state.held).toBe(SEED_B);
    });

    it("makes no seed when the chain has keys and the files have none: the seed is elsewhere, or lost", async () => {
        const { plugin, state, stands } = pluginOf(SEED_B);
        const { store, log } = storeOf([{ kind: "none" }]);
        expect(await bootstrap(plugin, stands(), store, {}, random)).toEqual({ kind: "mismatch", lost: true });
        expect(log).toEqual(["read"]);
        expect(state.calls).toEqual(["make_seed_needed"]);
        // The one press: a seed is made and saved, then published over the other keys.
        expect(await publishThisDevice(plugin, stands(), store, {}, random)).toEqual({ kind: "ready" });
        expect(log).toEqual(["read", `save ${SEED_A}`]);
        expect(state.calls).toEqual(["make_seed_needed", "unlock", "publish_keys"]);
        expect(state.chain).toBe(SEED_A);
    });

    it("says mismatch and publishes nothing when the file's seed is still not the chain's; asked again, it reads nothing more", async () => {
        const { plugin, state, stands } = pluginOf(SEED_B);
        const { store, log } = storeOf([{ kind: "seed", seed: SEED_A }]);
        const memo: Memo = {};
        expect(await bootstrap(plugin, stands(), store, memo, random)).toEqual({ kind: "mismatch", lost: false });
        expect(log).toEqual(["read", "read"]);
        expect(state.calls).toEqual(["unlock"]);
        // (The account stands otherwise now that it is unlocked: the page runs this again.)
        expect(await bootstrap(plugin, stands(), store, memo, random)).toEqual({ kind: "mismatch", lost: false });
        expect(log).toEqual(["read", "read"]);
        expect(state.calls).toEqual(["unlock"]);
        expect(state.chain).toBe(SEED_B);
        // The one press: nothing is made, this device's key is published.
        expect(await publishThisDevice(plugin, stands(), store, memo, random)).toEqual({ kind: "ready" });
        expect(log).toEqual(["read", "read"]);
        expect(state.calls).toEqual(["unlock", "publish_keys"]);
        expect(state.chain).toBe(SEED_A);
    });

    it("stays on the mismatch screen when the one press did not publish", async () => {
        const { plugin, stands } = pluginOf(SEED_B, { held: SEED_A, publishes: false });
        expect(await publishThisDevice(plugin, stands(), storeOf([{ kind: "seed", seed: SEED_A }]).store)).toEqual({ kind: "mismatch", lost: false });
    });

    it("says what went wrong when the plugin refuses", async () => {
        const plugin = { call: async () => Promise.reject(new Error("the plugin stopped")) } as unknown as Pick<ChatPlugin, "call">;
        expect(await bootstrap(plugin, UNOPENED, storeOf([{ kind: "none" }]).store)).toEqual({ kind: "error", text: "the plugin stopped" });
    });
});

describe("the seed's file (openSettings over the vault and the plugin's file)", () => {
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

    it("has no seed before one is saved, and the saved one on every later read, sealed as `identity` of the account", async () => {
        const plugin = new FakePlugin("alice");
        const vault = vaultOf();
        const store = vaultSeedStore(plugin, vault, "alice");
        expect(await store.read()).toEqual({ kind: "none" });
        await store.save(SEED_A);
        expect(plugin.made("settings_write")).toHaveLength(1);
        const stored = new TextDecoder().decode(Uint8Array.from(plugin.file!.match(/../g)!, (h) => parseInt(h, 16)));
        expect(stored.startsWith("identity/alice:")).toBe(true);
        expect(JSON.parse(stored.slice("identity/alice:".length)).values).toEqual({ seed: SEED_A });
        // Another page of the account (another device): a store of its own, the same file.
        expect(await vaultSeedStore(plugin, vault, "alice").read()).toEqual({ kind: "seed", seed: SEED_A });
        expect(await store.read()).toEqual({ kind: "seed", seed: SEED_A });
    });

    it("tells a locked vault from a file that cannot be read, and a refused write from a locked one", async () => {
        const plugin = new FakePlugin("alice");
        const vault = vaultOf();
        await vaultSeedStore(plugin, vault, "alice").save(SEED_A);
        vault.locked = true;
        expect(await vaultSeedStore(plugin, vault, "alice").read()).toEqual({ kind: "locked" });
        await expect(vaultSeedStore(plugin, vault, "alice").save(SEED_B)).rejects.toMatchObject({ name: "SeedNotSaved", locked: true });
        vault.locked = false;
        // A file sealed for somebody else: not opened, and not taken for "no file".
        expect(await vaultSeedStore(plugin, vault, "bob").read()).toEqual({ kind: "unreadable", text: "not sealed for this app, account and name" });
        // Files asks the person first: the sentence and what the button hands back.
        const call = plugin.call.bind(plugin);
        plugin.file = null;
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
        expect(await bootstrap(plugin, UNOPENED, store, { setup: true }, () => new Uint8Array(32).fill(7))).toEqual({ kind: "grant", grant: { sentence: "whether chat may keep files for you is yours to decide, in Files", hop: "" } });
        // Any other failure of the write is still said as it is.
        plugin.call = ((method: string, args: never) => (method === "settings_write" ? Promise.reject(new Error("no fuel")) : call(method as "status", args))) as typeof plugin.call;
        await expect(vaultSeedStore(plugin, vault, "alice").save(SEED_B)).rejects.toMatchObject({ locked: false, grant: undefined });
    });

    it("never takes something that is not 32 bytes of hex for a seed", async () => {
        const plugin = new FakePlugin("alice");
        const vault = vaultOf();
        const sealed = await vault.seal("identity", new TextEncoder().encode(JSON.stringify({ v: 1, at: 5, values: { seed: "xyz" } })), "alice");
        plugin.file = Array.from(sealed, (b) => b.toString(16).padStart(2, "0")).join("");
        expect(await vaultSeedStore(plugin, vault, "alice").read()).toEqual({ kind: "none" });
    });
});
