// Supervisor.hostSubmit: the one path from a client plugin's transaction to
// the key store. What it refuses, it refuses itself, whatever its caller did.
import { Plugins } from "@/plugin/plugins";
import { Supervisor } from "@/supervisor";
import { TestPlugin } from "@/test/test-plugin";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { NO_ARGUMENTS, accountNumber, actionsOf, packSignedTransaction, packTransaction, packTransfer, transactionOfSigned } from "./host/transaction";

vi.mock("./plugin/plugin-loader", () => ({
    PluginLoader: class {
        trackPlugins() {}
        async processPlugins() {}
        async awaitReady() {}
    },
}));

const ORIGIN = "http://tokens2.psibase.localhost:8080";

// The host's record of standing permissions: in memory here (no IndexedDB under the test).
const vouches = vi.hoisted(() => ({ rows: new Set<string>() }));
vi.mock("./host/vouches", () => ({
    idbVouches: () => ({
        has: async (...k: string[]) => vouches.rows.has(k.join(" ")),
        put: async (...k: string[]) => void vouches.rows.add(k.join(" ")),
        remove: async (...k: string[]) => void vouches.rows.delete(k.join(" ")),
    }),
}));
// The sealed record of who another app is entered as (the app that keeps a permission).
const sealed = vi.hoisted(() => ({ users: {} as Record<string, string | undefined> }));
vi.mock("./host/session-reader", () => ({
    readSession: async (app: string) => ({ ok: true, session: { user: sealed.users[app] ?? null, accounts: [] }, names: undefined }),
}));
vi.mock("./host/token-reader", () => ({ browserEnv: () => ({}) }));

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

/**
 * A supervisor whose plugins record what they are asked. `failAt`: the add
 * that throws (from 0). `finish`: what the legacy `finish-tx` does with the
 * actions that were added (default: it asks the legacy resource plugin for
 * a refill, as the real one does, then signs and pushes exactly them).
 */
type Added = { sender: string; service: string; method: string; data: Uint8Array };
const supervisorWith = (user: string | null, failAt = -1, finish?: (added: Added[], push: (actions: Added[]) => void) => void) => {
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
    let added: Added[] = [];
    const pushed: Uint8Array[] = [];
    /** What the real path does at the end: the signed transaction is POSTed through the supervisor's request hook. */
    const push = (actions: Added[]) => {
        const body = signedTransaction(actions);
        const request = { uri: node.uri, method: "POST", headers: [], body: { tag: "bytes", val: body } };
        supervisor.checkOutgoing(request);
        pushed.push(body);
        node.sentTo.push(request.uri);
        node.sentBody = request.body.val;
        // The node's answer, as plugin/plugin-host.ts hands it on.
        supervisor.pushAnswered(request, { status: node.status, headers: node.headers, body: node.body === null ? null : { tag: "text", val: node.body } });
        // (The legacy plugin makes an error of any answer but 200, as the real `Server::post` does.)
        if (node.status !== 200) throw new Error(`the node answered ${node.status}`);
    };
    const all = [
        plugin("host", "accounts", () => user),
        plugin("host", "auth", () => "a-token"),
        plugin("transact", "admin", (method) => {
            if (method === "start-tx") added = [];
            if (method === "finish-tx") {
                // The legacy refill, asked as the real finish-tx asks it: of the SERVICE the plugin's
                // namespace `virtual-server` maps to on a network (the account `vserver`), as seen on a chain.
                supervisor.call({ service: "vserver", plugin: "plugin", intf: "transact", method: "auto-fill-gas-tank", params: [user] } as never);
                (finish ?? ((list, send) => send(list)))(added, push);
            }
            return null;
        }),
        plugin("transact", "plugin", (_method, params) => {
            if (adds++ === failAt) throw new Error("the action could not be added");
            added.push({ sender: user ?? "", service: callerNow() ?? "", method: params[0] as string, data: params[1] as Uint8Array });
            return null;
        }),
        // The legacy resource plugin: asked for a refill, it would add one to the open transaction.
        plugin("vserver", "plugin", () => {
            added.push({ sender: user ?? "", service: "tokens2", method: "transfer", data: new Uint8Array([9]) });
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
    return { supervisor, calls, pushed };
};
/** What the node answers a push in these tests: its status and headers. */
const PUSH = "https://transact.psibase.localhost/push_transaction";
const node = {
    status: 200,
    headers: [] as { key: string; value: string }[],
    /** The answer's body (text or bytes); null: none. */
    body: null as string | Uint8Array | null,
    /** The address the legacy plugin posts to. */
    uri: PUSH,
    /** The addresses the requests left for, as the door left them. */
    sentTo: [] as string[],
    sentBody: undefined as unknown,
};

const action = (service: string, method = "transfer") => ({ service, method, data: new Uint8Array([1, 2, 3]) });
const txCalls = (calls: Call[]) => calls.filter((c) => c.plugin.startsWith("transact")).map((c) => c.method);
/** A transaction as the host hands it over: the broker's words with the actions. */
const tx = (actions: { service: string; method: string; data: Uint8Array }[], words: { confirm?: boolean; under?: string; fuel?: number } = {}) => ({
    actions,
    confirm: words.confirm ?? false,
    under: words.under,
    fuel: words.fuel ?? 0,
    opener: "tokens2",
});
/** A packed SignedTransaction of these actions, with the signer's tapos and one proof. */
const signedTransaction = (actions: Added[]) =>
    packSignedTransaction(packTransaction(actions, { expiration: 1_800_000_000n, refBlockSuffix: 7, flags: 0, refBlockIndex: 3 }), [new Uint8Array([7, 7])]);
const n = (name: string) => accountNumber(name)!;
const refill = [
    {
        service: "tokens2",
        method: "transfer",
        data: packTransfer({
            token: 1,
            from: { trustee: n("alice"), beneficiary: n("alice"), kind: 0, tag: "" },
            to: { trustee: n("vserver"), beneficiary: n("alice"), kind: 2, tag: "" },
            amount: 801n,
            memo: "Refilling resource buffer",
            data: new Uint8Array(0),
            requireAck: false,
        }),
    },
    { service: "vserver", method: "refresh_res", data: NO_ARGUMENTS },
];

describe("Supervisor.hostSubmit", () => {
    beforeEach(() => {
        node.status = 200;
        node.headers = [];
        node.body = null;
        node.uri = PUSH;
        node.sentTo = [];
        vi.clearAllMocks();
        vouches.rows.clear();
        sealed.users = {};
    });
    afterEach(() => vi.restoreAllMocks());

    it("the test's signed transaction is one (its nested transaction is read back)", () => {
        const list = [{ sender: "alice", ...action("tokens2") }];
        expect(actionsOf(transactionOfSigned(signedTransaction(list)))).toHaveLength(1);
    });

    it("signs the page's own app's actions, each added as that service", async () => {
        const { supervisor, calls, pushed } = supervisorWith("alice");
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2", "transfer"), action("tokens2", "burn")]));
        expect(txCalls(calls)).toEqual(["start-tx", "add-action-to-transaction", "add-action-to-transaction", "finish-tx"]);
        const adds = calls.filter((c) => c.method === "add-action-to-transaction");
        expect(adds.map((c) => c.params[0])).toEqual(["transfer", "burn"]);
        expect(adds.every((c) => c.caller === "tokens2")).toBe(true);
        expect(pushed).toHaveLength(1);
    });

    it("THE SIGNED TRANSACTION'S ACTION LIST EQUALS THE CHECKED LIST EXACTLY: the legacy refill is switched off and nothing is added", async () => {
        const { supervisor, calls, pushed } = supervisorWith("alice");
        const actions = [action("tokens2", "transfer"), action("tokens2", "burn")];
        await supervisor.hostSubmit(ORIGIN, "alice", tx(actions));
        // The legacy resource plugin was never called, though finish-tx asked for a refill.
        expect(calls.some((c) => c.plugin === "vserver:plugin")).toBe(false);
        const sent = actionsOf(transactionOfSigned(pushed[0]));
        expect(sent).toEqual(actionsOf(packTransaction(actions.map((a) => ({ sender: "alice", ...a })))));
    });

    it("refuses to send a transaction that is not the checked one: an action appended, one missing, one changed; and a second transaction", async () => {
        const extra: Added = { sender: "alice", service: "tokens2", method: "transfer", data: new Uint8Array([9]) };
        const cases: [string, (added: Added[], push: (a: Added[]) => void) => void][] = [
            ["appended", (added, push) => push([...added, extra])],
            ["prepended", (added, push) => push([extra, ...added])],
            ["missing", (added, push) => push(added.slice(1))],
            ["changed", (added, push) => push([{ ...added[0], data: new Uint8Array([1, 2, 4]) }, ...added.slice(1)])],
            ["another sender", (added, push) => push(added.map((a) => ({ ...a, sender: "bob" })))],
        ];
        for (const [name, finish] of cases) {
            const { supervisor, pushed } = supervisorWith("alice", -1, finish);
            await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2", "a"), action("tokens2", "b")])), name).rejects.toThrow(
                /not the one that was checked/,
            );
            expect(pushed, name).toEqual([]);
        }
        const twice = supervisorWith("alice", -1, (added, push) => {
            push(added);
            push(added);
        });
        await expect(twice.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]))).rejects.toThrow(/one transaction is sent/);
        expect(twice.pushed).toHaveLength(1);
        // What is not a signed transaction at all.
        const { supervisor } = supervisorWith("alice", -1, () => {
            supervisor.checkOutgoing({ uri: "/push_transaction", method: "POST", headers: [], body: { tag: "bytes", val: new Uint8Array([1, 2, 3]) } });
        });
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]))).rejects.toThrow(/not the one that was checked/);
    });

    it("the legacy refill is switched off under either name of the resource plugin's service, and only for its `transact` interface's `auto-fill-gas-tank`", async () => {
        const asked: string[] = [];
        const { supervisor, calls, pushed } = supervisorWith("alice", -1, (added, push) => {
            for (const service of ["vserver", "virtual-server"])
                asked.push(String(supervisor.call({ service, plugin: "plugin", intf: "transact", method: "auto-fill-gas-tank", params: ["alice"] } as never)));
            // Any other call of that plugin is delivered as ever.
            supervisor.call({ service: "vserver", plugin: "plugin", intf: "billing", method: "fill-gas-tank", params: [] } as never);
            push(added.slice(0, 1));
        });
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]));
        expect(asked).toEqual(["undefined", "undefined"]);
        expect(calls.filter((c) => c.plugin === "vserver:plugin").map((c) => c.method)).toEqual(["fill-gas-tank"]);
        expect(pushed).toHaveLength(1);
    });

    it("the guard is this transaction's only: afterwards a legacy call's refill and push are as before", async () => {
        const { supervisor, calls } = supervisorWith("alice");
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]));
        // No host transaction is open: any request passes, of any content.
        expect(() =>
            supervisor.checkOutgoing({ uri: "/push_transaction", method: "POST", headers: [], body: { tag: "bytes", val: new Uint8Array([1]) } }),
        ).not.toThrow();
        // And after one that was refused or failed.
        const failing = supervisorWith("alice", 0);
        await expect(failing.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]))).rejects.toThrow();
        expect((failing.supervisor as unknown as { hostTx: unknown }).hostTx).toBeUndefined();
        expect((supervisor as unknown as { hostTx: unknown }).hostTx).toBeUndefined();
        void calls;
    });

    it("a LEGACY transaction keeps its refill: with no host transaction open, the call finish-tx makes reaches the legacy resource plugin", async () => {
        // The same supervisor, plugins and call; the only difference is that no host transaction is open
        // (here: the guard is taken away in the middle of one, which is what every legacy entry looks like).
        const holder: { supervisor?: InstanceType<typeof Supervisor> } = {};
        const made = supervisorWith("alice", -1, () => {
            (holder.supervisor as unknown as { hostTx: unknown }).hostTx = undefined;
            holder.supervisor!.call({ service: "vserver", plugin: "plugin", intf: "transact", method: "auto-fill-gas-tank", params: ["alice"] } as never);
        });
        holder.supervisor = made.supervisor;
        // (This test's finish-tx pushes nothing, and took the guard away: the host transaction itself fails, as it must.)
        await expect(made.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]))).rejects.toThrow(/not sent through the checked door/);
        // Asked twice by this test's finish-tx: once under the guard (not delivered), once without (delivered).
        expect(made.calls.filter((c) => c.plugin === "vserver:plugin").map((c) => c.method)).toEqual(["auto-fill-gas-tank"]);
    });

    it("THE CHECK is made before anything is started: another service's action is refused", async () => {
        const { supervisor, calls } = supervisorWith("alice");
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("symbol")]))).rejects.toThrow(/another service is not signed for a page of tokens2/);
        expect(txCalls(calls)).toEqual([]);
    });

    it("refuses a mixed list whole: the page's own action is not sent either", async () => {
        const { supervisor, calls, pushed } = supervisorWith("alice");
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2"), action("auth-sig", "setKey")]))).rejects.toThrow(/another service/);
        expect(txCalls(calls)).toEqual([]);
        expect(pushed).toEqual([]);
    });

    it("refuses an empty list: no empty transaction is signed", async () => {
        const { supervisor, calls } = supervisorWith("alice");
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([]))).rejects.toThrow(/no action/);
        expect(calls).toEqual([]);
    });

    it("refuses what needs the user's confirmation, and `under` with it, before any plugin is loaded", async () => {
        const { supervisor, calls } = supervisorWith("alice");
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")], { confirm: true }))).rejects.toThrow(/^declined/);
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("symbol")], { confirm: true, under: "symbol" }))).rejects.toThrow(/^declined/);
        expect(calls).toEqual([]);
    });

    it("STANDING: signed after the host recorded the grant and while the granting app is entered as the user; refused before, and after it is taken back", async () => {
        const pay = tx([action("symbol", "pay")], { under: "symbol" });
        const { supervisor, calls, pushed } = supervisorWith("alice");
        sealed.users = { symbol: "alice" };
        await expect(supervisor.hostSubmit(ORIGIN, "alice", pay)).rejects.toThrow(/symbol holds no standing permission the host saw alice give tokens2/);
        expect(txCalls(calls)).toEqual([]);
        vouches.rows.add("chain-id alice symbol tokens2");
        await supervisor.hostSubmit(ORIGIN, "alice", pay);
        expect(pushed).toHaveLength(1);
        expect(calls.filter((c) => c.method === "add-action-to-transaction").map((c) => c.caller)).toEqual(["symbol"]);
        // The granting app logged out, or entered as another account, in this browser.
        sealed.users = { symbol: "bob" };
        await expect(supervisor.hostSubmit(ORIGIN, "alice", pay)).rejects.toThrow(/not-signed-in: symbol, which keeps the permission/);
        sealed.users = { symbol: "alice" };
        // Taken back.
        vouches.rows.delete("chain-id alice symbol tokens2");
        await expect(supervisor.hostSubmit(ORIGIN, "alice", pay)).rejects.toThrow(/holds no standing permission/);
        expect(pushed).toHaveLength(1);
        // Never for an account-control service, record or not.
        vouches.rows.add("chain-id alice auth-sig tokens2");
        sealed.users = { "auth-sig": "alice" };
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("auth-sig", "setKey")], { under: "auth-sig" }))).rejects.toThrow(/never signed under a standing permission/);
    });

    it("FUEL: a prefix of the pinned shape is signed with the page's own actions, and what is pushed has it first", async () => {
        // The node's answer: the resource service's setting, the capacity in whole units.
        let capacity = "1000";
        const fetched = vi.fn(async () => ({
            ok: true,
            json: async () => ({ data: { depsFor: null } }),
            text: async () =>
                JSON.stringify({ data: { getBillingConfig: { enabled: true, token: 1 }, userResources: { bufferCapacityUnits: capacity, autoFillThresholdPercent: 20 } } }),
        }));
        vi.stubGlobal("fetch", fetched);
        const { supervisor, pushed, calls } = supervisorWith("alice");
        // (The page is symbol's here: the wallet's transfer in the prefix is another service's.)
        const origin = "http://symbol.psibase.localhost:8080";
        await supervisor.hostSubmit(origin, "alice", tx([...refill, action("symbol", "create")], { fuel: 2 }));
        expect(actionsOf(transactionOfSigned(pushed[0])).map((a) => a.service)).toEqual([n("tokens2"), n("vserver"), n("symbol")]);
        expect(calls.some((c) => c.plugin === "vserver:plugin")).toBe(false);
        // The same actions not marked as fuel are another service's, unasked.
        await expect(supervisor.hostSubmit(origin, "alice", tx([...refill, action("symbol", "create")]))).rejects.toThrow(/another service/);
        // More than the user's own setting allows (a capacity of 1000 units: 801 passes; of 800, it does not).
        capacity = "800";
        await expect(supervisor.hostSubmit(origin, "alice", tx([...refill, action("symbol", "create")], { fuel: 2 }))).rejects.toThrow(
            /more than the user's auto-fill setting allows/,
        );
        expect(pushed).toHaveLength(1);
    });

    it("EXACTLY ONE PUSH MUST BE SEEN: a legacy plugin that sends nothing, or sends by another path, has not sent the checked transaction", async () => {
        // finish-tx returns as if all went well, and nothing was pushed.
        const silent = supervisorWith("alice", -1, () => undefined);
        await expect(silent.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]))).rejects.toThrow(/not sent through the checked door/);
        expect(silent.pushed).toEqual([]);
        // The transaction is sent to a path the door does not look at.
        const elsewhere: string[] = [];
        const other = supervisorWith("alice", -1, (added) => {
            const body = signedTransaction(added);
            for (const uri of ["https://transact.psibase.localhost/push_transaction/", "https://transact.psibase.localhost/native/push_boot", "/graphql"]) {
                other.supervisor.checkOutgoing({ uri, method: "POST", headers: [], body: { tag: "bytes", val: body } });
                elsewhere.push(uri);
            }
        });
        await expect(other.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]))).rejects.toThrow(/not sent through the checked door/);
        expect(elsewhere).toHaveLength(3);
        // A push that the door refused, and a plugin that swallowed the refusal and answered success.
        const swallowed = supervisorWith("alice", -1, (added, push) => {
            try {
                push([...added, { sender: "alice", service: "tokens2", method: "transfer", data: new Uint8Array([9]) }]);
            } catch {
                // as a plugin that ignores the failure of its request would
            }
        });
        await expect(swallowed.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]))).rejects.toThrow(/not sent through the checked door/);
        expect(swallowed.pushed).toEqual([]);
        // And the guard is gone after each.
        for (const made of [silent, other, swallowed]) expect((made.supervisor as unknown as { hostTx: unknown }).hostTx).toBeUndefined();
    });

    it("the door costs nothing and changes nothing with no host transaction open: the request is not read", () => {
        const { supervisor } = supervisorWith("alice");
        // A request whose every property throws when read: a legacy plugin's request passes untouched.
        const untouchable = new Proxy(
            {},
            {
                get: () => {
                    throw new Error("the request was read");
                },
                has: () => {
                    throw new Error("the request was inspected");
                },
            },
        );
        expect(() => supervisor.checkOutgoing(untouchable as never)).not.toThrow();
        expect(supervisor.checkOutgoing(untouchable as never)).toBeUndefined();
    });

    it("RACE: two transactions asked for without waiting are two transactions: the second's actions never enter the first's", async () => {
        // The legacy plugin records the action list it holds at finish-tx, for each finish-tx.
        const finished: string[][] = [];
        const { supervisor, pushed, calls } = supervisorWith("alice", -1, (added, push) => {
            finished.push(added.map((a) => `${a.service}.${a.method}`));
            push(added);
        });
        const first = supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2", "a1"), action("tokens2", "a2")]));
        const second = supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2", "b1"), action("tokens2", "b2"), action("tokens2", "b3")]));
        await Promise.all([first, second]);
        expect(finished).toEqual([
            ["tokens2.a1", "tokens2.a2"],
            ["tokens2.b1", "tokens2.b2", "tokens2.b3"],
        ]);
        expect(pushed.map((p) => actionsOf(transactionOfSigned(p)).length)).toEqual([2, 3]);
        // One after the other, whole: start, its adds, finish; then the next.
        expect(txCalls(calls)).toEqual([
            "start-tx", "add-action-to-transaction", "add-action-to-transaction", "finish-tx",
            "start-tx", "add-action-to-transaction", "add-action-to-transaction", "add-action-to-transaction", "finish-tx",
        ]);
        // The same when the first is refused where it is pushed: the second is still its own, whole.
        finished.length = 0;
        let turn = 0;
        const mixed = supervisorWith("alice", -1, (added, push) => {
            finished.push(added.map((a) => `${a.service}.${a.method}`));
            push(turn++ === 0 ? [...added, { sender: "alice", service: "tokens2", method: "extra", data: new Uint8Array([9]) }] : added);
        });
        const refused = mixed.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2", "a1")]));
        const sent = mixed.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2", "b1"), action("tokens2", "b2")]));
        await expect(refused).rejects.toThrow(/not the one that was checked/);
        await sent;
        expect(finished).toEqual([["tokens2.a1"], ["tokens2.b1", "tokens2.b2"]]);
        expect(mixed.pushed.map((p) => actionsOf(transactionOfSigned(p)).map((a) => a.data.length))).toEqual([[3, 3]]);
    });

    it("A HOST TRANSACTION WAITS FOR APPLICATION: its one checked push is sent with `wait_for=applied`, the body untouched; another wait is refused; a legacy push is not touched", async () => {
        const { supervisor, pushed } = supervisorWith("alice");
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]));
        expect(node.sentTo).toEqual([`${PUSH}?wait_for=applied`]);
        expect(node.sentBody).toBe(pushed[0]);
        // The plugin's own address already asks for application, or carries another query: kept, and asked once.
        node.sentTo = [];
        node.uri = `${PUSH}?wait_for=applied`;
        await supervisorWith("alice").supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]));
        node.uri = `${PUSH}?trace=1`;
        await supervisorWith("alice").supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]));
        expect(node.sentTo).toEqual([`${PUSH}?wait_for=applied`, `${PUSH}?trace=1&wait_for=applied`]);
        // It asks to wait for something else: refused, not rewritten, and nothing is sent.
        for (const wait of ["final", "", "irreversible"]) {
            node.sentTo = [];
            node.uri = `${PUSH}?wait_for=${wait}`;
            const refused = supervisorWith("alice");
            await expect(refused.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")])), wait).rejects.toThrow(/waits for application/);
            expect(refused.pushed, wait).toEqual([]);
        }
        // With no host transaction open the request is not touched at all.
        const legacy = { uri: PUSH, method: "POST", headers: [], body: { tag: "bytes", val: new Uint8Array([1]) } };
        supervisor.checkOutgoing(legacy);
        expect(legacy.uri).toBe(PUSH);
    });

    it("`after`, THE BLOCK THE PUSH MUST BE TRIED AT OR AFTER, is the host's word and is set at the door beside `wait_for`: the body untouched; none when the host gave none or gave what is not a block number", async () => {
        const sentWith = async (after?: unknown) => {
            node.sentTo = [];
            const { supervisor, pushed } = supervisorWith("alice");
            await (supervisor.hostSubmit as (...a: unknown[]) => Promise<unknown>).call(supervisor, ORIGIN, "alice", tx([action("tokens2")]), after);
            expect(node.sentBody).toBe(pushed[0]);
            return node.sentTo;
        };
        expect(await sentWith(60)).toEqual([`${PUSH}?wait_for=applied&after=60`]);
        expect(await sentWith()).toEqual([`${PUSH}?wait_for=applied`]);
        for (const not of [0, -1, 1.5, 0x1_0000_0000, "60", null, NaN]) expect(await sentWith(not), String(not)).toEqual([`${PUSH}?wait_for=applied`]);
    });

    it("an address that ALREADY says `after` is refused, whatever it says and whether or not the host gave one: nothing is sent (only the host says it, never a plugin)", async () => {
        for (const said of ["60", "61", "", "0"])
            for (const hosts of [0, 60]) {
                node.sentTo = [];
                node.uri = `${PUSH}?after=${said}`;
                const refused = supervisorWith("alice");
                await expect(refused.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]), hosts), `${said} ${hosts}`).rejects.toThrow(
                    /already says a block to be tried after/,
                );
                expect(refused.pushed, `${said} ${hosts}`).toEqual([]);
                expect(node.sentTo).toEqual([]);
            }
        // With no host transaction open a legacy push's address is not looked at.
        const legacy = { uri: `${PUSH}?after=60`, method: "POST", headers: [], body: { tag: "bytes", val: new Uint8Array([1]) } };
        supervisorWith("alice").supervisor.checkOutgoing(legacy);
        expect(legacy.uri).toBe(`${PUSH}?after=60`);
    });

    it("THE NODE DID NOT TRY a push that said `after`: 409 is told in words (nothing applied, not sent again); 401, 413, 429 and 503 are told as `not-held` with the node's words; ONE push left either way", async () => {
        const answered = async (status: number, body: string | Uint8Array | null, after = 60) => {
            node.status = status;
            node.body = body;
            const made = supervisorWith("alice");
            const failed = await made.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]), after).then(
                () => "applied",
                (e) => String(e.message),
            );
            expect(made.pushed.length).toBe(1);
            return failed;
        };
        const gaveUp = "Not tried: the transaction asked to be tried at or after block 60, and this node's head, block 59, did not reach it in 3 seconds.";
        expect(await answered(409, gaveUp)).toBe(
            `host: the node did not try this transaction: nothing was applied, and it was not sent again. The node said: ${gaveUp}`,
        );
        const noSession =
            "Not tried: the transaction asked to be tried at or after block 60, which is above this node's head, block 59. A node holds a transaction for a later block only for a request that carries an account's session.";
        expect(await answered(401, noSession)).toBe(`not-held: 401: ${noSession}`);
        // (As bytes, as a binary answer arrives.)
        expect(await answered(413, new TextEncoder().encode("Not tried: ... is 70000 bytes. A node holds a transaction of at most 65536 bytes for a later block."))).toMatch(/^not-held: 413: Not tried: /);
        expect(await answered(429, "Not tried: this node already holds 4 transactions of alice for a later block, which is as many as it holds for one account.")).toMatch(/^not-held: 429: Not tried: /);
        expect(await answered(503, "Not tried: this node already holds as much as it holds for a later block (64 transactions or 1048576 bytes).")).toMatch(/^not-held: 503: Not tried: /);
        // An answer that is NOT the node's "Not tried" goes the way every refused push goes: never `not-held`.
        expect(await answered(409, "something else")).toBe("the node answered 409");
        expect(await answered(401, '{"error":"sign-in required"}')).toBe("the node answered 401");
        expect(await answered(413, null)).toBe("the node answered 413");
        // A push that said NO `after` cannot have been held: its answer is not read as one, whatever it says.
        expect(await answered(401, noSession, 0)).toBe("the node answered 401");
        // And the next transaction is its own: nothing of the answer is kept.
        node.status = 200;
        node.body = null;
        expect(await supervisorWith("alice").supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]), 60)).toEqual({ block: 0, floor: 0 });
    });

    it("THE BLOCK the transaction is in is the node's own word, `Psibase-In-Block` of the push's answer, or it is not said: it is never guessed from the reply's stamp", async () => {
        const sent = async () => supervisorWith("alice").supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]));
        node.headers = [{ key: "Psibase-In-Block", value: "61" }, { key: "psibase-block", value: "55" }];
        expect(await sent()).toEqual({ block: 61, floor: 61 });
        node.headers = [{ key: "psibase-in-block", value: "58" }, { key: "psibase-block", value: "60" }];
        expect(await sent()).toEqual({ block: 58, floor: 58 });
        // What is not a block's number is not one.
        for (const value of ["", "abc", "-1", "1.5", "0", "99999999999"]) {
            node.headers = [{ key: "psibase-in-block", value }];
            expect((await sent()).block, value).toBe(0);
        }
        // With no host transaction open the answer is not read at all.
        const { supervisor } = supervisorWith("alice");
        const untouchable = new Proxy({}, { get: () => { throw new Error("read"); } });
        expect(() => supervisor.pushAnswered(untouchable as never, untouchable as never)).not.toThrow();
    });

    it("A REPLY THAT NAMES NO BLOCK: the receipt names none (not the reply's stamp + 1), and the session reads from the reply's stamp; no header at all, from nowhere", async () => {
        node.headers = [{ key: "psibase-block", value: "60" }, { key: "Psibase-Block-Id", value: "ab".repeat(32) }];
        expect(await supervisorWith("alice").supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]))).toEqual({ block: 0, floor: 60 });
        node.headers = [];
        expect(await supervisorWith("alice").supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]))).toEqual({ block: 0, floor: 0 });
    });

    it("refuses when the app is entered as another account, or as nobody", async () => {
        for (const current of ["bob", null]) {
            const { supervisor, calls } = supervisorWith(current);
            await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]))).rejects.toThrow(/not-signed-in/);
            expect(txCalls(calls)).toEqual([]);
        }
    });

    it("abandons the transaction when an add throws mid-list: nothing is finished, and what was added is emptied", async () => {
        const { supervisor, calls } = supervisorWith("alice", 1);
        await expect(
            supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2", "a"), action("tokens2", "b"), action("tokens2", "c")])),
        ).rejects.toThrow(/could not be added/);
        // start, the first add, the second add (throws), then start again to empty it. Never finish.
        expect(txCalls(calls)).toEqual(["start-tx", "add-action-to-transaction", "add-action-to-transaction", "start-tx"]);
        // The next transaction is its own.
        calls.length = 0;
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2", "d")]));
        expect(txCalls(calls)).toEqual(["start-tx", "add-action-to-transaction", "finish-tx"]);
    });

    it("refuses a caller that names another origin than the frame's page, where the browser says the page", async () => {
        const { supervisor, calls } = supervisorWith("alice");
        Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: ["http://symbol.psibase.localhost:8080"] });
        try {
            await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]))).rejects.toThrow(/not from this frame's page/);
            expect(calls).toEqual([]);
        } finally {
            Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: undefined });
        }
    });
});
