// Supervisor.hostSubmit: the one path from a client plugin's transaction to
// the key store. What it refuses, it refuses itself, whatever its caller did.
import { Plugins } from "@/plugin/plugins";
import { Supervisor } from "@/supervisor";
import { TestPlugin } from "@/test/test-plugin";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Evidence } from "./host/consent";
import { NO_ARGUMENTS, accountNumber, actionsOf, claimsOf, packSignedTransaction, packTransaction, packTransfer, signedOf, transactionOfSigned } from "./host/transaction";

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
/** Evidence as the legacy plugin holds it once added: the claim as it is packed, and its proof. */
type Carried = { claim: { service: bigint; data: Uint8Array }; proof: Uint8Array };
/** The key of the test's account as its claim carries it, and the signature the test's key store answers. */
const KEY = new Uint8Array([0xaa]);
const SIGNATURE = new Uint8Array([7, 7]);
/** For a `finish` that does what the real path does not: the key store asked to sign (as host:crypto asks), and bytes sent as they are. */
type Tools = { sign: (key?: Uint8Array) => Uint8Array; send: (body: Uint8Array) => void };
const supervisorWith = (
    user: string | null,
    failAt = -1,
    finish?: (added: Added[], push: (actions: Added[], evidence?: Carried[]) => void, carried: Carried[], tools: Tools) => void,
) => {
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
    /** What `add-evidence` was given, in order (the real plugin puts it after the key's claim and the signature). */
    let carried: Carried[] = [];
    const pushed: Uint8Array[] = [];
    /** The key store is asked for a signature as the real path asks: host:crypto's `sign` is the supervisor's own. */
    const sign = (key: Uint8Array = KEY) => supervisor.sign(new Uint8Array(32), key as unknown as string);
    /** What the real path does at the end: the key store signs, and the signed transaction is POSTed through the supervisor's request hook. */
    const push = (actions: Added[], evidence: Carried[] = carried) => send(signedTransaction(actions, evidence, KEY, sign()));
    const send = (body: Uint8Array) => {
        const request = { uri: node.uri, method: "POST", headers: [], body: { tag: "bytes", val: body } };
        supervisor.checkOutgoing(request);
        pushed.push(body);
        node.sentTo.push(request.uri);
        node.sentBody = request.body.val;
        // The node's answer, as plugin/plugin-host.ts hands it on.
        supervisor.pushAnswered(request, { status: node.status, headers: node.headers, body: null });
    };
    const all = [
        plugin("host", "accounts", () => user),
        plugin("host", "auth", () => "a-token"),
        plugin("transact", "admin", (method) => {
            if (method === "start-tx") {
                added = [];
                carried = [];
            }
            if (method === "finish-tx") {
                // The legacy refill, asked as the real finish-tx asks it: of the SERVICE the plugin's
                // namespace `virtual-server` maps to on a network (the account `vserver`), as seen on a chain.
                supervisor.call({ service: "vserver", plugin: "plugin", intf: "transact", method: "auto-fill-gas-tank", params: [user] } as never);
                (finish ?? ((list, pushIt) => pushIt(list)))(added, push, carried, { sign, send });
            }
            return null;
        }),
        plugin("transact", "plugin", (method, params) => {
            if (method === "add-evidence") {
                const [claim, proof] = params as [{ verifyService: string; rawData: Uint8Array }, Uint8Array];
                carried.push({ claim: { service: accountNumber(claim.verifyService)!, data: claim.rawData }, proof });
                return null;
            }
            if (adds++ === failAt) throw new Error("the action could not be added");
            added.push({ sender: user ?? "", service: callerNow() ?? "", method: params[0] as string, data: params[1] as Uint8Array });
            return null;
        }),
        // The key store: it answers a signature for whatever it is asked to sign with.
        plugin("webcrypto", "plugin", (method) => (method === "sign" ? SIGNATURE.slice() : null)),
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
    /** The address the legacy plugin posts to. */
    uri: PUSH,
    /** The addresses the requests left for, as the door left them. */
    sentTo: [] as string[],
    sentBody: undefined as unknown,
};

const action = (service: string, method = "transfer") => ({ service, method, data: new Uint8Array([1, 2, 3]) });
const txCalls = (calls: Call[]) => calls.filter((c) => c.plugin.startsWith("transact")).map((c) => c.method);
/** A transaction as the host hands it over: the broker's words with the actions. */
const tx = (
    actions: { service: string; method: string; data: Uint8Array }[],
    words: { confirm?: boolean; under?: string; fuel?: number; evidence?: Evidence[] } = {},
) => ({
    actions,
    confirm: words.confirm ?? false,
    under: words.under,
    fuel: words.fuel ?? 0,
    opener: "tokens2",
    ...(words.evidence ? { evidence: words.evidence } : {}),
});
/** A packed SignedTransaction of these actions, with the signer's tapos, the key's claim and its proof; then the evidence's. */
const signedTransaction = (
    actions: Added[],
    evidence: { claim: { service: bigint; data: Uint8Array }; proof: Uint8Array }[] = [],
    key: Uint8Array | null = KEY,
    signature: Uint8Array = SIGNATURE,
    verifier = "verify-sig",
) =>
    packSignedTransaction(
        packTransaction(actions, { expiration: 1_800_000_000n, refBlockSuffix: 7, flags: 0, refBlockIndex: 3 }, [
            ...(key ? [{ service: accountNumber(verifier)!, data: key }] : []),
            ...evidence.map((e) => e.claim),
        ]),
        [...(key ? [signature] : []), ...evidence.map((e) => e.proof)],
    );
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

    describe("EVIDENCE (a plugin's `submit_with`)", () => {
        const BRIDGE = "http://bridge.psibase.localhost:8080";
        const piece = (verifyService = "bridgev", claim = Uint8Array.of(7, 7), proof = Uint8Array.of(9, 9, 9)): Evidence => ({ verifyService, claim, proof });
        /**
         * The chain, as the list's requests see it (host/verifiers.ts): `own` owns the app
         * `bridge` and installed a package that lists it with `bridgev`, which `own` still owns
         * (both under auth-delg). `reachable` false: the node answers nothing. `during`: called
         * with each of the list's requests while the check waits for it.
         */
        const chain = (reachable = true, during?: (query: string) => void) => {
            const asked: string[] = [];
            vi.stubGlobal(
                "fetch",
                vi.fn(async (_url: string, init?: { body?: unknown }) => {
                    const body = typeof init?.body === "string" ? init.body : "";
                    // (The supervisor asks other things of the node too: only these are the list's.)
                    const ofTheList = body.includes("installed(") || body.includes("owner(account:") || body.includes("getAccount(");
                    if (!ofTheList) return { ok: true, json: async () => ({ data: { depsFor: null } }), text: async () => "{}" };
                    asked.push(body);
                    during?.(body);
                    const one = body.includes("getAccount(") ? { authService: "auth-delg" } : { owner: "own" };
                    const data = body.includes("installed(")
                        ? { installed: { edges: [{ node: { owner: "own", accounts: ["bridge", "bridgev"] } }, { node: { owner: "mallory", accounts: ["bridge", "evilv"] } }], pageInfo: { hasNextPage: false, endCursor: "" } } }
                        : body.includes("a0:")
                          ? { a0: one }
                          : body.includes("getAccount(")
                            ? { getAccount: one }
                            : { owner: one };
                    return { ok: reachable, json: async () => ({ data: { depsFor: null } }), text: async () => JSON.stringify({ data }) };
                }),
            );
            return asked;
        };
        const deposit = [action("bridge", "deposit")];

        it("is added after the actions, under the page's app's name, piece by piece in the plugin's order; what leaves has the key's claim and proof, then exactly the evidence's", async () => {
            const asked = chain();
            const { supervisor, calls, pushed } = supervisorWith("alice");
            const evidence = [piece("bridgev", Uint8Array.of(1), Uint8Array.of(2, 3)), piece("bridge", Uint8Array.of(4, 5), Uint8Array.of(6))];
            await supervisor.hostSubmit(BRIDGE, "alice", tx(deposit, { evidence }));
            expect(txCalls(calls)).toEqual(["start-tx", "add-action-to-transaction", "add-evidence", "add-evidence", "finish-tx"]);
            const adds = calls.filter((c) => c.method === "add-evidence");
            expect(adds.map((c) => c.caller)).toEqual(["bridge", "bridge"]);
            expect(adds.map((c) => c.params)).toEqual([
                [{ verifyService: "bridgev", rawData: Uint8Array.of(1) }, Uint8Array.of(2, 3)],
                [{ verifyService: "bridge", rawData: Uint8Array.of(4, 5) }, Uint8Array.of(6)],
            ]);
            expect(pushed).toHaveLength(1);
            const { transaction, proofs } = signedOf(pushed[0]);
            expect(claimsOf(transaction).map((c) => c.service)).toEqual([n("verify-sig"), n("bridgev"), n("bridge")]);
            expect(proofs.slice(1)).toEqual([Uint8Array.of(2, 3), Uint8Array.of(6)]);
            // The list was the chain's word, read where the key is: the app's auth service and owner, the installed packages, the auth services and owners now.
            for (const part of ['getAccount(accountName: "bridge")', 'owner(account: "bridge")', "installed(", 'a0: getAccount(accountName: "bridgev")', 'a0: owner(account: "bridgev")'])
                expect(asked.some((q) => q.includes(part)), part).toBe(true);
        });

        it("what leaves is compared with what was checked, claim for claim and proof for proof: anything else is not sent", async () => {
            chain();
            const evidence = [piece("bridgev", Uint8Array.of(1), Uint8Array.of(2, 3)), piece("bridge", Uint8Array.of(4, 5), Uint8Array.of(6))];
            const other: Carried = { claim: { service: n("bridgev"), data: Uint8Array.of(8) }, proof: Uint8Array.of(8) };
            const cases: [string, (carried: Carried[]) => Carried[]][] = [
                ["none of it", () => []],
                ["one missing", (c) => [c[0]]],
                ["one more", (c) => [...c, other]],
                ["reordered", (c) => [c[1], c[0]]],
                ["another proof", (c) => [{ ...c[0], proof: Uint8Array.of(2, 4) }, c[1]]],
                ["another claim", (c) => [{ ...c[0], claim: { ...c[0].claim, data: Uint8Array.of(0) } }, c[1]]],
                ["another verify service", (c) => [{ ...c[0], claim: { ...c[0].claim, service: n("tokens2") } }, c[1]]],
            ];
            for (const [what, change] of cases) {
                const { supervisor, pushed } = supervisorWith("alice", -1, (added, push, carried) => push(added, change(carried)));
                await expect(supervisor.hostSubmit(BRIDGE, "alice", tx(deposit, { evidence })), what).rejects.toThrow(/not the one that was checked/);
                expect(pushed, what).toEqual([]);
            }
            // And a transaction that was checked with NO evidence does not leave with a claim somebody added.
            const { supervisor, pushed } = supervisorWith("alice", -1, (added, push) => push(added, [other]));
            await expect(supervisor.hostSubmit(BRIDGE, "alice", tx(deposit))).rejects.toThrow(/not the one that was checked/);
            expect(pushed).toEqual([]);
        });

        it("is refused before anything is started: a verify service the chain does not list for the app, a key verifier, a chain that cannot be asked, bounds, and under a standing permission", async () => {
            chain();
            const refused = async (words: Parameters<typeof tx>[1], why: RegExp, actions = deposit) => {
                const { supervisor, calls, pushed } = supervisorWith("alice");
                await expect(supervisor.hostSubmit(BRIDGE, "alice", tx(actions, words))).rejects.toThrow(why);
                expect(txCalls(calls)).toEqual([]);
                expect(pushed).toEqual([]);
            };
            // Listed with the app by a package of ANOTHER owner's: not the app's.
            await refused({ evidence: [piece("evilv")] }, /evilv is not a verify service of bridge's/);
            await refused({ evidence: [piece("tokens2")] }, /tokens2 is not a verify service of bridge's/);
            await refused({ evidence: [piece("verify-sig")] }, /a key verifier checks signatures, not evidence/);
            await refused({ evidence: [piece("bridgev", new Uint8Array(0))] }, /a claim is 1 to 64 bytes/);
            await refused({ evidence: Array.from({ length: 9 }, () => piece()) }, /at most 8 pieces/);
            // Under a standing permission (recorded, and its app entered): still no evidence.
            vouches.rows.add("chain-id alice tokens2 bridge");
            sealed.users = { tokens2: "alice" };
            await refused({ evidence: [piece()], under: "tokens2" }, /not signed under a standing permission/, [action("tokens2", "transfer")]);
            // A proof the legacy key store's plugin does not take, though the contract allows it.
            await refused({ evidence: [piece("bridgev", Uint8Array.of(1), new Uint8Array(262145))] }, /^host: evidence: a proof of 262145 bytes is more than this browser's key store signs with \(262144\)/);
            // THE TOTAL-SIZE MISMATCH: four proofs of 262,144 bytes pass every bound of the contract (1 MiB of proofs) and are
            // four bytes of claims over what the signer takes (claims AND proofs, 1,048,576): the host's refusal, before start-tx.
            const four = [1, 2, 3, 4].map((i) => piece("bridgev", Uint8Array.of(i), new Uint8Array(262144)));
            await refused({ evidence: four }, /^host: evidence: claims and proofs of 1048580 bytes together are more than this browser's key store signs with \(1048576\)/);
            // The chain cannot be asked: no list is not "the app alone".
            chain(false);
            await refused({ evidence: [piece("bridge")] }, /could not be asked which verify services are bridge's/);
        });

        it("exactly the signer's bound is signed: three proofs of 262,144 bytes and a fourth that fills what is left", async () => {
            chain();
            const { supervisor, pushed, calls } = supervisorWith("alice");
            const evidence = [1, 2, 3].map((i) => piece("bridgev", Uint8Array.of(i), new Uint8Array(262144)));
            evidence.push(piece("bridgev", Uint8Array.of(4), new Uint8Array(262144 - 4)));
            await supervisor.hostSubmit(BRIDGE, "alice", tx(deposit, { evidence }));
            expect(pushed).toHaveLength(1);
            expect(calls.filter((c) => c.method === "add-evidence")).toHaveLength(4);
        });

        it("COPY, THEN CHECK, THEN AWAIT: what the caller changes while the chain's list is read is neither measured nor added; the checked copies are", async () => {
            // The evidence is small and of a listed verify service when hostSubmit is called. While the list is
            // being read (the await in the check) the caller swaps the verify service, the bytes, and makes the proof huge.
            const evidence = [piece("bridgev", Uint8Array.of(1), Uint8Array.of(2, 3))];
            const handed = tx(deposit, { evidence });
            let changed = false;
            chain(true, () => {
                if (changed) return;
                changed = true;
                evidence[0].verifyService = "evilv";
                evidence[0].claim[0] = 0xff;
                evidence[0].proof = new Uint8Array(300000);
                evidence.push(piece("verify-sig"));
            });
            const { supervisor, calls, pushed } = supervisorWith("alice");
            await supervisor.hostSubmit(BRIDGE, "alice", handed);
            expect(changed).toBe(true);
            expect(calls.filter((c) => c.method === "add-evidence").map((c) => c.params)).toEqual([[{ verifyService: "bridgev", rawData: Uint8Array.of(1) }, Uint8Array.of(2, 3)]]);
            const { transaction, proofs } = signedOf(pushed[0]);
            expect(claimsOf(transaction).slice(1)).toEqual([{ service: n("bridgev"), data: Uint8Array.of(1) }]);
            expect(proofs.slice(1)).toEqual([Uint8Array.of(2, 3)]);
        });

        it("AN ACCOUNT THAT SIGNS WITH NO KEY (auth-any) sends no evidence: it would stand at claim 0; without evidence it is signed as before", async () => {
            chain();
            // The legacy path for such an account: no claim of its own, no signature; the evidence alone.
            const noKey = (added: Added[], _push: unknown, carried: Carried[], tools: Tools) => tools.send(signedTransaction(added, carried, null));
            const withEvidence = supervisorWith("alice", -1, noKey);
            await expect(withEvidence.supervisor.hostSubmit(BRIDGE, "alice", tx(deposit, { evidence: [piece()] }))).rejects.toThrow(
                /^host: the transaction about to be sent is not the one that was checked: evidence: this account signs with no key, .* sends no evidence through the host$/,
            );
            expect(withEvidence.pushed).toEqual([]);
            const without = supervisorWith("alice", -1, noKey);
            await without.supervisor.hostSubmit(BRIDGE, "alice", tx(deposit));
            expect(without.pushed).toHaveLength(1);
            expect(claimsOf(signedOf(without.pushed[0]).transaction)).toEqual([]);
        });

        it("a transaction with no evidence asks the chain nothing about verify services", async () => {
            const asked = chain();
            const { supervisor, pushed } = supervisorWith("alice");
            await supervisor.hostSubmit(BRIDGE, "alice", tx(deposit));
            expect(pushed).toHaveLength(1);
            expect(asked).toEqual([]);
        });
    });

    it("THE LEADING CLAIM IS THE KEY THE KEY STORE SIGNED WITH, and the first proof the signature it made (both pass this frame's own `sign`)", async () => {
        const one = [action("tokens2")];
        const refused = async (finish: Parameters<typeof supervisorWith>[2], why: RegExp) => {
            const { supervisor, pushed } = supervisorWith("alice", -1, finish);
            await expect(supervisor.hostSubmit(ORIGIN, "alice", tx(one))).rejects.toThrow(why);
            expect(pushed).toEqual([]);
        };
        // The key store signed with one key and the claim names another (same verifier; any bytes will not do).
        await refused((added, _p, _c, { sign, send }) => send(signedTransaction(added, [], new Uint8Array([0xab]), sign())), /^host: .*its key claim is not the key the key store signed with$/);
        await refused((added, _p, _c, { sign, send }) => send(signedTransaction(added, [], KEY, sign(new Uint8Array([0xab])))), /its key claim is not the key the key store signed with$/);
        // The claim is the key that signed, and the proof is not the signature that was made.
        await refused((added, _p, _c, { sign, send }) => (sign(), send(signedTransaction(added, [], KEY, new Uint8Array([7, 8])))), /its first proof is not the signature the key store made$/);
        // A key claim and a proof, and the key store was never asked; or it was asked twice.
        await refused((added, _p, _c, { send }) => send(signedTransaction(added, [])), /the key store made 0 signature\(s\) for it, and its own claims are 1$/);
        await refused((added, _p, _c, { sign, send }) => (sign(), send(signedTransaction(added, [], KEY, sign()))), /the key store made 2 signature\(s\) for it, and its own claims are 1$/);
        // And each transaction has its own record: after a refused one, the next is signed and sent as ever.
        const again = supervisorWith("alice");
        await again.supervisor.hostSubmit(ORIGIN, "alice", tx(one));
        await again.supervisor.hostSubmit(ORIGIN, "alice", tx(one));
        expect(again.pushed).toHaveLength(2);
    });

    it("AN ACCOUNT THAT SIGNS ANOTHER WAY cannot use the host, and is TOLD SO: a claim that is not a key's, or more than one claim of its own", async () => {
        const one = [action("tokens2")];
        // Its auth plugin answers a claim of a verify service that is not a key verifier (a passkey's, say).
        const other = supervisorWith("alice", -1, (added, _p, _c, { sign, send }) => send(signedTransaction(added, [], KEY, sign(), "verify-wa")));
        await expect(other.supervisor.hostSubmit(ORIGIN, "alice", tx(one))).rejects.toThrow(
            /^host: the transaction about to be sent is not the one that was checked: this account signs with a claim that is not a key's .*; the host signs for an account that signs with ONE key \(auth-sig, auth-recover\) or with none \(auth-any\), so this account cannot use an app's client plugin here$/,
        );
        expect(other.pushed).toEqual([]);
        // Two claims of its own (two keys; or a legacy plugin's add-signature beside the key's).
        const two = supervisorWith("alice", -1, (added, _p, _c, { sign, send }) => {
            const extra: Carried = { claim: { service: n("verify-sig"), data: new Uint8Array([0xbb]) }, proof: sign(new Uint8Array([0xbb])) };
            send(signedTransaction(added, [extra], KEY, sign()));
        });
        await expect(two.supervisor.hostSubmit(ORIGIN, "alice", tx(one))).rejects.toThrow(/this account signs with 2 claims of its own; the host signs for an account that signs with ONE key/);
        expect(two.pushed).toEqual([]);
    });

    it("SUBJECTIVE DATA beside the checked transaction is not sent, though the transaction and its proofs are the checked ones", async () => {
        const psio = await import("../../../../../external/psio/js/src/index");
        const Written = psio.record("SignedTransaction", { transaction: psio.bytes, proofs: psio.list(psio.bytes), subjectiveData: psio.optional(psio.list(psio.bytes)) });
        const { supervisor, pushed } = supervisorWith("alice", -1, (added, _p, _c, { sign, send }) => {
            const { transaction, proofs } = signedOf(signedTransaction(added, [], KEY, sign()));
            send(Written.encodeChecked({ transaction, proofs, subjectiveData: [Uint8Array.of(1)] }));
        });
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens2")]))).rejects.toThrow(/^host: the transaction about to be sent is not the one that was checked: a signed transaction with subjective data$/);
        expect(pushed).toEqual([]);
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
