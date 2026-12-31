// @vitest-environment node
// WHAT A PLUGIN IS HANDED OF ITS OWN ACTIONS' ANSWERS, as the host answers the broker's `submit` (host.ts; ./answers.ts):
// the real host, THE REAL CHECK (consent.ts) and the real publication suffix (publications.ts). Whoever signs and
// pushes is stood in for: it records the transaction it was handed and says what each action of it answered.
//
// THE BROKER'S SUBMIT IS MADE BY HAND HERE (the one packed record the broker hands out for it, rust/psibase_broker;
// ../test/handed-out.ts writes it): `own`, the places of the actions the submitting plugin itself added, is written
// as the member is specified; no broker that says it was run. WHAT THE HOST ANSWERS is the packed `Applied`, read
// strictly: the members the record has, each answer's bytes as hex text.
// (THE TRANSACTION'S ID is a member of the same record: what the host makes of what whoever signed says of it is
// held in the last group.)
import { describe, expect, it } from "vitest";

import type { AppKeyRequest, AppKeySaid } from "./app-keys";
import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps, type SubmitRequest } from "./host";
import { type WrittenHostCall, appliedOf, handedOut } from "../test/handed-out";
import { channelOf, writtenWith } from "../test/named";

const turns = () => new Promise((r) => setTimeout(r, 5));
const hexOf = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
/** The account's first-contact key as this vault makes it (made up; the check compares bytes): bytes, as the vault answers. */
const FIRST = Uint8Array.of(3, ...new TextEncoder().encode("first this".padEnd(64, ".")));
/** The user's keys in an app as this vault makes them (made up, as above). */
const PLAIN = Uint8Array.of(2, ...new TextEncoder().encode("plain this".padEnd(32, ".")));
const EXTENDED = Uint8Array.of(3, ...new TextEncoder().encode("extended this".padEnd(64, ".")));
/** An action of the pushed transaction, read by its numbers: `service.method`, the host's own written as this file writes it. */
const written = writtenWith("publishAccount");
/** What the action at place `i` of the pushed transaction answered: its place, and what it was. */
const answerOf = (action: { service: bigint; method: bigint }, i: number) => new TextEncoder().encode(`${i} ${written(action)}`);
const said = (i: number, name: string) => hexOf(new TextEncoder().encode(`${i} ${name}`));
/**
 * What the host tells the broker where it hands NO answers: the block as ever, and no member `answers` at all (what
 * the broker reads as none). (A record that has the member with an empty list is not this one: `appliedOf` writes
 * only the members the record has.)
 */
const NONE = { block: { number: 101, id: "" } };

/** `vault`: this browser's vault says the account's keys, so the account's row rides the transaction as the host's own last action. */
const made = (options: { vault?: boolean } = {}) => {
    const world = {
        block: 100,
        /** What whoever pushed says each action answered; undefined: it does not say. */
        answers: ((request: SubmitRequest) => request.actions.map(answerOf)) as (request: SubmitRequest) => unknown,
        /** What whoever signed says the transaction's id is, as it comes; undefined: it does not say. */
        id: undefined as unknown,
    };
    const submitted: SubmitRequest[] = [];
    const answers: { id: number; method: string; json: string }[] = [];
    const rows = new Map<string, string>();
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        tables: {
            get: async (app: string, table: string, key: string) => rows.get(`${app}/${table}/${key}`) ?? null,
            apply: async (app: string, writes: { table: string; key: string; value: string | null }[]) => {
                for (const w of writes) {
                    if (w.value === null) rows.delete(`${app}/${w.table}/${w.key}`);
                    else rows.set(`${app}/${w.table}/${w.key}`, w.value);
                }
                return true;
            },
        },
        ...(options.vault
            ? {
                  appKeys: async (request: AppKeyRequest): Promise<AppKeySaid> => {
                      if (request.op === "ks/account-keys") return { ok: true, value: { firstContact: FIRST } };
                      if (request.op === "ks/app-pub") return { ok: true, value: { key: PLAIN } };
                      if (request.op === "ks/app-xpub") return { ok: true, value: { key: EXTENDED } };
                      // (This vault says the keys and no older roots.)
                      return { ok: false, code: "invalid-input" };
                  },
              }
            : {}),
        submit: async (request: SubmitRequest) => {
            submitted.push({ ...request, actions: request.actions.map((a) => ({ ...a })) });
            world.block += 1;
            const answered = world.answers(request);
            return { block: world.block, floor: world.block, ...(answered === undefined ? {} : { answers: answered }), ...(world.id === undefined ? {} : { id: world.id }) };
        },
        query: async (service: string, _type: string, body: Uint8Array) => {
            const query = new TextDecoder().decode(body);
            const text = (answer: unknown) => new TextEncoder().encode(JSON.stringify(answer));
            if (service !== "key-roots") throw new Error("refused: the node refused the query (400)");
            // The directory has nothing of alice yet: no older roots, no account row.
            if (query.includes("roots(account:")) return text({ data: { roots: { account: "alice", state: "no-roots", roots: null } } });
            return text({ data: { keysOf: [{ account: "alice", state: "no-account", kind: 0, key: "", firstContact: "" }] } });
        },
        now: () => 1_000_000,
        headStamp: async () => world.block,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number }>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, json: string): void;
        applied(id: number, packed: Uint8Array): void;
    };
    // (No broker runs here: everything the host would answer it is recorded.)
    inner.answer = (id, method, json) => void answers.push({ id, method, json });
    inner.applied = (id, packed) => void answers.push({ id, method: "applied", json: JSON.stringify(appliedOf(packed)) });
    let last = 100;
    let roots = 0;
    /**
     * `app`'s plugin, asked by `app`'s own page, submits: the broker's `submit` with these actions (`service.method`)
     * and its record `own` of which of them that plugin added (absent: it does not say). Answers what the host told
     * the broker for that call, and the transaction that was handed on to be signed.
     */
    const submit = async (app: string, actions: string[], own: unknown, extra: Partial<WrittenHostCall> = {}) => {
        const root = ++roots;
        inner.open.set(root, { channel: channelOf({ app, send: () => undefined }), id: 1 });
        const id = ++last;
        const json = JSON.stringify({
            actions: actions.map((name, i) => ({ service: name.split(".")[0], method: name.split(".")[1], data: hexOf(Uint8Array.of(1, 2, i)) })),
            ...(own === undefined ? {} : { own }),
        });
        const before = submitted.length;
        inner.hostCall(handedOut({ id, from: app, app, origin: app, root, own: true, notification: false, confirm: false, method: "submit", json, ...extra }));
        await turns();
        const answer = answers.find((a) => a.id === id);
        const sent = submitted[before];
        return { id, method: answer?.method, value: answer && JSON.parse(answer.json), pushed: sent?.actions.map((a) => written(a)) };
    };
    return { world, answers, submit };
};

describe("the answers a plugin is handed with `Applied` are those of the actions IT added, at the places the broker says", () => {
    it("every action of its own transaction, in order, with the block they are of", async () => {
        const h = made();
        const sent = await h.submit("shop", ["shop.buy", "shop.pay"], [0, 1]);
        expect([sent.pushed, sent.method, sent.value]).toEqual([["shop.buy", "shop.pay"], "applied", { block: { number: 101, id: "" }, answers: [said(0, "shop.buy"), said(1, "shop.pay")] }]);
    });

    it("THE OPENER OF A SHARED TRANSACTION is handed its own adds only, in its order, with another app's action standing between them in the pushed transaction", async () => {
        const h = made();
        const sent = await h.submit("bridge", ["bridge.receive", "tokens.transfer", "bridge.settle"], [0, 2], { joined: [{ service: "tokens", how: "once" }] });
        expect([sent.pushed, sent.value.answers]).toEqual([["bridge.receive", "tokens.transfer", "bridge.settle"], [said(0, "bridge.receive"), said(2, "bridge.settle")]]);
    });

    it("A PLUGIN THAT ONLY JOINED IS TOLD NOTHING: the host answers the opener's call and no other, and what the joined action answered is in nothing the host says to anybody", async () => {
        const h = made();
        const sent = await h.submit("bridge", ["bridge.receive", "tokens.transfer", "bridge.settle"], [0, 2], { joined: [{ service: "tokens", how: "once" }] });
        // (Everything the host told the broker in this session, for whichever call: the one answer, and the joined action's bytes nowhere in it.)
        expect([h.answers.map((a) => a.id), JSON.stringify(h.answers).includes(said(1, "tokens.transfer"))]).toEqual([[sent.id], false]);
    });

    it("AN OPENER THAT ADDED NOTHING ITSELF is handed an empty list, and nothing of the action that is there", async () => {
        const h = made();
        const sent = await h.submit("bridge", ["tokens.transfer"], [], { joined: [{ service: "tokens", how: "once" }] });
        expect([sent.pushed, sent.value]).toEqual([["tokens.transfer"], { block: { number: 101, id: "" }, answers: [] }]);
    });

    it("THE HOST'S OWN ACTION SHIFTS NOTHING: the account's row rides the transaction as its last action, and the plugin's entries are its own two", async () => {
        const h = made({ vault: true });
        const sent = await h.submit("shop", ["shop.buy", "shop.pay"], [0, 1]);
        // (The transaction that was pushed has the host's action after the plugin's, and the node answered for all three.)
        expect([sent.pushed, sent.value.answers]).toEqual([["shop.buy", "shop.pay", "key-roots.publishAccount"], [said(0, "shop.buy"), said(1, "shop.pay")]]);
    });

    it("A PLACE THAT IS THE HOST'S OWN ACTION'S names no action of the broker's list: no answers at all", async () => {
        const h = made({ vault: true });
        const sent = await h.submit("shop", ["shop.buy", "shop.pay"], [0, 2]);
        expect([sent.pushed, sent.value]).toEqual([["shop.buy", "shop.pay", "key-roots.publishAccount"], NONE]);
    });

    it("AN ACTION THAT ANSWERED NOTHING is an empty entry, not a missing one", async () => {
        const h = made();
        h.world.answers = (request) => request.actions.map((a, i) => (i === 1 ? new Uint8Array(0) : answerOf(a, i)));
        const sent = await h.submit("shop", ["shop.buy", "shop.note", "shop.pay"], [0, 1, 2]);
        expect(sent.value.answers).toEqual([said(0, "shop.buy"), "", said(2, "shop.pay")]);
    });

    it("A COUNT THAT DOES NOT MATCH the pushed transaction's: no answers at all, never the ones that would fit", async () => {
        const h = made({ vault: true });
        // (As many as the broker handed over, and one fewer than was pushed: the host's own action is the third.)
        h.world.answers = (request) => request.actions.slice(0, 2).map(answerOf);
        const sent = await h.submit("shop", ["shop.buy", "shop.pay"], [0, 1]);
        expect([sent.pushed, sent.value]).toEqual([["shop.buy", "shop.pay", "key-roots.publishAccount"], NONE]);
    });

    it("WHOEVER PUSHED DID NOT SAY (the node's reply carried no answers): none, and the block is said as ever", async () => {
        const h = made();
        h.world.answers = () => undefined;
        const sent = await h.submit("shop", ["shop.buy"], [0]);
        expect(sent.value).toEqual(NONE);
    });

    it.each([undefined, null])("A BROKER THAT DOES NOT SAY which actions the plugin added (`own` %s): none, though the node said every answer", async (own) => {
        const sent = await made().submit("shop", ["shop.buy"], own);
        expect(sent.value).toEqual(NONE);
    });
});

describe("THE TRANSACTION'S ID a plugin is handed with `Applied` is the one whoever signed says, and only where it is one", () => {
    const ID = Uint8Array.from({ length: 32 }, (_, i) => 0xa0 + i);
    const APPLIED = { block: { number: 101, id: "" }, answers: [said(0, "shop.buy")] };

    it("its 32 bytes, as they are, beside the block and the plugin's answers", async () => {
        const h = made();
        h.world.id = ID;
        const sent = await h.submit("shop", ["shop.buy"], [0]);
        expect([sent.method, sent.value]).toEqual(["applied", { id: hexOf(ID), ...APPLIED }]);
    });

    it.each([
        ["nothing is said", undefined],
        ["the id written as text", hexOf(ID)],
        ["31 bytes", ID.slice(1)],
        ["33 bytes", Uint8Array.of(...ID, 1)],
        ["32 numbers that are not bytes", [...ID]],
    ])("WHAT IS NO ID IS NONE (%s): the transaction is applied all the same, and the plugin is told so with its block and its answers, and no id", async (_what, id) => {
        const h = made();
        h.world.id = id;
        const sent = await h.submit("shop", ["shop.buy"], [0]);
        expect([sent.method, sent.value]).toEqual(["applied", APPLIED]);
    });
});
