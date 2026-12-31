import { runInNewContext } from "node:vm";

import { describe, expect, it } from "vitest";

import { PREFERENCES_PATH, openedByVault, preferencesIn, readPreferences } from "./user-preferences";

const doc = JSON.stringify({ v: 1, at: 5, values: { appearance: "light", favourites: ["forum"], secret: "x" } });
/** The sealed file as the files door hands it: bytes (made up here; no vault opens them in this file). */
const SEALED = Uint8Array.of(0xc1, 0x00, 0xff);

describe("an account's preferences, read for a page at its own address", () => {
    it("ONLY the preferences are told: the rest of the dock's settings is not", () => {
        expect(preferencesIn(doc)).toEqual({ appearance: "light" });
        expect(preferencesIn(JSON.stringify({ v: 1, at: 1, values: { appearance: { x: 1 } } }))).toEqual({});
        expect(preferencesIn("not json")).toBeUndefined();
        expect(preferencesIn(JSON.stringify({ v: 2, values: {} }))).toBeUndefined();
    });

    it("the dock's file of THAT account, opened as the dock's data: THE FILE'S BYTES ARE HANDED ON AS THEY ARE, and the opened bytes are read as the document's text", async () => {
        const asked: unknown[] = [];
        const got = await readPreferences("alice", {
            file: async (account, path) => (asked.push([account, path]), SEALED),
            open: async (account, app, name, sealed) => (asked.push([account, app, name, sealed]), new TextEncoder().encode(doc)),
        });
        expect(got).toEqual({ appearance: "light" });
        expect(PREFERENCES_PATH).toBe("/apps/home/preferences");
        // THE FAULT: the reader hands on a text made of the bytes (their hex), or other bytes than the file's.
        expect(asked).toEqual([["alice", "/apps/home/preferences"], ["alice", "home", "preferences", Uint8Array.of(0xc1, 0x00, 0xff)]]);
    });

    it("no file: it keeps none; not fetched, or the vault locked: not now (and the vault is not asked without a file)", async () => {
        let opened = 0;
        const open = async () => (++opened, undefined);
        expect(await readPreferences("alice", { file: async () => null, open })).toEqual({});
        expect(await readPreferences("alice", { file: async () => undefined, open })).toBeUndefined();
        expect(opened).toBe(0);
        expect(await readPreferences("alice", { file: async () => SEALED, open })).toBeUndefined();
    });

    it("THE VAULT'S FRAME IS HANDED THE FILE'S BYTES, and what it opened is read by what it is: an array of another window and one cut out of a larger buffer by their own bytes; text where bytes belong, and a refusal, are not now", async () => {
        const asked: unknown[] = [];
        const opened = (answer: { ok: boolean; value?: unknown }) => openedByVault(async (request) => (asked.push(request), answer))("alice", "home", "preferences", SEALED);
        const data = new TextEncoder().encode(doc);
        expect(await opened({ ok: true, value: { data } })).toEqual(data);
        expect(asked).toEqual([{ op: "ks/open", account: "alice", app: "home", name: "preferences", sealed: Uint8Array.of(0xc1, 0x00, 0xff) }]);

        const other = runInNewContext(`new Uint8Array(${JSON.stringify(Array.from(data))})`) as Uint8Array;
        // (What makes this a test of anything: this window's `instanceof` does not know the array.)
        expect(other instanceof Uint8Array).toBe(false);
        const read = await opened({ ok: true, value: { data: other } });
        expect(read instanceof Uint8Array).toBe(true);
        expect(read).toEqual(data);

        const whole = new Uint8Array(data.length + 24).fill(0xee);
        whole.set(data, 16);
        const cut = await opened({ ok: true, value: { data: whole.subarray(16, 16 + data.length) } });
        expect(cut).toEqual(data);
        expect(cut?.buffer.byteLength).toBe(data.length);

        const hex = Array.from(data, (b) => b.toString(16).padStart(2, "0")).join("");
        for (const value of [{ data: hex }, { data: doc }, { data: data.buffer }, {}, null]) expect(await opened({ ok: true, value }), JSON.stringify(value)).toBeUndefined();
        expect(await opened({ ok: false, value: { data } })).toBeUndefined();
    });
});
