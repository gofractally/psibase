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

/** A supervisor whose plugins record what they are asked. `failAt`: the add that throws (from 0). */
const supervisorWith = (user: string | null, failAt = -1) => {
    const calls: Call[] = [];
    const supervisor = new Supervisor();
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
        plugin("transact", "admin", () => null),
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
    return { supervisor, calls };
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
});
