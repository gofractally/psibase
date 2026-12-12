import { describe, expect, it } from "vitest";

import { PREFERENCES_PATH, preferencesIn, readPreferences } from "./user-preferences";

const hexOf = (text: string) => Array.from(new TextEncoder().encode(text), (b) => b.toString(16).padStart(2, "0")).join("");
const doc = JSON.stringify({ v: 1, at: 5, values: { appearance: "light", favourites: ["forum"], secret: "x" } });

describe("an account's preferences, read for a page at its own address", () => {
    it("ONLY the preferences are told: the rest of the dock's settings is not", () => {
        expect(preferencesIn(doc)).toEqual({ appearance: "light" });
        expect(preferencesIn(JSON.stringify({ v: 1, at: 1, values: { appearance: { x: 1 } } }))).toEqual({});
        expect(preferencesIn("not json")).toBeUndefined();
        expect(preferencesIn(JSON.stringify({ v: 2, values: {} }))).toBeUndefined();
    });

    it("the dock's file of THAT account, opened as the dock's data", async () => {
        const asked: unknown[] = [];
        const got = await readPreferences("alice", {
            file: async (account, path) => (asked.push([account, path]), "c1"),
            open: async (account, app, name, sealed) => (asked.push([account, app, name, sealed]), hexOf(doc)),
        });
        expect(got).toEqual({ appearance: "light" });
        expect(PREFERENCES_PATH).toBe("/apps/home/preferences");
        expect(asked).toEqual([["alice", "/apps/home/preferences"], ["alice", "home", "preferences", "c1"]]);
    });

    it("no file: it keeps none; not fetched, or the vault locked: not now (and the vault is not asked without a file)", async () => {
        let opened = 0;
        const open = async () => (++opened, undefined);
        expect(await readPreferences("alice", { file: async () => null, open })).toEqual({});
        expect(await readPreferences("alice", { file: async () => undefined, open })).toBeUndefined();
        expect(opened).toBe(0);
        expect(await readPreferences("alice", { file: async () => "c1", open })).toBeUndefined();
    });
});
