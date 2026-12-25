// @vitest-environment node
// A PLUGIN PAGES ONE OF ITS KEPT TABLES PAST THE FIRST PAGE (host.ts `table_range`; the store: tables.ts `pageOf`;
// gofractally/psibase#3279).
//
// The cursor of a row is its key in hex, as the store has it; a plugin hands back the cursor of the last row it was
// given to ask for the rows after it (rust/psibase_client_plugin/src/page.rs `Page::after`). The broker writes a
// key's bytes as UPPER-CASE hex in the call it hands the host (rust/psibase_broker/src/reflect.rs: psio's IJson), so
// a key that has a letter digit (A to F) is kept, and handed back as a cursor, in upper case. A cursor is a key's
// hex in either case, as the terminal host takes it (page.rs `key_of`), and names a place among the keys by their
// bytes.
//
// The broker here is a stand-in; the store is the real one, over rows in memory.
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
import { ClientHost, type HostDeps } from "./host";
import { memorySubscribed } from "./subscribed";
import { type Connection, createTableStore, memoryBackend } from "./tables";

/** A smallest client plugin (wasm-module.test.ts): memory, alloc, deliver, schema, _initialize. */
const smallest = (): Uint8Array => {
    const text = (s: string) => [s.length, ...new TextEncoder().encode(s)];
    const section = (id: number, body: number[]) => [id, body.length, ...body];
    const exported = (name: string, kind: number, index: number) => [...text(name), kind, index];
    const exports = [exported("memory", 2, 0), exported("alloc", 0, 1), exported("deliver", 0, 2), exported("schema", 0, 3), exported("_initialize", 0, 4)];
    return Uint8Array.from([
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        ...section(1, [4, 0x60, 0, 1, 0x7f, 0x60, 1, 0x7f, 1, 0x7f, 0x60, 2, 0x7f, 0x7f, 0, 0x60, 0, 0]),
        ...section(3, [5, 0, 1, 2, 1, 3]),
        ...section(5, [1, 0, 1]),
        ...section(7, [exports.length, ...exports.flat()]),
        ...section(10, [5, ...[4, 0, 0x41, 1, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b]]),
    ]);
};

/**
 * A host whose plugin of `contacts` keeps two rows of its table `Contact`, under the keys B0B0 and CA01 as the
 * broker writes them. `page`: the plugin asks for one row after `after`, as the broker hands the call on; what it is
 * answered (a refusal with its words).
 */
const kept = async () => {
    const nothing = { log: [], outside: [], hostCalls: [], nextDeadline: 0 };
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        session: 1,
        token: () => "the-token",
        subscribed: memorySubscribed(),
        loadPlugin: async () => new WebAssembly.Module(smallest() as BufferSource),
        tables: createTableStore("alice", memoryBackend()),
        now: () => 1_000,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const replies = new Map<number, [string, unknown]>();
    const inner = host as unknown as { start(): Promise<void>; broker: unknown; hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
    inner.start = async () => void (inner.broker = { listen: () => undefined, addPlugin: () => nothing, setFuelApp: () => undefined });
    inner.answer = (id, method, json) => void replies.set(id, [method, JSON.parse(json)]);
    await host.plugin("contacts");
    let last = 100;
    const call = async (method: string, args: unknown) => {
        const id = ++last;
        inner.hostCall({ id, from: "contacts", app: "contacts", origin: "contacts", root: 0, notification: false, confirm: false, method, json: JSON.stringify(args) } as unknown as HostCall);
        const deadline = Date.now() + 5000;
        while (!replies.has(id)) {
            if (Date.now() > deadline) throw new Error(`never: the answer to ${method}`);
            await new Promise((r) => setTimeout(r, 1));
        }
        return replies.get(id)!;
    };
    const row = (key: string, value: string) => ({ table: "Contact", key, value, check: false, expect: null });
    await call("table_apply", { writes: [row("B0B0", "11"), row("CA01", "22")], buckets: [{ table: "Contact", bucket: "shared" }] });
    const page = async (after: string | null) => {
        const [said, answer] = (await call("table_range", { table: "Contact", page: { first: 1, after, last: null, before: null }, bucket: "shared" })) as [string, Connection | string];
        return typeof answer === "string" ? { said, words: answer } : { said, rows: answer.edges.map((edge) => edge.node), cursor: answer.pageInfo.endCursor };
    };
    /** The rows of a page, and whether it says there are rows before it and after it. */
    const around = async (asked: { first: number | null; after: string | null; last: number | null; before: string | null }) => {
        const [, answer] = (await call("table_range", { table: "Contact", page: asked, bucket: "shared" })) as [string, Connection];
        return { rows: answer.edges.map((edge) => edge.node), before: answer.pageInfo.hasPreviousPage, after: answer.pageInfo.hasNextPage };
    };
    return { page, around };
};

describe("a kept table read past its first page, where the keys have a letter digit", () => {
    it("the second page is given for the cursor the first page handed out, which is the key as kept", async () => {
        const table = await kept();
        const one = await table.page(null);
        expect([one, await table.page(one.cursor ?? null)]).toEqual([
            { said: "ok", rows: ["11"], cursor: "B0B0" },
            { said: "ok", rows: ["22"], cursor: "CA01" },
        ]);
    });

    it("a cursor in the other case names the same place: the row after it, not the first row and not none", async () => {
        const table = await kept();
        expect(await table.page("b0b0")).toEqual({ said: "ok", rows: ["22"], cursor: "CA01" });
    });

    it("whether there are rows before and after a page goes by the keys' bytes too", async () => {
        const table = await kept();
        // After a cursor below every key: both rows follow it, and none is before it.
        expect(await table.around({ first: 2, after: "a000", last: null, before: null })).toEqual({ rows: ["11", "22"], before: false, after: false });
        // Before the last key, in the other case: the row before it, and one is after.
        expect(await table.around({ first: null, after: null, last: 1, before: "ca01" })).toEqual({ rows: ["11"], before: false, after: true });
    });
});
