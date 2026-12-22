// Supervisor.rolesSend: the ONE path by which a transaction is signed with a sender other than the person (the
// owner's rule: a direct send when one person's signatures are enough, a proposal when several must approve).
// Held here on the supervisor itself, with plugins that do what the legacy ones do: who may ask, who may be the
// sender, who the transaction's own plugin is told is signed in, and what may leave.
import { Plugins } from "@/plugin/plugins";
import { Supervisor } from "@/supervisor";
import { TestPlugin } from "@/test/test-plugin";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { actingOf } from "./host/acting";
import { accountNumber, actionsOf, methodNumber, packSignedTransaction, packTransaction, transactionOfSigned } from "./host/transaction";

vi.mock("./plugin/plugin-loader", () => ({
    PluginLoader: class {
        trackPlugins() {}
        async processPlugins() {}
        async awaitReady() {}
    },
}));

const vault = vi.hoisted(() => ({ request: vi.fn() }));
vi.mock("./vault-client", () => ({
    vaultRequest: vault.request,
    vaultPage: (account: string) => `https://vault.psibase.localhost/#${account}`,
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

const HOME = "https://home.psibase.localhost";
const TOKENS = "https://tokens.psibase.localhost";
const PUSH = "https://transact.psibase.localhost/push_transaction?wait_for=block";
const spki = (point: string) => Uint8Array.from(("3036301006072a8648ce3d020106052b8104000a032200" + point).match(/../g)!.map((b) => parseInt(b, 16)));
const KEY = spki("0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798");

type Added = { sender: string; service: string; method: string; data: Uint8Array };
/** The chain's word on each account's auth service. */
const AUTH: Record<string, string> = { alice: "auth-sig", "shop-2026": "auth-delg", acme: "auth-multi", union: "auth-multi" };

/**
 * A supervisor whose plugins do what the legacy ones do. THE TRANSACTION'S OWN PLUGIN asks the host who is signed in
 * (`host:accounts`, which itself answers THE PERSON, as the real one reads the person from its records), makes that
 * account the sender of every action added, asks THAT account's auth service for the claim (`claims`: who was asked),
 * has the key store sign, and posts the signed transaction through the supervisor's request hook.
 * `finish`: a transact plugin that does something else with what was added.
 * `refuses`: THE NODE REFUSES THE PUSH in these words: the transaction's plugin fails as the real one does (its typed
 * error of a push, with the refusal: Transact plugin admin `finish`), after the transaction left through the door.
 */
const supervisorWith = (finish?: (added: Added[], signedIn: string) => Added[], refill?: { service: string }, refuses?: string) => {
    const supervisor = new Supervisor();
    const pushed: Added[][] = [];
    const claims: string[] = [];
    const asked: string[] = [];
    /** How many times the refill's function was RUN (`refill`: the service whose plugin it is, as the chain maps the transaction plugin's import). */
    const refills: string[] = [];
    let added: Added[] = [];
    /** Who called the plugin that is running: the frame below its own on the host's stack. */
    const stackTop = () => (supervisor as unknown as { context?: { stack: { peek(depth: number): { service: string } | undefined } } }).context?.stack.peek(1)?.service;
    const plugin = (service: string, name: string, answer: (method: string, params: unknown[]) => unknown) => {
        const made = new TestPlugin({ service, plugin: name }, { call: () => undefined });
        made.call = (_intf, method, params) => answer(method, params);
        return made;
    };
    /** As the legacy plugin asks: `host:accounts` `api.get-current-user`, from inside its own call. */
    const signedIn = () => String(supervisor.call({ service: "host", plugin: "accounts", intf: "api", method: "get-current-user", params: [] } as never));
    const all = [
        plugin("host", "accounts", (method) => (asked.push(`${stackTop()}:${method}`), "alice")),
        plugin("host", "auth", () => "a-token"),
        // An app's own plugin: asked by its page, it adds one action of its own to the open transaction.
        plugin("tokens", "plugin", () => supervisor.call({ service: "transact", plugin: "plugin", intf: "api", method: "add-action-to-transaction", params: ["credit", Uint8Array.of(5)] } as never)),
        plugin("accounts", "query", (method, params) => (method === "get-account" && AUTH[String(params[0])] ? { authService: AUTH[String(params[0])] } : undefined)),
        // THE REFILL OF FUEL, as a plugin that tops the tank up does it: asked by the transaction's plugin before the
        // transaction is made, it adds its own action to the open transaction. (The network's own adds nothing now;
        // one that does is what the host's door was written against: supervisor.ts `call`.)
        ...(refill
            ? [
                  plugin(refill.service, "plugin", (method) => {
                      refills.push(method);
                      return supervisor.call({ service: "transact", plugin: "plugin", intf: "api", method: "add-action-to-transaction", params: ["refill", Uint8Array.of(8)] } as never);
                  }),
              ]
            : []),
        plugin("transact", "admin", (method) => {
            if (method === "start-tx") added = [];
            if (method === "finish-tx" && added.length) {
                // (As the real one: the refill is asked for first, for the sender of the first action. Transact plugin admin `finish`)
                if (refill) supervisor.call({ service: refill.service, plugin: "plugin", intf: "transact", method: "auto-fill-gas-tank", params: [added[0].sender] } as never);
                const who = signedIn();
                claims.push(`${AUTH[who]} for ${who}`);
                const leaves = finish ? finish(added, who) : added;
                const signature = supervisor.sign(new Uint8Array(32), KEY as unknown as string);
                const body = packSignedTransaction(packTransaction(leaves, undefined, [{ service: accountNumber("verify-sig")!, data: KEY }]), [signature]);
                supervisor.checkOutgoing({ uri: PUSH, method: "POST", headers: [], body: { tag: "bytes", val: body } } as never);
                if (refuses !== undefined) throw { code: 500, producer: { service: "transact", plugin: "admin" }, message: refuses, refusal: { cause: "service", trxId: new Uint8Array(32), bytes: new TextEncoder().encode(refuses), text: refuses } };
                pushed.push(leaves);
            }
            return null;
        }),
        plugin("transact", "plugin", (method, params) => {
            if (method !== "add-action-to-transaction") return null;
            // (The service of an action is the caller's, from the host's own stack: the frame below this plugin's.)
            const by = (supervisor as unknown as { context: { stack: { peek(depth: number): { service: string } | undefined } } }).context.stack.peek(1)?.service ?? "";
            added.push({ sender: signedIn(), service: by, method: params[0] as string, data: params[1] as Uint8Array });
            return null;
        }),
    ];
    vi.spyOn(supervisor as unknown as { doPreload: () => Promise<void> }, "doPreload").mockImplementation(async function (this: Supervisor) {
        const plugins = (this as unknown as { plugins: Plugins }).plugins as unknown as { getServiceContext: (service: string) => { plugins: TestPlugin[] } };
        for (const p of all) {
            const ctx = plugins.getServiceContext(p.id.service);
            if (!ctx.plugins.some((e) => e.id.plugin === p.id.plugin)) ctx.plugins.push(p);
        }
    });
    return { supervisor, pushed, claims, asked, refills };
};

const save = { sender: "shop-2026", service: "profiles", method: "setProfile", data: "01" };
const credit = { sender: "shop-2026", service: "tokens", method: "credit", data: "" };
const propose = { sender: "alice", service: "auth-multi", method: "propose", data: "0a0b" };
const shop = actingOf("alice", ["shop-2026"], ["auth-sig", "auth-delg"], ["approve"]);
// (Entered at View: the person's own proposal for it asks no level here; the account's own service decides.)
const acme = actingOf("alice", ["acme"], ["auth-sig", "auth-multi"], ["view"]);
const said = (list: Added[]) => list.map((a) => `${a.sender} ${a.service}::${a.method} ${Array.from(a.data).join(",")}`);

describe("Supervisor.rolesSend", () => {
    beforeEach(() => {
        vi.clearAllMocks();
        vault.request.mockReset();
        vault.request.mockResolvedValue({ ok: true, value: { signature: "0707" } });
    });
    afterEach(() => vi.restoreAllMocks());

    it("the test's own door reads what the test's plugin posts", () => {
        const body = packSignedTransaction(packTransaction([{ sender: "shop-2026", service: "profiles", method: "setProfile", data: Uint8Array.of(1) }]), [Uint8Array.of(7)]);
        expect(actionsOf(transactionOfSigned(body)).map((a) => [a.sender, a.method])).toEqual([[accountNumber("shop-2026"), methodNumber("setProfile")]]);
    });

    it("THE DIRECT SEND: one transaction, every action sent by the entered account as its app made them, the claim asked of THAT account's own auth service", async () => {
        const { supervisor, pushed, claims } = supervisorWith();
        await supervisor.rolesSend(HOME, "alice", "shop-2026", [save, credit], shop);
        expect(pushed.map(said)).toEqual([["shop-2026 profiles::setProfile 1", "shop-2026 tokens::credit "]]);
        // (Every making of the transaction, the one cut off for the vault's signature included, asked the account's own service.)
        expect(new Set(claims)).toEqual(new Set(["auth-delg for shop-2026"]));
        // (The key store was asked for one signature, of one digest, with the key the claim named.)
        expect(vault.request.mock.calls.filter((c) => (c[2] as { op?: string }).op === "ks/sign")).toHaveLength(1);
    });

    it("in that send ONLY the transaction's own plugin is told the account: the host's plugin itself, and whoever else asks, still has the person", async () => {
        const { supervisor, asked } = supervisorWith();
        await supervisor.rolesSend(HOME, "alice", "shop-2026", [save], shop);
        // (The accounts plugin was never run for the transaction's plugin in the send: the supervisor answered.)
        expect(asked.filter((a) => a.startsWith("transact:"))).toEqual([]);
    });

    it("THE PROPOSAL (several must approve): the person sends the layer's own action, as ever, and the claim is the person's", async () => {
        const { supervisor, pushed, claims, asked } = supervisorWith();
        await supervisor.rolesSend(HOME, "alice", "acme", [propose], acme);
        expect(pushed.map(said)).toEqual([["alice auth-multi::propose 10,11"]]);
        expect(new Set(claims)).toEqual(new Set(["auth-sig for alice"]));
        // (Who is signed in was the accounts plugin's own answer: nobody was told another account.)
        expect(asked.some((a) => a.startsWith("transact:"))).toBe(true);
    });

    it("ASKED BY ANYTHING BUT THE DOCK: refused, and nothing is asked of any plugin", async () => {
        const { supervisor, pushed, asked } = supervisorWith();
        await expect(supervisor.rolesSend(TOKENS, "alice", "shop-2026", [save], shop)).rejects.toThrow("only the dock unwinds a send");
        expect(pushed).toEqual([]);
        expect(asked).toEqual([]);
        expect(vault.request).not.toHaveBeenCalled();
    });

    it("refused before anything is signed: the person as the sender of an app's actions; a mix; an account not entered; no stack; a rung below the top", async () => {
        const { supervisor, pushed } = supervisorWith();
        const cases: [string, Parameters<Supervisor["rolesSend"]>[3], typeof shop, string][] = [
            ["shop-2026", [{ ...save, sender: "alice" }], shop, "an action of profiles is not what auth-delg answered"],
            ["shop-2026", [save, { ...credit, sender: "alice" }], shop, "the actions of one send are not all sent by one account"],
            ["shop-2026", [save, { ...credit, sender: "acme" }], shop, "the actions of one send are not all sent by one account"],
            ["acme", [{ ...save, sender: "acme" }], shop, "acme is not an account you entered"],
            ["shop-2026", [save], undefined, "no account is entered: nothing is signed as shop-2026"],
            ["shop-2026", [save], actingOf("alice", ["shop-2026", "union"], ["auth-sig", "auth-delg", "auth-multi"], ["approve", "approve"]), "an action of profiles is not sent as shop-2026: it is not the account in use"],
            ["shop-2026", [save], actingOf("alice", ["shop-2026"], ["auth-sig", "auth-delg"], ["view"]), "shop-2026 may be viewed, not acted for"],
            ["union", [{ ...save, sender: "union" }], actingOf("alice", ["shop-2026", "union"], ["auth-sig", "auth-delg", "auth-multi"], ["view", "approve"]), "shop-2026 may be viewed, not acted for"],
        ];
        for (const [account, actions, acting, why] of cases) await expect(supervisor.rolesSend(HOME, "alice", account, actions, acting), why).rejects.toThrow(`roles: ${why}`);
        expect(pushed).toEqual([]);
        expect(vault.request).not.toHaveBeenCalled();
    });

    it("WHAT LEAVES IS WHAT WAS NAMED: a transaction's plugin that sends it as the person, adds an action, or re-addresses one, sends nothing", async () => {
        const faults: [string, (added: Added[], who: string) => Added[], RegExp][] = [
            ["as the person", (added) => added.map((a) => ({ ...a, sender: "alice" })), /action 0 is not sent by shop-2026/],
            ["one more action", (added, who) => [...added, { sender: who, service: "tokens", method: "transfer", data: Uint8Array.of(9) }], /2 action\(s\), not 1/],
            ["another service", (added) => added.map((a) => ({ ...a, service: "tokens" })), /action 0 is not profiles::setProfile/],
            ["other contents", (added) => added.map((a) => ({ ...a, data: Uint8Array.of(2) })), /action 0 has other contents/],
        ];
        for (const [what, finish, why] of faults) {
            const { supervisor, pushed } = supervisorWith(finish);
            await expect(supervisor.rolesSend(HOME, "alice", "shop-2026", [save], shop), what).rejects.toThrow(why);
            expect(pushed, what).toEqual([]);
        }
        // (And the person's own send is held to the same door: a proposal that leaves as the account's is not sent.)
        const { supervisor, pushed } = supervisorWith((added) => added.map((a) => ({ ...a, sender: "acme" })));
        await expect(supervisor.rolesSend(HOME, "alice", "acme", [propose], acme)).rejects.toThrow(/action 0 is not sent by alice/);
        expect(pushed).toEqual([]);
    });

    // FAULT: the refill of fuel is asked for in a send of the dock's as in any legacy transaction. What it adds is an
    // action nobody named, sent by whoever the transaction's plugin is told is signed in: in a send as an entered
    // account, the ACCOUNT buying fuel by the person's setting. (And what leaves would no longer be what was named:
    // the send would be refused where it leaves, for every account with a refill due.)
    for (const service of ["vserver", "virtual-server"])
        it(`THE REFILL OF FUEL IS NOT PUT INTO A SEND OF THE DOCK'S (its plugin at ${service}): as an entered account, and as the person, exactly what was named leaves and the refill is not asked for`, async () => {
            // (How a send ended, as words: each check below then says its own, whatever became of the one before.)
            const ended = (send: Promise<void>) => send.then(() => "sent", (e: unknown) => String((e as Error)?.message ?? e));
            const direct = supervisorWith(undefined, { service });
            expect.soft(await ended(direct.supervisor.rolesSend(HOME, "alice", "shop-2026", [save, credit], shop))).toBe("sent");
            expect.soft(direct.pushed.map(said)).toEqual([["shop-2026 profiles::setProfile 1", "shop-2026 tokens::credit "]]);
            expect.soft(direct.refills).toEqual([]);
            const proposal = supervisorWith(undefined, { service });
            expect.soft(await ended(proposal.supervisor.rolesSend(HOME, "alice", "acme", [propose], acme))).toBe("sent");
            expect.soft(proposal.pushed.map(said)).toEqual([["alice auth-multi::propose 10,11"]]);
            expect.soft(proposal.refills).toEqual([]);
        });
    it("THE CONTROL: in a legacy page's own call the refill is asked for and what it adds leaves with the page's action, as before", async () => {
        const { supervisor, pushed, refills } = supervisorWith(undefined, { service: "vserver" });
        vi.spyOn(window.parent, "postMessage").mockImplementation(() => undefined);
        await supervisor.entry(TOKENS, "page-call-2", { service: "tokens", plugin: "plugin", intf: "api", method: "credit", params: [] } as never);
        expect(pushed.map(said)).toEqual([["alice tokens::credit 5", "alice vserver::refill 8"]]);
        expect(new Set(refills)).toEqual(new Set(["auto-fill-gas-tank"]));
    });

    // FAULT: a send as an entered account that the node refuses because THAT ACCOUNT cannot pay is told to the dock
    // like any other failure (the dock then cannot say why, short of reading the node's words itself); or the code is
    // given for somebody else's fuel, for another refusal, or for the person's own send.
    it("OUT OF FUEL: the node refuses a send as an entered account because that account cannot pay for it: the dock is told so by a code of its own, and nothing else is given that code", async () => {
        const ended = (send: Promise<void>) => send.then(() => ({ sent: true }) as object, (e: unknown) => ({ code: (e as { code?: unknown }).code, message: String((e as Error)?.message ?? e) }));
        const dry = supervisorWith(undefined, undefined, "shop-2026 has insufficient resource balance");
        expect.soft(await ended(dry.supervisor.rolesSend(HOME, "alice", "shop-2026", [save], shop))).toEqual({ code: "out-of-fuel", message: "roles: shop-2026 is out of fuel" });
        expect.soft(dry.pushed).toEqual([]);
        // (Another account's fuel; the words in a longer text; another refusal: the failure as it came, and no code.)
        for (const words of ["alice has insufficient resource balance", "profiles: shop-2026 has insufficient resource balance", "Missing required authority"]) {
            const other = supervisorWith(undefined, undefined, words);
            expect.soft(await ended(other.supervisor.rolesSend(HOME, "alice", "shop-2026", [save], shop)), words).toEqual({ code: undefined, message: words });
        }
        // (THE PERSON'S OWN SEND, a proposal: the person pays for it, and the person's fuel is not the account's.)
        for (const words of ["alice has insufficient resource balance", "acme has insufficient resource balance"]) {
            const own = supervisorWith(undefined, undefined, words);
            expect.soft(await ended(own.supervisor.rolesSend(HOME, "alice", "acme", [propose], acme)), words).toEqual({ code: undefined, message: words });
        }
    });

    it("THE ACCOUNT IS TOLD FOR THAT ONE SEND AND NO LONGER: the next send of the same frame, the person's own, is the person's", async () => {
        const { supervisor, pushed, claims } = supervisorWith();
        await supervisor.rolesSend(HOME, "alice", "shop-2026", [save], shop);
        claims.length = 0;
        await supervisor.rolesSend(HOME, "alice", "acme", [propose], acme);
        expect(pushed.map(said)).toEqual([["shop-2026 profiles::setProfile 1"], ["alice auth-multi::propose 10,11"]]);
        expect(new Set(claims)).toEqual(new Set(["auth-sig for alice"]));
    });
    it("AN APP'S OWN CALL AFTER SUCH A SEND is the person's, and its own: nothing of the send is left for it", async () => {
        const { supervisor, pushed, claims } = supervisorWith();
        await supervisor.rolesSend(HOME, "alice", "shop-2026", [save], shop);
        claims.length = 0;
        vi.spyOn(window.parent, "postMessage").mockImplementation(() => undefined);
        await supervisor.entry(TOKENS, "page-call-1", { service: "tokens", plugin: "plugin", intf: "api", method: "credit", params: [] } as never);
        expect(pushed.map(said)).toEqual([["shop-2026 profiles::setProfile 1"], ["alice tokens::credit 5"]]);
        expect(new Set(claims)).toEqual(new Set(["auth-sig for alice"]));
    });
});
