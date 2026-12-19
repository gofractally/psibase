// @vitest-environment node
// WHAT ACCOUNTS ARE CALLED: a plugin's host calls `account_names` and `account_of` (host.ts), answered from
// Accounts through the host's own resolver (pql.ts, shared-ui/lib/account-resolver.ts), with what was read
// kept APART FOR EACH ASKING APP. The cases are the vector file every host reads
// (rust/psibase_client_plugin/tests/data/host-account-names.json: the Rust rule, the played host and the
// terminal's driver run the same file), driven here as the broker drives the host: a host call stamped with
// the asking app, numbers as strings of digits, the answer as the JSON the broker packs. The node is played:
// it answers `accountNames` from the rows a case gives it, and every request to it is counted.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { accountName, accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { MAX_ACCOUNT_NAMES, NAMES_KEPT, accountResolver } from "../../../../../shared-ui/lib/account-resolver";
import type { HostCall } from "./broker";
import { ClientHost, type HostDeps, UNKNOWN_METHOD } from "./host";
import { GRAPHQL, createPql } from "./pql";
import { memorySubscribed } from "./subscribed";

type Step = {
    node?: { number: string; said: string | null }[];
    app?: string;
    names?: string[];
    of?: string;
    asked?: string[][];
    answer?: string[];
    refused?: boolean;
    found?: boolean;
    number?: string;
};
type Vectors = { names: { spelling: string; number: string; text: string; hashed: boolean }[]; cases: { name: string; steps: Step[] }[] };
const vectors = JSON.parse(
    readFileSync(resolve(import.meta.dirname, "../../../../../../rust/psibase_client_plugin/tests/data/host-account-names.json"), "utf8"),
) as Vectors;

const bytes = (text: string) => new TextEncoder().encode(text);
const turns = () => new Promise((r) => setTimeout(r, 0));

/** A host over a played node. `names` false: a host made without the two calls. */
const made = (names = true) => {
    /** What the node answers for a number (`accountNames`' entry); none: no row. */
    const rows = new Map<bigint, string>();
    /** Every request the node was made: the numbers asked, in digits; and the block each was asked at. */
    const asked: string[][] = [];
    const floors: (number | undefined)[] = [];
    const node = { fails: undefined as string | undefined, says: undefined as unknown };
    const pql = createPql({
        schema: async () => undefined,
        post: async (app, contentType, body, _tellRefused, block) => {
            // Nothing but the stored spellings is read, of Accounts, in the one query.
            expect([app, contentType]).toEqual(["accounts", GRAPHQL]);
            const query = new TextDecoder().decode(body);
            const list = JSON.parse(query.slice(query.indexOf("["), query.lastIndexOf("]") + 1)) as string[];
            expect(query).toBe(`{ accountNames(accountNames:${JSON.stringify(list)}) }`);
            const ids = list.map(accountNumberFromString);
            // (Each number is asked by its own text, which reads back to it.)
            expect(ids.map(accountName)).toEqual(list);
            asked.push(ids.map(String));
            floors.push(block);
            if (node.fails) throw new Error(node.fails);
            return { body: bytes(JSON.stringify(node.says ?? { data: { accountNames: ids.map((id) => rows.get(id) ?? null) } })), block: 0 };
        },
    });
    const replies: { id: number; method: string; json: string }[] = [];
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        subscribed: memorySubscribed(),
        ...(names ? { pql } : { pql: { compile: pql.compile, forget: pql.forget, resetNames: pql.resetNames, displayAccounts: pql.displayAccounts } }),
        now: () => 0,
        setTimeout: (run: () => void) => queueMicrotask(run),
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as { hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
    inner.answer = (id, method, json) => void replies.push({ id, method, json });
    let last = 100;
    /** `app`'s plugin asks the host, as the broker hands the call on; its answer. */
    const call = async (app: string, method: string, args: unknown, notification = false) => {
        const id = ++last;
        inner.hostCall({ id, from: app, app, origin: app, root: 0, own: false, notification, confirm: false, method, json: JSON.stringify(args) } as HostCall);
        for (let i = 0; i < 50 && !replies.some((reply) => reply.id === id); ++i) await turns();
        const reply = replies.find((one) => one.id === id);
        return reply && { method: reply.method, value: JSON.parse(reply.json) as unknown };
    };
    return { host, pql, rows, asked, floors, node, call, replies };
};

describe("a plugin's account_names and account_of (host.ts), by the vectors every host reads", () => {
    it("the file's numbers and texts are this host's coder's", () => {
        expect(vectors.names.length).toBeGreaterThanOrEqual(9);
        for (const row of vectors.names) {
            expect(accountNumberFromString(row.spelling).toString(), row.spelling).toBe(row.number);
            expect(accountName(BigInt(row.number)), row.spelling).toBe(row.text);
            expect(BigInt(row.number) >> 63n === 1n, row.spelling).toBe(row.hashed);
        }
    });

    expect(vectors.cases.length).toBeGreaterThanOrEqual(10);
    for (const one of vectors.cases) {
        it(one.name, async () => {
            const h = made();
            let calls = 0;
            for (const [at, step] of one.steps.entries()) {
                const what = `step ${at}`;
                if (step.node) {
                    for (const row of step.node) {
                        if (row.said === null) h.rows.delete(BigInt(row.number));
                        else h.rows.set(BigInt(row.number), row.said);
                    }
                    continue;
                }
                ++calls;
                h.asked.length = 0;
                if (step.names) {
                    const reply = await h.call(step.app!, "account_names", { numbers: step.names });
                    if (step.refused) {
                        // A plain failure of the host's, not "no such method" (which says the host has no such call).
                        expect(reply?.method, what).toBe("error");
                        expect(String(reply?.value), what).toMatch(/^host: at most 64 accounts are named at once: 65 were asked$/);
                    } else expect(reply, what).toEqual({ method: "ok", value: step.answer });
                } else {
                    const reply = await h.call(step.app!, "account_of", { spelling: step.of });
                    // The number in digits, as the broker reads 64 bits; none: null.
                    expect(reply, what).toEqual({ method: "ok", value: step.found ? step.number : null });
                }
                expect(h.asked, `${what}: what the node was asked`).toEqual(step.asked);
            }
            expect(calls).toBeGreaterThan(0);
        });
    }
});

describe("a plugin's account_names and account_of (host.ts)", () => {
    const long = accountNumberFromString("a-very-long-account-name");
    const other = accountNumberFromString("another-long-name-12345");

    it("the read rides at the floor of what the plugin's read is for, as every read does", async () => {
        const h = made();
        h.rows.set(long, "a-very-long-account-name");
        await h.call("tokens", "account_names", { numbers: [String(long)] });
        expect(h.floors).toEqual([0]);
        // The user's own transaction was applied in block 77 a moment ago: the next reads are of that block or later.
        h.host.notBelow(77);
        await h.call("tokens", "account_names", { numbers: [String(other)] });
        await h.call("tokens", "account_of", { spelling: "a-very-long-account-name" });
        expect(h.floors).toEqual([0, 77, 77]);
    });

    it("a node that cannot be read fails the call in the node's words and nothing is kept; a miss is not an error", async () => {
        const h = made();
        h.rows.set(long, "a-very-long-account-name");
        h.node.fails = "not-signed-in: the network no longer takes this sign-in";
        expect(await h.call("tokens", "account_names", { numbers: [String(long)] })).toEqual({ method: "error", value: h.node.fails });
        expect(await h.call("tokens", "account_of", { spelling: "a-very-long-account-name" })).toEqual({ method: "error", value: h.node.fails });
        h.node.fails = undefined;
        // An answer that is not one entry for each number asked (a refusal in GraphQL's own form; a list too long).
        for (const says of [{ errors: [{ message: "no" }] }, { data: { accountNames: ["a-very-long-account-name", null] } }, { data: { accountNames: "a-very-long-account-name" } }]) {
            h.node.says = says;
            expect((await h.call("tokens", "account_names", { numbers: [String(long)] }))?.method).toBe("error");
            expect((await h.call("tokens", "account_of", { spelling: "a-very-long-account-name" }))?.method).toBe("error");
        }
        h.node.says = undefined;
        h.asked.length = 0;
        expect(await h.call("tokens", "account_names", { numbers: [String(long)] })).toEqual({ method: "ok", value: ["a-very-long-account-name"] });
        expect(h.asked).toEqual([[String(long)]]);
    });

    it("arguments that are no numbers are refused and nothing is asked; a notification is answered nothing", async () => {
        const h = made();
        for (const numbers of [["alice"], ["-1"], ["18446744073709551616"], [1.5], [null], "7", undefined, [String(long), "0x10"]]) {
            const reply = await h.call("tokens", "account_names", { numbers });
            expect(reply, JSON.stringify(numbers)).toEqual({ method: "error", value: "host: account_names: unreadable arguments" });
        }
        expect(await h.call("tokens", "account_of", { spelling: 7 })).toEqual({ method: "error", value: "host: account_of: unreadable arguments" });
        expect(await h.call("tokens", "account_of", {})).toEqual({ method: "error", value: "host: account_of: unreadable arguments" });
        // The largest number there is, and a number written as a JSON number that fits.
        expect(await h.call("tokens", "account_names", { numbers: ["18446744073709551615", 0] })).toMatchObject({ method: "ok" });
        expect(h.asked).toEqual([[String((1n << 64n) - 256n)]]);
        h.asked.length = 0;
        expect(await h.call("tokens", "account_names", { numbers: [String(long)] }, true)).toBeUndefined();
        expect(await h.call("tokens", "account_of", { spelling: "alice" }, true)).toBeUndefined();
        expect(h.asked).toEqual([]);
    });

    it("a host made without them answers `no such method`, the form a plugin falls back on", async () => {
        const h = made(false);
        expect(await h.call("tokens", "account_names", { numbers: [String(long)] })).toEqual({ method: "error", value: `${UNKNOWN_METHOD}account_names` });
        expect(await h.call("tokens", "account_of", { spelling: "alice" })).toEqual({ method: "error", value: `${UNKNOWN_METHOD}account_of` });
        expect(h.asked).toEqual([]);
    });

    it("a fork drops every app's names: the next asking reads again", async () => {
        const h = made();
        h.rows.set(long, "a-very-long-account-name");
        await h.call("tokens", "account_names", { numbers: [String(long)] });
        await h.call("tokens", "account_names", { numbers: [String(long)] });
        expect(h.asked).toHaveLength(1);
        h.pql.resetNames();
        await h.call("tokens", "account_names", { numbers: [String(long)] });
        expect(h.asked).toHaveLength(2);
    });
});

describe("what a resolver keeps (account-resolver.ts)", () => {
    it("is bounded, the oldest going first, and a batch is answered from what it found when it was asked", async () => {
        expect([MAX_ACCOUNT_NAMES, NAMES_KEPT]).toEqual([64, 2048]);
        const name = (i: number) => `kept-account-number-${String(i).padStart(4, "0")}`;
        const id = (i: number) => accountNumberFromString(name(i));
        const spelled = new Map(Array.from({ length: NAMES_KEPT + 1 }, (_, i) => [accountName(id(i)), name(i)]));
        const sizes: number[] = [];
        const resolver = accountResolver(async (query) => {
            const list = JSON.parse(query.slice(query.indexOf("["), query.lastIndexOf("]") + 1)) as string[];
            sizes.push(list.length);
            return list.map((text) => spelled.get(text) ?? null);
        });
        // One more than is kept, 64 at a time.
        for (let from = 0; from <= NAMES_KEPT; from += MAX_ACCOUNT_NAMES) {
            const batch = Array.from({ length: Math.min(MAX_ACCOUNT_NAMES, NAMES_KEPT + 1 - from) }, (_, i) => from + i);
            expect(await resolver.names(batch.map(id))).toEqual(batch.map(name));
        }
        expect(sizes).toEqual([...Array(NAMES_KEPT / MAX_ACCOUNT_NAMES).fill(MAX_ACCOUNT_NAMES), 1]);
        sizes.length = 0;
        // The last learned and the second are still there; the first was dropped for the last, and is read again,
        // which drops the second: the batch that found it there is answered with it all the same.
        expect(await resolver.names([id(NAMES_KEPT), id(1)])).toEqual([name(NAMES_KEPT), name(1)]);
        expect(sizes).toEqual([]);
        expect(await resolver.names([id(1), id(0)])).toEqual([name(1), name(0)]);
        expect(sizes).toEqual([1]);
        expect(await resolver.names([id(1)])).toEqual([name(1)]);
        expect(sizes).toEqual([1, 1]);
    });
});
