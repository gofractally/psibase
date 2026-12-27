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

    it("passes arbitrary keys in one binary notification", () => {
        const message = { table, keys: [key, new Uint8Array(), Uint8Array.of(255, 128, 0)] };
        expect(tableWire.changed.decode(tableWire.changed.encode(message))).toEqual(message);
    });
});
