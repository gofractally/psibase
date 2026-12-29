// @vitest-environment node
// WHO BILLS, IN THE HOST (host.ts; ./billing.ts): the host names no billing service. For a transaction the broker
// hands out with a fuel prefix, the host's own check (./consent.ts) holds the prefix to the app THE CHAIN names to
// this host, read with the host's own request through the door its other chain reads use.
//
// No broker runs here: the host is handed the broker's host calls as records, and what it would answer is recorded.
// The node is the test's: what it answers each question, and what it was asked. One thing is held by each test; the
// fault it holds off is named over it.
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload, type SubmitRequest } from "./host";
import { NO_ARGUMENTS, accountNumber, packTransfer } from "./transaction";

type Answer = { method: string; value: unknown };
const number = (name: string) => accountNumber(name)!;
const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

/** A refill of alice's fuel as the plugins of `bills` and of the wallet build it: 700 units of token 1. */
const refill = (bills: string) => [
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
/** The broker's `submit` body for a page of `shop`: what leads, then the shop's own action. */
const body = (lead: { service: string; method: string; data: string }[]) => ({ actions: [...lead, { service: "shop", method: "buy", data: "01" }], evidence: null, evidence_by: null });

/**
 * A host for alice with a page of `shop` open at its own address. THE NODE: `world.bills` is what `transact` answers
 * to who bills (a body; "refused": the request fails, as a 401 does); the app `meter` says the billing token is 1; the
 * token service says alice's first fuel with `meter` was 1000 units. `asked`: every question, as `<service> <text>`.
 * `rows`: every row of a plugin's table the host read, as `<app> <table> <key>` (the device keeps none).
 */
const made = (world: { bills: unknown }) => {
    const asked: string[] = [];
    const rows: string[] = [];
    const submitted: SubmitRequest[] = [];
    const answers = new Map<number, Answer>();
    const waiting = new Map<number, (answer: Answer) => void>();
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        session: 3,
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
        tables: { get: async (app: string, table: string, key: string) => (rows.push(`${app} ${table} ${key}`), null) },
        headStamp: async () => 12,
        now: () => 1_800_000_000_000,
        setTimeout: () => ({}),
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number }>;
        channels: Set<Channel>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, json: string): void;
        pendingKeys: unknown;
    };
    inner.answer = (id, method, json) => {
        const answer = { method, value: JSON.parse(json) as unknown };
        answers.set(id, answer);
        waiting.get(id)?.(answer);
    };
    // (Nothing waits to be published with these transactions.)
    inner.pendingKeys = { suffix: async () => ({ actions: [], account: false, carrier: "" }), applied: () => undefined, failed: async () => undefined };
    const channel: Channel = { app: "shop", page: true, send: (_: Payload) => undefined };
    inner.channels.add(channel);
    let last = 100;
    /** The shop's page calls its plugin (`root`), and the broker hands out the transaction that call made: `fuel` actions lead it. */
    const send = (lead: ReturnType<typeof refill>, fuel = lead.length) => {
        const root = ++last;
        const id = ++last;
        inner.open.set(root, { channel, id: root });
        inner.hostCall({ id, from: "shop", app: "shop", origin: "shop", root, own: true, method: "submit", json: JSON.stringify(body(lead)), notification: false, confirm: false, under: null, joined: [], fuel } as unknown as HostCall);
        return new Promise<Answer>((resolve) => (answers.has(id) ? resolve(answers.get(id)!) : void waiting.set(id, resolve)));
    };
    const whoBillsAsked = () => asked.filter((a) => a.endsWith("query { billingService }"));
    return { send, asked, whoBillsAsked, rows, submitted };
};
const OK: Answer = { method: "ok", value: { id: "tx", block: { number: 12, id: "" } } };
const ANOTHERS: Answer = { method: "error", value: "host: an action of another service is not signed for a page of shop unasked" };

describe("WHO BILLS, IN THE HOST: read from the chain by the host itself, for a transaction that comes with a fuel prefix", () => {
    // THE FAULT: the host holds the prefix to a billing service written into it, and asks the chain nothing.
    it("THE CHAIN NAMES AN APP: a refill built for that app passes the host's check and is handed on with the broker's count; `transact` is asked, once for the host's life", async () => {
        const h = made({ bills: { data: { billingService: "meter" } } });
        expect(await h.send(refill("meter"))).toEqual(OK);
        expect([h.submitted.length, h.submitted[0].fuel, h.submitted[0].actions.map((a) => a.service)]).toEqual([1, 2, ["tokens", "meter", "shop"]]);
        expect(h.asked[0]).toBe("transact query { billingService }");
        expect(await h.send(refill("meter"))).toEqual(OK);
        expect([h.submitted.length, h.whoBillsAsked().length]).toEqual([2, 1]);
    });
    // THE FAULT: a refill is whatever leads with the two methods: the shape is held to the app the prefix itself names.
    it("a refill built for another app than the chain names is refused by the host, and nothing is handed on", async () => {
        const h = made({ bills: { data: { billingService: "meter" } } });
        expect(await h.send(refill("ledger"))).toEqual({ method: "error", value: "fuel: fuel action 2 is not meter.refresh_res" });
        expect(h.submitted).toEqual([]);
    });
    // THE FAULT: the person's setting is read from the table of a service written into the host, or asked of one.
    it("the person's setting is the row THE NAMED APP's plugin keeps on this device, and the billing token is asked of that app", async () => {
        const h = made({ bills: { data: { billingService: "meter" } } });
        await h.send(refill("meter"));
        expect([h.rows, h.asked.slice(1).map((a) => a.split(" ")[0])]).toEqual([["meter AutoFill 00"], ["meter", "tokens"]]);
    });
    // THE FAULT: "nobody bills" is asked for again at every transaction; or a prefix is passed where nobody bills.
    it("THE CHAIN SAYS NOBODY BILLS: what leads is another service's action, nothing is handed on, and that answer is kept", async () => {
        const h = made({ bills: { data: { billingService: null } } });
        expect([await h.send(refill("meter")), await h.send(refill("meter"))]).toEqual([ANOTHERS, ANOTHERS]);
        expect([h.submitted.length, h.whoBillsAsked().length, h.rows]).toEqual([0, 1, []]);
    });
    // THE FAULT: a read that failed is kept as "nobody bills" for the host's life (or taken for an app): the refill never returns.
    it("THE READ FAILS, THEN ANSWERS: refused by the node, what leads is another service's action and nothing is handed on; the next transaction asks again and is handed on", async () => {
        const world = { bills: "refused" as unknown };
        const h = made(world);
        expect(await h.send(refill("meter"))).toEqual(ANOTHERS);
        expect([h.submitted.length, h.whoBillsAsked().length]).toEqual([0, 1]);
        world.bills = { data: { billingService: "meter" } };
        expect(await h.send(refill("meter"))).toEqual(OK);
        expect([h.submitted.length, h.whoBillsAsked().length]).toEqual([1, 2]);
    });
    // THE FAULT: the chain is asked who bills for every transaction, refill or none.
    it("a transaction with no prefix asks nobody who bills", async () => {
        const h = made({ bills: { data: { billingService: "meter" } } });
        expect(await h.send([])).toEqual(OK);
        expect(h.asked).toEqual([]);
    });
});
