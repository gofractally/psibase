import { describe, expect, it, vi } from "vitest";

import { bool } from "../../../../../../external/psio/js/src/index";
import { createTableStore, memoryBackend } from "./tables";
import { tableRequest, tableWire } from "./table-wire";

const key = Uint8Array.of(0, 255, 128);
const table = "Table";
const keep = (result: Promise<boolean>) => result;

describe("PSSZ table transport", () => {
    it("distinguishes absent and empty rows, checks exactly the current value, and uses the broker's app", async () => {
        const store = createTableStore("alice", memoryBackend());
        const get = async (app: string) => tableWire.row.decode(
            await tableRequest(store, app, "table_get", tableWire.get.encode({ table, key }), keep),
        );
        const write = async (expect: Uint8Array | null, value: Uint8Array | null) => {
            const body = tableWire.apply.encode({ writes: [{ table, key, check: true, expect, value }] });
            return bool.decode(await tableRequest(store, "mail", "table_apply", body, keep));
        };
        expect(await get("mail")).toBeNull();
        expect(await write(null, new Uint8Array())).toBe(true);
        expect(await get("mail")).toEqual(new Uint8Array());
        expect(await get("chat")).toBeNull();
        expect(await write(null, key)).toBe(false);
        expect(await write(new Uint8Array(), key)).toBe(true);
        expect(await write(key, null)).toBe(true);
        expect(await get("mail")).toBeNull();
    });

    it("rejects text, missing and truncated arguments before starting any write", async () => {
        const store = createTableStore("alice", memoryBackend());
        const apply = vi.spyOn(store, "apply");
        const valid = tableWire.apply.encode({ writes: [{ table, key, value: key, check: true, expect: null }] });
        for (const body of [undefined, new TextEncoder().encode('{"writes":[]}'), valid.slice(0, 7)]) {
            await expect(tableRequest(store, "mail", "table_apply", body, keep)).rejects.toThrow();
        }
        expect(apply).not.toHaveBeenCalled();
    });

    it("borrows point, page and write bytes until the store takes its snapshot", async () => {
        const store = createTableStore("alice", memoryBackend());
        const get = vi.spyOn(store, "get");
        const range = vi.spyOn(store, "range");
        const apply = vi.spyOn(store, "apply");
        const args = tableWire.get.encode({ table, key });
        await tableRequest(store, "app", "table_get", args, keep);
        expect(get.mock.calls[0][2].buffer).toBe(args.buffer);
        const change = tableWire.apply.encode({ writes: [{ table, key, value: key, check: false, expect: null }] });
        const writing = tableRequest(store, "app", "table_apply", change, keep);
        const first = apply.mock.calls[0][1][0];
        expect(first.key.buffer).toBe(change.buffer);
        expect(first.value!.buffer).toBe(change.buffer);
        change.fill(0);
        await writing;
        const page = { first: 5, after: new Uint8Array(), before: Uint8Array.of(255), last: null };
        for (const method of ["table_scan", "table_range"]) {
            const body = tableWire.range.encode({ table, page });
            const reply = await tableRequest(store, "app", method, body, keep);
            const captured = range.mock.calls.at(-1)![2];
            expect(captured.after!.buffer).toBe(body.buffer);
            expect(captured.before!.buffer).toBe(body.buffer);
            expect(tableWire.connection.decode(reply).edges).toEqual([{ node: key, cursor: key }]);
        }
    });

    it("reads every write before applying any of them", async () => {
        const store = createTableStore("alice", memoryBackend());
        const apply = vi.spyOn(store, "apply");
        const write = { table, key, value: key, check: true, expect: key };
        const body = tableWire.apply.encode({ writes: [write, write] });
        const check = tableWire.apply.view(body).get("writes").at(1);
        const span = check.bytes;
        const different = tableWire.apply.encode({ writes: [write, { ...write, check: false }] });
        const index = body.findIndex((byte, i) => byte !== different[i]);
        expect(index).toBeGreaterThanOrEqual(span.byteOffset - body.byteOffset);
        body[index] = 2;
        await expect(tableRequest(store, "app", "table_apply", body, keep)).rejects.toThrow();
        expect(apply).not.toHaveBeenCalled();
    });

    it("passes arbitrary keys in one binary notification", () => {
        const message = { table, keys: [key, new Uint8Array(), Uint8Array.of(255, 128, 0)] };
        expect(tableWire.changed.decode(tableWire.changed.encode(message))).toEqual(message);
    });
});
