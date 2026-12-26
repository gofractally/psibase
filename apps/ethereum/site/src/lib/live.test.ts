// The page's live queries against WHAT THE PLUGIN SAYS: the request bytes
// the page's prepared queries make are the very bytes the plugin's own
// tests make for the same text, and the answers read here are bytes the
// plugin wrote in those tests (src/fixtures, kept by
// ../../../client-plugin/tests/page_queries.rs). Nothing is text on the
// way: the real prepared queries are used (src/generated, made when the
// page is built), and the plugin is a stub that hands on the fixture's
// bytes.
import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { batchQuery } from "../generated/batch.pql";
import { mineQuery } from "../generated/mine.pql";
import { publicQuery } from "../generated/public.pql";
import { relayQuery } from "../generated/relay.pql";
import { watchLive } from "./live";
import type { LiveItem, LivePlugin } from "./plugin";

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "../fixtures", `${name}.bin`)));
const hex = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");

/** A plugin that records the live queries opened and lets the test hand them items, end them, and end the session. */
const stub = () => {
    const opened: { query: Uint8Array; onItem: (item: LiveItem) => void; onEnd?: (error?: string) => void; closed: boolean }[] = [];
    const sessions = new Set<() => void>();
    const plugin = {
        live: (query: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void) => {
            const one = { query, onItem, onEnd, closed: false };
            opened.push(one);
            return () => void (one.closed = true);
        },
        onSession: (handler: () => void) => {
            sessions.add(handler);
            return () => void sessions.delete(handler);
        },
    } as unknown as LivePlugin;
    return { plugin, opened, sessionOver: () => [...sessions].forEach((handler) => handler()), sessions };
};
const item = (name: string, block = 30, followed = true): LiveItem => ({ block, pending: false, followed, answer: fixture(name) });

describe("the page's prepared queries and the plugin's own bytes", () => {
    // THE FAULT THIS CATCHES: a query file that is no longer what the plugin's tests prepared (a field renamed on
    // one side, a variable in another order).
    it("makes the request bytes the plugin's tests make for the same query", () => {
        expect(hex(publicQuery.request({}))).toBe(hex(fixture("public.request")));
        expect(hex(mineQuery.request({}))).toBe(hex(fixture("mine.request")));
        expect(hex(batchQuery.request({ nonce: 0n }))).toBe(hex(fixture("batch.request")));
        expect(hex(relayQuery.request({}))).toBe(hex(fixture("relay.request")));
    });

    // THE FAULT THIS CATCHES: an answer read as another record than the plugin packed (the page would draw another
    // field's figure), or a later answer not replacing the one shown.
    it("reads the plugin's answers as the records the page draws, and the next answer replaces the one before", () => {
        const { plugin, opened } = stub();
        let told = 0;
        const shown = watchLive(plugin, "public", publicQuery, {}, null, () => void told++);
        expect(shown.read().data).toBeUndefined();
        opened[0].onItem(item("public.answer"));
        expect(shown.read().data?.bridge).toEqual({
            chainId: 1337n,
            vault: "00000000000000000000000000000000000000aa",
            paused: false,
            feeBps: 10,
            publisherBps: 5000,
            nextFeeBps: 10,
            nextPublisherBps: 5000,
            nextFeeAt: 0n,
            withdrawalFee: 1000n,
            batchSize: 1,
            treasury: "treasury",
            signers: [
                { index: 0, provider: "sigone", address: "11".repeat(20) },
                { index: 1, provider: "sigtwo", address: "22".repeat(20) },
                { index: 2, provider: "sigtri", address: "33".repeat(20) },
            ],
            batch: null,
        });
        // The bridge's coins, each as the plugin says it: ETH, and a coin nobody has named, by its token's number beside its contract's bytes.
        expect(shown.read().data?.coins).toEqual([
            { token: 7, name: null, label: "eth", contract: new Uint8Array(0), places: 8, reserve: 1_000_000n, locked: 0n, withdrawalFee: 1000n, said: null },
            { token: 9, name: null, label: "eth.#9", contract: new Uint8Array(20).fill(0xc0), places: 6, reserve: 0n, locked: 0n, withdrawalFee: 0n, said: null },
        ]);
        expect(shown.read().data?.batches).toEqual([]);
        expect([shown.read().block, shown.read().followed, shown.read().error]).toEqual([30, true, undefined]);
        opened[0].onItem(item("public.signed.answer", 51));
        expect(shown.read().data?.batches).toEqual([{ nonce: 0n, status: 0, gathered: 3, sums: [{ coin: { label: "eth", places: 8 }, total: 800_000n }], block: "" }]);
        expect([shown.read().data?.coins?.[0].locked, shown.read().data?.bridge?.batch, shown.read().block]).toEqual([801_000n, 0n, 51]);
        expect(told).toBe(2);
        shown.stop();

        const own = watchLive(plugin, "mine", mineQuery, {}, "alicesmith", () => undefined);
        opened[1].onItem(item("mine.in-batch.answer"));
        expect(own.read().data).toEqual({
            user: "alicesmith",
            mine: {
                held: [
                    { coin: { token: 7, name: null, label: "eth", contract: new Uint8Array(0), places: 8, said: null }, amount: 198_000n },
                    { coin: { token: 9, name: null, label: "eth.#9", contract: new Uint8Array(20).fill(0xc0), places: 6, said: null }, amount: 0n },
                ],
                deposits: [{ id: 1n, coin: { label: "eth", places: 8 }, amount: 1_000_000n, credited: 999_000n }],
                withdrawals: [
                    { id: 1n, coin: { label: "eth", places: 8 }, address: "ffcf8fdee72ac11b5c542428b35eef5769c409f0", amount: 800_000n, fee: 1000n, status: 1, batch: 0n, canCancel: false, pending: false },
                ],
                kept: [],
            },
        });
        own.stop();
    });

    // THE FAULT THIS CATCHES: two screens that show the same thing asking the plugin twice, or a query left open
    // when nobody shows it any more.
    it("keeps one open query for all who show it, and lets go of it with the last of them", () => {
        const { plugin, opened, sessions } = stub();
        const told = [0, 0];
        const first = watchLive(plugin, "public", publicQuery, {}, null, () => void told[0]++);
        const second = watchLive(plugin, "public", publicQuery, {}, null, () => void told[1]++);
        expect(opened.length).toBe(1);
        opened[0].onItem(item("public.answer"));
        expect(told).toEqual([1, 1]);
        expect(second.read().data).toBe(first.read().data);
        first.stop();
        expect(opened[0].closed).toBe(false);
        opened[0].onItem(item("public.waiting.answer"));
        expect(told).toEqual([1, 2]);
        second.stop();
        expect(opened[0].closed).toBe(true);
        expect(sessions.size).toBe(0);
        // Another account's, or other variables: another query.
        const a = watchLive(plugin, "batch", batchQuery, { nonce: 0n }, null, () => undefined);
        const b = watchLive(plugin, "batch", batchQuery, { nonce: 7n }, null, () => undefined);
        expect(opened.length).toBe(3);
        a.stop();
        b.stop();
    });

    // THE FAULT THIS CATCHES: one account's figures shown under another's name (the app was entered as another
    // account in another tab, and the plugin answers for that one).
    it("shows nobody an answer that names another account than the page shows", () => {
        const { plugin, opened } = stub();
        const own = watchLive(plugin, "mine", mineQuery, {}, "bob", () => undefined);
        opened[0].onItem(item("mine.credited.answer"));
        expect([own.read().data, own.read().error]).toEqual([undefined, undefined]);
        own.stop();
    });

    // THE FAULTS THIS CATCHES: a bridge that is not set up read as "could not be read" (or the other way round); a
    // failed read shown as an empty page with no reason.
    it("tells a bridge that is not set up from one that could not be read", () => {
        const { plugin, opened } = stub();
        const none = watchLive(plugin, "public", publicQuery, {}, null, () => undefined);
        opened[0].onItem(item("public.not-set-up.answer", 30, false));
        expect([none.read().data?.bridge, none.read().error, none.read().followed]).toEqual([null, undefined, false]);
        opened[0].onItem(item("public.failed.answer"));
        expect(none.read().data?.bridge).toBeNull();
        expect(none.read().error).toContain("the node is not answering");
        none.stop();
    });

    // THE FAULTS THIS CATCHES: a query that ended left as a wait with nothing to press; "Read again" that reads
    // nothing; what was read of one session shown in the next.
    it("says why a query ended, opens it anew when asked to, and when the session it was asked of is over", () => {
        const { plugin, opened, sessionOver } = stub();
        const relay = watchLive(plugin, "relay", relayQuery, {}, null, () => undefined);
        opened[0].onItem(item("relay.answer"));
        expect(relay.read().data?.relay?.slot).toBe(9010n);
        opened[0].onEnd?.("the supervisor was closed");
        expect([relay.read().data, relay.read().error]).toEqual([undefined, "the supervisor was closed"]);
        opened[0].onEnd?.();
        expect(relay.read().error).toBe("The bridge stopped answering.");
        relay.retry();
        expect(opened.length).toBe(2);
        expect([relay.read().data, relay.read().error]).toEqual([undefined, undefined]);
        opened[1].onItem(item("relay.not-current.answer"));
        expect(relay.read().data?.relay?.current).toBe(false);
        sessionOver();
        expect(opened.length).toBe(3);
        expect(opened[1].closed).toBe(true);
        expect(relay.read().data).toBeUndefined();
        relay.stop();
        expect(opened[2].closed).toBe(true);
    });
});
