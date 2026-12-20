// The page's live queries against WHAT THE PLUGIN SAYS: the request bytes
// the page's prepared queries make are the very bytes the plugin's own
// tests make for the same text, and the answers read here are bytes the
// plugin wrote in those tests (src/fixtures, kept by
// ../../client-plugin/tests/page_queries.rs). Nothing is text on the way:
// the REAL prepared queries are used here (by their files: the page's other
// tests play the queries, vitest.config.mts), and the plugin is a stub that
// hands on the fixture's bytes.
import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { fuelQuery } from "../generated/fuel.pql";
import { historyQuery } from "../generated/history.pql";
import { holdingQuery } from "../generated/holding.pql";
import { overviewQuery } from "../generated/overview.pql";
import { quoteQuery } from "../generated/quote.pql";
import { watchLive, written } from "./live";
import type { LiveItem, ResourcesPlugin } from "./plugin";

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "../fixtures", `${name}.bin`)));
const hex = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");

/** A plugin that records the live queries opened and lets the test hand them items. */
const stub = () => {
    const opened: { query: Uint8Array; onItem: (item: LiveItem) => void }[] = [];
    const plugin = {
        call: async () => null,
        live: (query: Uint8Array, onItem: (item: LiveItem) => void) => {
            opened.push({ query, onItem });
            return () => undefined;
        },
        state: () => ({ status: "live", reason: "", user: "alice", service: "vserver", session: 1 }),
        onState: () => () => undefined,
        onSession: () => () => undefined,
    } as unknown as ResourcesPlugin;
    return { plugin, opened };
};
const item = (name: string, block = 41): LiveItem => ({ block, pending: false, followed: true, answer: fixture(name) });

describe("the page's prepared queries and the plugin's own bytes", () => {
    // THE FAULT THIS CATCHES: a query file that is no longer what the plugin's tests prepared (a field renamed on
    // one side), or a 64-bit variable written through a float.
    it("makes the request bytes the plugin's tests make for the same query", () => {
        expect(hex(fuelQuery.request({}))).toBe(hex(fixture("fuel.request")));
        expect(hex(overviewQuery.request({}))).toBe(hex(fixture("overview.request")));
        expect(hex(holdingQuery.request({}))).toBe(hex(fixture("holding.request")));
        expect(hex(historyQuery.request({ count: 20, before: "" }))).toBe(hex(fixture("history.request")));
        expect(hex(quoteQuery.request({ bytes: 9007199254740993n }))).toBe(hex(fixture("quote.request")));
    });

    // THE FAULT THIS CATCHES: an answer read as another record than the plugin packed (the page would draw another
    // field's figure), or a later answer not replacing the one shown.
    it("reads the plugin's answers as the records the page draws, and the next answer replaces the one before", () => {
        const { plugin, opened } = stub();
        let told = 0;
        const fuel = watchLive(plugin, "fuel", fuelQuery, {}, "alice", () => void told++);
        expect(fuel.read().data).toBeUndefined();
        opened[0].onItem(item("fuel.answer"));
        const first = written(fuel.read().data?.fuel) as Record<string, unknown>;
        expect(first).toMatchObject({ enabled: true, token: 1, balance: "48124000", balance_text: "4812.4000", capacity: "50000000", waiting: "125000", waiting_text: "12.5000", threshold_percent: 20 });
        expect(fuel.read().data?.user).toBe("alice");
        expect([fuel.read().block, fuel.read().followed, fuel.read().error]).toEqual([41, true, undefined]);
        // After a transaction the account paid for: the plugin's next answer, with nothing asked.
        opened[0].onItem(item("fuel.after.answer", 42));
        expect((written(fuel.read().data?.fuel) as Record<string, unknown>).balance_text).not.toBe(first.balance_text);
        expect(fuel.read().block).toBe(42);
        expect(told).toBe(2);
        expect(opened.length).toBe(1);
        fuel.stop();

        const overview = watchLive(plugin, "overview", overviewQuery, {}, null, () => undefined);
        opened[1].onItem(item("overview.answer"));
        expect(written(overview.read().data?.overview)).toMatchObject({ billing: true, token_label: "psi", spot_text: "16.8200 psi / MB", block: 40, capacity: 19000000000 });
        overview.stop();

        const holding = watchLive(plugin, "holding", holdingQuery, {}, "alice", () => undefined);
        opened[2].onItem(item("holding.answer"));
        expect(written(holding.read().data?.holding)).toMatchObject({ account: "alice", reserved: 109800000, reserved_text: "109.8 MB", in_use_text: "277.9 MB", history_on: false });
        holding.stop();
    });

    // THE FAULT THIS CATCHES: a field the plugin failed shown as an empty list, or its reason lost.
    it("says a failed field's reason in the plugin's words, with the rest of the answer", () => {
        const { plugin, opened } = stub();
        const history = watchLive(plugin, "history", historyQuery, { count: 20, before: "" }, "alice", () => undefined);
        opened[0].onItem(item("history.failed.answer"));
        expect(history.read().data).toMatchObject({ user: "alice", history: null });
        expect(history.read().error).toContain("the node is not answering");
        history.stop();
    });
});
