// @vitest-environment node
// WHO BILLS, ASKED BY THE BROKER (host.ts `who_bills`, `load_fuel`; ./billing.ts): the host names no billing service
// to its broker. It says once that it answers; the broker then asks, when a transaction first comes to its fuel
// step, and is told the chain's answer as this host read it: an app, nobody, or that it could not be read. Where an
// app bills, the broker asks for that app's plugin and the wallet's.
//
// The broker is this test's (what the host said to it is recorded); so is the node (what it answers who bills, and
// what it was asked) and the start of a plugin. One thing is held by each test; the fault it holds off is named over it.
import { afterEach, describe, expect, it, vi } from "vitest";

import { Broker, type HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload, type SubmitRequest } from "./host";
import { NO_ARGUMENTS, accountNumber, packTransfer } from "./transaction";
import { type PluginModule, startPlugin } from "./wasm-module";

vi.mock("./wasm-module", async (original) => ({ ...(await original<typeof import("./wasm-module")>()), startPlugin: vi.fn() }));

/** The smallest module there is: one memory. Only handed about here; `startPlugin` is this test's own. */
const MODULE = new WebAssembly.Module(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 5, 3, 1, 0, 1, 7, 5, 1, 1, 109, 2, 0]));
const empty = { error: null, request: 0, hostCalls: [], outside: [], log: [], nextDeadline: 0 };
type Answer = { method: string; value: unknown };
const number = (name: string) => accountNumber(name)!;
const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

/**
 * A host for `user` (alice; "": nobody is signed in) whose broker was started, with a page of `shop` open. THE NODE:
 * `world.bills` is what `transact` answers to who bills (a body; "refused": the request fails, as a 401 does).
 * `plugins`: the apps that have a client plugin on the node; `fetched`: each app whose plugin's file the node was asked for.
 * WHAT THE BROKER WAS TOLD: `says`, how often that this host answers who bills; `said`, each answer to `who_bills`,
 * the JSON text as the broker is handed it (a name; `""`: nobody; `null`: could not be read); `loaded`, each answer
 * to `load_fuel`; `added`, each plugin added.
 */
const made = async (world: { bills: unknown }, user = "alice", plugins = ["shop", "meter", "ledger", "tokens"]) => {
    const n = { says: 0, said: [] as string[], loaded: [] as boolean[], added: [] as string[] };
    const asked: string[] = [];
    const fetched: string[] = [];
    const log: string[] = [];
    const submitted: SubmitRequest[] = [];
    const answers = new Map<number, Answer>();
    const told: (() => void)[] = [];
    const heard = () => void told.splice(0).forEach((resolve) => resolve());
    const broker = {
        saysWhoBills: () => (n.says++, true),
        whoBills: (json: string) => (n.said.push(json), heard(), empty),
        fuelLoaded: (added: boolean) => (n.loaded.push(added), heard(), empty),
        listsVerifiers: () => undefined,
        loadsPlugins: () => undefined,
        listen: () => undefined,
        addPlugin: (app: string) => (n.added.push(app), empty),
    };
    vi.spyOn(Broker, "start").mockImplementation(async () => broker as unknown as Broker);
    vi.mocked(startPlugin).mockImplementation(async (name: string) => ({ name, contract: 2, schema: () => new Uint8Array(), deliver: () => ({ sent: [], trapped: false }) }) satisfies PluginModule);
    const host = new ClientHost({
        user,
        chain: "c0ffee",
        session: 3,
        token: () => "t",
        broker: async () => MODULE,
        loadPlugin: async (app: string) => (fetched.push(app), plugins.includes(app) ? MODULE : undefined),
        subscribed: { get: async () => false, set: async () => undefined },
        submit: async (request: SubmitRequest) => (submitted.push(request), { id: "tx", block: 12 }),
        query: async (service: string, _type: string, sent: Uint8Array) => {
            const text = new TextDecoder().decode(sent);
            asked.push(`${service} ${text}`);
            const answer =
                text === "query { billingService }"
                    ? service === "transact" && world.bills !== "refused"
                        ? world.bills
                        : undefined
                    : service === "meter" && text.includes("getBillingConfig")
                      ? { data: { getBillingConfig: { enabled: true, token: 1 } } }
                      : service === "tokens" && text.includes("history(")
                        ? { data: { history: { edges: [{ node: { transfer: { tokenId: 1, to: { trustee: "meter", beneficiary: "alice", kind: 31, tag: "0" }, amount: "1000" } } }] } } }
                        : undefined;
            if (answer === undefined) throw new Error("refused: the node refused the request (401)");
            return new TextEncoder().encode(JSON.stringify(answer));
        },
        tables: { get: async () => null },
        headStamp: async () => 12,
        now: () => 1_800_000_000_000,
        setTimeout: () => ({}),
        clearTimeout: () => undefined,
        log: (line: string) => void log.push(line),
    } as unknown as HostDeps);
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number }>;
        channels: Set<Channel>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, json: string): void;
        pendingKeys: unknown;
    };
    const waiting = new Map<number, (answer: Answer) => void>();
    inner.answer = (id, method, json) => {
        const answer = { method, value: JSON.parse(json) as unknown };
        answers.set(id, answer);
        waiting.get(id)?.(answer);
    };
    // (Nothing waits to be published with these transactions.)
    inner.pendingKeys = { suffix: async () => ({ actions: [], account: false, carrier: "" }), applied: () => undefined, failed: async () => undefined };
    const channel: Channel = { app: "shop", page: true, send: (_: Payload) => undefined };
    inner.channels.add(channel);
    // The host's own start, by the road a page's first call takes: the shop's plugin is started, and the broker with it.
    await host.plugin("shop");
    let last = 100;
    const call = (change: Partial<HostCall>) => ({ id: 0, from: "host", app: "", origin: "", root: 0, own: false, json: "{}", notification: true, confirm: false, under: null, joined: [], fuel: 0, ...change }) as unknown as HostCall;
    /** One host call as the BROKER makes it for itself (a notification from "host"), and the host's word to the broker for it. */
    const brokerAsks = (method: string, app = "") => {
        const answered = new Promise<void>((resolve) => void told.push(resolve));
        inner.hostCall(call({ method, app, origin: app, json: app ? JSON.stringify({ app }) : "{}" }));
        return answered;
    };
    /** The same host call sent by THE SHOP'S PLUGIN (the broker stamps its module and app on it): what the plugin is answered. */
    const pluginAsks = (method: string, json: string) => {
        const id = ++last;
        inner.hostCall(call({ id, method, json, from: "shop", app: "shop", origin: "shop", notification: false }));
        return answers.get(id);
    };
    /** The broker hands out a transaction of the shop's page that a refill for `bills` leads. */
    const send = (bills: string) => {
        const root = ++last;
        const id = ++last;
        inner.open.set(root, { channel, id: root });
        const lead = [
            {
                service: "tokens",
                method: "transfer",
                data: hex(
                    packTransfer({
                        token: 1,
                        from: { trustee: number("alice"), beneficiary: number("alice"), kind: 0, tag: 0n },
                        to: { trustee: number(bills), beneficiary: number("alice"), kind: 31, tag: 0n },
                        amount: 700n,
                        memo: "Refilling resource buffer",
                        data: new Uint8Array(0),
                        flags: 0,
                        terms: 0,
                    }),
                ),
            },
            { service: bills, method: "refresh_res", data: hex(NO_ARGUMENTS) },
        ];
        const json = JSON.stringify({ actions: [...lead, { service: "shop", method: "buy", data: "01" }], evidence: null, evidence_by: null });
        inner.hostCall(call({ id, method: "submit", json, from: "shop", app: "shop", origin: "shop", root, own: true, notification: false, fuel: 2 }));
        return new Promise<Answer>((resolve) => (answers.has(id) ? resolve(answers.get(id)!) : void waiting.set(id, resolve)));
    };
    const whoBillsAsked = () => asked.filter((a) => a.endsWith("query { billingService }"));
    return { n, asked, whoBillsAsked, fetched, log, submitted, brokerAsks, pluginAsks, send };
};

afterEach(() => vi.restoreAllMocks());

describe("WHO BILLS, ASKED BY THE BROKER: the host says that it answers, and answers with the chain's word", () => {
    // THE FAULT: the host never says that it answers, so its broker never asks and no transaction gets a refill.
    it("a signed-in person's host says once, at its start, that it answers who bills; the chain is asked nothing yet", async () => {
        const h = await made({ bills: { data: { billingService: "meter" } } });
        expect([h.n.says, h.asked, h.n.said]).toEqual([1, [], []]);
    });
    // THE FAULT: it is said for a visitor too, whose read the node refuses: every transaction's fuel step would wait for it.
    it("with nobody signed in the host does not say it", async () => {
        const h = await made({ bills: { data: { billingService: "meter" } } }, "");
        expect(h.n.says).toBe(0);
    });
    // THE FAULT: the broker is told a billing service written into the host, whatever the chain names.
    it("THE CHAIN NAMES AN APP: the broker is told that app, read from `transact` by the host itself", async () => {
        const h = await made({ bills: { data: { billingService: "meter" } } });
        await h.brokerAsks("who_bills");
        expect([h.n.said, h.asked]).toEqual([['"meter"'], ["transact query { billingService }"]]);
    });
    // THE FAULT: "nobody bills" is told as "could not be read", and the broker asks the host again at every transaction.
    it('THE CHAIN SAYS NOBODY BILLS: the broker is told nobody (""), which it keeps', async () => {
        const h = await made({ bills: { data: { billingService: null } } });
        await h.brokerAsks("who_bills");
        expect(h.n.said).toEqual(['""']);
    });
    // THE FAULT: a read that failed is told as "nobody bills", which the broker keeps for its life: the refill never returns.
    it("THE READ FAILS, THEN ANSWERS: the broker is told it could not be read (null), and the log says so; asked again, the host reads again and tells the app", async () => {
        const world = { bills: "refused" as unknown };
        const h = await made(world);
        await h.brokerAsks("who_bills");
        expect([h.n.said, h.whoBillsAsked().length, h.log]).toEqual([["null"], 1, ["who bills on this network could not be read: this transaction goes on with no refill"]]);
        world.bills = { data: { billingService: "meter" } };
        await h.brokerAsks("who_bills");
        expect([h.n.said, h.whoBillsAsked().length]).toEqual([["null", '"meter"'], 2]);
    });
    // THE FAULT: the answer to the broker and the host's own check each read the chain: two reads where one is this host's reading.
    it("the host's check of the refill goes by the reading the broker was told: the chain is not asked a second time", async () => {
        const h = await made({ bills: { data: { billingService: "meter" } } });
        await h.brokerAsks("who_bills");
        const sent = await h.send("meter");
        expect([sent, h.submitted.length, h.whoBillsAsked().length]).toEqual([{ method: "ok", value: { id: "tx", block: { number: 12, id: "" } } }, 1, 1]);
    });
    // THE FAULT: a plugin has the broker told who bills (its own account, say) by sending the host call itself.
    it("ONLY THE BROKER ASKS: the same host call from a plugin is refused, and the broker is told once, for its own question", async () => {
        const h = await made({ bills: { data: { billingService: "meter" } } });
        expect(h.pluginAsks("who_bills", "{}")).toEqual({ method: "error", value: "host: who_bills: only the broker asks who bills" });
        // (The broker's own question after it: an answer the plugin's call had set going would be told with it.)
        await h.brokerAsks("who_bills");
        expect(h.n.said).toEqual(['"meter"']);
    });
});

describe("THE BILLING APP'S PLUGIN, asked for by the broker (`load_fuel`)", () => {
    // THE FAULT: the plugin of a billing service written into the host is started, whichever app the broker names.
    it("the plugin of THE APP THE BROKER NAMES is started, and the wallet's, and the broker is told they were added", async () => {
        const h = await made({ bills: { data: { billingService: "meter" } } });
        await h.brokerAsks("load_fuel", "meter");
        expect([[...h.n.added].sort(), h.n.loaded]).toEqual([["meter", "shop", "tokens"], [true]]);
    });
    // THE FAULT: the broker is told the plugins were added where the named app has none, and waits for a plugin that never answers.
    it("the named app has no client plugin: the broker is told it cannot be, and the log names the app", async () => {
        const h = await made({ bills: { data: { billingService: "meter" } } }, "alice", ["shop", "tokens"]);
        await h.brokerAsks("load_fuel", "meter");
        expect([h.n.loaded, h.log]).toEqual([[false], ["fuel is not kept up: the client plugin of meter, or the wallet's, could not be loaded"]]);
    });
    // THE FAULT: a plugin has the host start plugins, and tell the broker its fuel step may go on, by sending the host call itself.
    it("ONLY THE BROKER ASKS: the same host call from a plugin is refused, and no plugin's file is asked for", async () => {
        const h = await made({ bills: { data: { billingService: "meter" } } });
        expect(h.pluginAsks("load_fuel", JSON.stringify({ app: "ledger" }))).toEqual({ method: "error", value: "host: load_fuel: only the broker asks for the billing app's plugin" });
        // (A plugin's file is asked for in the same turn as the call that needs it: the shop's own is the only one.)
        expect(h.fetched).toEqual(["shop"]);
    });
});
