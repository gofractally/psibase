// Supervisor.hostSubmit: the one path from a client plugin's transaction to
// the key store. What it refuses, it refuses itself, whatever its caller did.
import { Plugins } from "@/plugin/plugins";
import { Supervisor } from "@/supervisor";
import { TestPlugin } from "@/test/test-plugin";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("./plugin/plugin-loader", () => ({
    PluginLoader: class {
        trackPlugins() {}
        async processPlugins() {}
        async awaitReady() {}
    },
}));

const ORIGIN = "http://tokens2.psibase.localhost:8080";

// The vault is another origin's frame: what it answers is given here.
const vault = vi.hoisted(() => ({
    request: vi.fn(),
    noteLocked: vi.fn(),
    signIn: vi.fn(),
}));
vi.mock("./vault-client", () => ({
    vaultRequest: vault.request,
    vaultPage: (account: string) => `https://vault.psibase.localhost/#${account}`,
}));
vi.mock("./vault-locked", () => ({ noteVaultLocked: vault.noteLocked }));
vi.mock("./guest-session", async (original) => ({
    ...(await original<typeof import("./guest-session")>()),
    requestSignIn: vault.signIn,
}));

vi.mock("./utils", () => ({
    networkNamePromise: Promise.resolve("network"),
    chainIdPromise: Promise.resolve("chain-id"),
    networkName: "network",
    chainId: "chain-id",
    isEmbedded: false,
    setQueryToken: vi.fn(),
    serviceFromOrigin: (origin: string) => new URL(origin).hostname.split(".")[0],
    parser: () => Promise.resolve({ parse: () => ({}) }),
    assert: (condition: unknown, errorMessage: string) => {
        if (!condition) throw new Error(errorMessage);
    },
    wasmFromUrl: vi.fn(),
}));

type Call = { plugin: string; method: string; params: unknown[]; caller: string | undefined };

// A secp256k1 public key (DER SubjectPublicKeyInfo, compressed point) and a digest.
const PUBLIC_KEY = Uint8Array.from(
    ("3036301006072a8648ce3d020106052b8104000a032200" + "0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798")
        .match(/../g)!
        .map((b) => parseInt(b, 16)),
);
const DIGEST = new Uint8Array(32).fill(7);
const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

/**
 * A supervisor whose plugins record what they are asked. `failAt`: the add
 * that throws (from 0). `signs`: `finish-tx` asks the key store for the
 * transaction's signature, as `transact` does.
 */
const supervisorWith = (user: string | null, failAt = -1, signs = false) => {
    const calls: Call[] = [];
    const supervisor = new Supervisor();
    const signatures: string[] = [];
    let adds = 0;
    const callerNow = () =>
        (supervisor as unknown as { context?: { stack: { peek(depth: number): { service: string } | undefined } } }).context?.stack.peek(1)
            ?.service;
    const plugin = (service: string, name: string, answer: (method: string, params: unknown[]) => unknown) => {
        const made = new TestPlugin({ service, plugin: name }, { call: () => undefined });
        made.call = (_intf, method, params) => {
            calls.push({ plugin: `${service}:${name}`, method, params, caller: callerNow() });
            return answer(method, params);
        };
        return made;
    };
    const all = [
        plugin("host", "accounts", () => user),
        plugin("transact", "admin", (method) => {
            if (signs && method === "finish-tx") signatures.push(hex(supervisor.sign(DIGEST, PUBLIC_KEY)));
            return null;
        }),
        plugin("transact", "plugin", () => {
            if (adds++ === failAt) throw new Error("the action could not be added");
            return null;
        }),
    ];
    vi.spyOn(supervisor as unknown as { doPreload: () => Promise<void> }, "doPreload").mockImplementation(async function (
        this: Supervisor,
    ) {
        const plugins = (this as unknown as { plugins: Plugins }).plugins as unknown as {
            getServiceContext: (service: string) => { plugins: TestPlugin[] };
        };
        for (const p of all) {
            const ctx = plugins.getServiceContext(p.id.service);
            if (!ctx.plugins.some((e) => e.id.plugin === p.id.plugin)) ctx.plugins.push(p);
        }
    });
    return { supervisor, calls, signatures };
};

const action = (service: string, method = "transfer") => ({ service, method, data: new Uint8Array([1, 2, 3]) });
const txCalls = (calls: Call[]) => calls.filter((c) => c.plugin.startsWith("transact")).map((c) => c.method);

describe("Supervisor.hostSubmit", () => {
    beforeEach(() => vi.clearAllMocks());
    afterEach(() => vi.restoreAllMocks());

    it("signs the page's own app's actions, each added as that service", async () => {
        const { supervisor, calls } = supervisorWith("alice");
        await supervisor.hostSubmit(ORIGIN, "alice", [action("tokens2", "transfer"), action("tokens2", "burn")]);
        expect(txCalls(calls)).toEqual(["start-tx", "add-action-to-transaction", "add-action-to-transaction", "finish-tx"]);
        const adds = calls.filter((c) => c.method === "add-action-to-transaction");
        expect(adds.map((c) => c.params[0])).toEqual(["transfer", "burn"]);
        expect(adds.every((c) => c.caller === "tokens2")).toBe(true);
    });

    it("refuses another service's action before anything is started", async () => {
        const { supervisor, calls } = supervisorWith("alice");
        await expect(supervisor.hostSubmit(ORIGIN, "alice", [action("symbol")])).rejects.toThrow(/symbol is not signed for a page of tokens2/);
        expect(calls).toEqual([]);
    });

    it("refuses a mixed list whole: the page's own action is not sent either", async () => {
        const { supervisor, calls } = supervisorWith("alice");
        await expect(supervisor.hostSubmit(ORIGIN, "alice", [action("tokens2"), action("auth-sig", "setKey")])).rejects.toThrow(
            /auth-sig is not signed/,
        );
        expect(calls).toEqual([]);
    });

    it("refuses an empty list: no empty transaction is signed", async () => {
        const { supervisor, calls } = supervisorWith("alice");
        await expect(supervisor.hostSubmit(ORIGIN, "alice", [])).rejects.toThrow(/no action/);
        expect(calls).toEqual([]);
    });

    it("refuses when the app is entered as another account, or as nobody", async () => {
        for (const current of ["bob", null]) {
            const { supervisor, calls } = supervisorWith(current);
            await expect(supervisor.hostSubmit(ORIGIN, "alice", [action("tokens2")])).rejects.toThrow(/not-signed-in/);
            expect(txCalls(calls)).toEqual([]);
        }
    });

    it("abandons the transaction when an add throws mid-list: nothing is finished, and what was added is emptied", async () => {
        const { supervisor, calls } = supervisorWith("alice", 1);
        await expect(
            supervisor.hostSubmit(ORIGIN, "alice", [action("tokens2", "a"), action("tokens2", "b"), action("tokens2", "c")]),
        ).rejects.toThrow(/could not be added/);
        // start, the first add, the second add (throws), then start again to empty it. Never finish.
        expect(txCalls(calls)).toEqual(["start-tx", "add-action-to-transaction", "add-action-to-transaction", "start-tx"]);
        // The next transaction is its own.
        calls.length = 0;
        await supervisor.hostSubmit(ORIGIN, "alice", [action("tokens2", "d")]);
        expect(txCalls(calls)).toEqual(["start-tx", "add-action-to-transaction", "finish-tx"]);
    });

    it("refuses a caller that names another origin than the frame's page, where the browser says the page", async () => {
        const { supervisor, calls } = supervisorWith("alice");
        Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: ["http://symbol.psibase.localhost:8080"] });
        try {
            await expect(supervisor.hostSubmit(ORIGIN, "alice", [action("tokens2")])).rejects.toThrow(/not from this frame's page/);
            expect(calls).toEqual([]);
        } finally {
            Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: undefined });
        }
    });

    // ------------------------------------------------------ the vault

    it("has the transaction signed by the vault: asked once, through the vault's frame, and the same actions are added again with the signature there", async () => {
        const { supervisor, calls, signatures } = supervisorWith("alice", -1, true);
        vault.request.mockResolvedValue({ ok: true, value: { signature: "ab".repeat(64) } });
        await supervisor.hostSubmit(ORIGIN, "alice", [action("tokens2", "transfer"), action("tokens2", "burn")]);
        expect(vault.request).toHaveBeenCalledTimes(1);
        expect(vault.request).toHaveBeenCalledWith("host", "host", {
            op: "ks/sign",
            digest: hex(DIGEST),
            publicKey: hex(PUBLIC_KEY),
        });
        // Cut off at the signature, then made again from the start and finished.
        expect(txCalls(calls)).toEqual([
            "start-tx",
            "add-action-to-transaction",
            "add-action-to-transaction",
            "finish-tx",
            "start-tx",
            "add-action-to-transaction",
            "add-action-to-transaction",
            "finish-tx",
        ]);
        expect(signatures).toEqual(["ab".repeat(64)]);
        expect(calls.filter((c) => c.method === "add-action-to-transaction").every((c) => c.caller === "tokens2")).toBe(true);
        expect(vault.signIn).not.toHaveBeenCalled();
    });

    it("keeps every refusal ahead of the vault: nothing is asked of it for a transaction that is refused", async () => {
        const { supervisor } = supervisorWith("alice", -1, true);
        await expect(supervisor.hostSubmit(ORIGIN, "alice", [action("symbol")])).rejects.toThrow(/not signed for a page of tokens2/);
        await expect(supervisor.hostSubmit(ORIGIN, "alice", [])).rejects.toThrow(/no action/);
        await expect(supervisor.hostSubmit(ORIGIN, "bob", [action("tokens2")])).rejects.toThrow(/not-signed-in/);
        expect(vault.request).not.toHaveBeenCalled();
    });

    it("a locked vault: the visitor is sent to unlock it, and the transaction ends as one that needs the user", async () => {
        const { supervisor, calls, signatures } = supervisorWith("alice", -1, true);
        vault.request.mockResolvedValue({ ok: false, code: "locked", detail: { account: "alice" } });
        await expect(supervisor.hostSubmit(ORIGIN, "alice", [action("tokens2")])).rejects.toThrow(/^needs-user: alice's vault is locked/);
        expect(vault.noteLocked).toHaveBeenCalledWith("alice");
        expect(vault.signIn).toHaveBeenCalledTimes(1);
        // Not made again, and nothing was signed or sent.
        expect(txCalls(calls)).toEqual(["start-tx", "add-action-to-transaction", "finish-tx"]);
        expect(signatures).toEqual([]);
    });

    it("no key for the account in this browser: the account must log in again", async () => {
        const { supervisor, calls, signatures } = supervisorWith("alice", -1, true);
        vault.request.mockResolvedValue({ ok: false, code: "no-key", detail: { publicKey: hex(PUBLIC_KEY) } });
        await expect(supervisor.hostSubmit(ORIGIN, "alice", [action("tokens2")])).rejects.toThrow(/^not-signed-in: no key for alice .* Log in again/);
        expect(vault.noteLocked).not.toHaveBeenCalled();
        expect(txCalls(calls)).toEqual(["start-tx", "add-action-to-transaction", "finish-tx"]);
        expect(signatures).toEqual([]);
    });

    it("a vault that does not sign for another reason ends the transaction, and the next one is its own", async () => {
        const { supervisor, calls, signatures } = supervisorWith("alice", -1, true);
        vault.request.mockResolvedValueOnce({ ok: false, code: "failed", message: "the vault could not be reached" });
        await expect(supervisor.hostSubmit(ORIGIN, "alice", [action("tokens2")])).rejects.toThrow(/^host: the vault could not be reached/);
        calls.length = 0;
        vault.request.mockResolvedValue({ ok: true, value: { signature: "cd".repeat(64) } });
        await supervisor.hostSubmit(ORIGIN, "alice", [action("tokens2", "d")]);
        expect(txCalls(calls)).toEqual(["start-tx", "add-action-to-transaction", "finish-tx", "start-tx", "add-action-to-transaction", "finish-tx"]);
        expect(signatures).toEqual(["cd".repeat(64)]);
    });
});
