// @vitest-environment node
// WHOSE TRANSACTION IT IS where the key is reached (asker.ts, frame.ts `sign`): with two apps' pages in one frame of
// this code (the dock), the app a transaction is checked for is the app whose page's channel asked.
import { describe, expect, it } from "vitest";

import { askerOf } from "./asker";
import { type Claims, type ConsentStores, checkHostTransaction } from "./consent";
import { packTransaction } from "./transaction";

const TOKENS = { channel: { app: "tokens" }, origin: "https://tokens.net.example" };
const SHOP = { channel: { app: "shop" }, origin: "https://shop.net.example" };
const appOf = (origin: string) => new URL(origin).host.split(".")[0];

const act = (service: string) => ({ sender: "alice", service, method: "act", data: Uint8Array.of(1) });
const stores = (entered: Record<string, string>, asked: string[]): ConsentStores => ({
    enteredAs: async (app) => (asked.push(app), entered[app]),
    vouched: async () => false,
    autoFill: async () => ({ ok: false, why: "not asked here" }),
    verifiers: async () => [],
});
/** The frame's check as `sign` makes it: the page is the asker's origin's app. */
const signFor = async (pages: (typeof TOKENS)[], channel: unknown, service: string, entered: Record<string, string>, asked: string[] = []) => {
    const asker = askerOf(pages, channel);
    if (!asker) return "not this frame's";
    const page = appOf(asker.origin);
    const claims: Claims = { chain: "c0ffee", user: "alice", page, opener: page, under: undefined, fuel: 0, confirm: false };
    const result = await checkHostTransaction(packTransaction([act(service)]), claims, stores(entered, asked));
    return result.ok ? `signed for ${page}` : result.why;
};

describe("whose transaction it is, with two apps' pages in one frame", () => {
    for (const pages of [[TOKENS, SHOP], [SHOP, TOKENS]])
        it(`is the app whose channel asked, whichever page was opened first (${pages.map((p) => appOf(p.origin)).join(", ")})`, async () => {
            expect(askerOf(pages, SHOP.channel)).toBe(SHOP);
            expect(askerOf(pages, TOKENS.channel)).toBe(TOKENS);
            // The second app's own action: checked against ITS entry, and no other's is asked.
            const asked: string[] = [];
            expect(await signFor(pages, SHOP.channel, "shop", { shop: "alice" }, asked)).toBe("signed for shop");
            expect(asked).toEqual(["shop"]);
            // Not entered itself: refused, though the other app is entered.
            expect(await signFor(pages, SHOP.channel, "shop", { tokens: "alice" })).toMatch(/^not-signed-in: shop is not entered as alice/);
            // The other app's action, asked for on this app's channel: refused, though both are entered.
            expect(await signFor(pages, SHOP.channel, "tokens", { shop: "alice", tokens: "alice" })).toMatch(/an action of another service is not signed for a page of shop unasked/);
            expect(await signFor(pages, TOKENS.channel, "shop", { shop: "alice", tokens: "alice" })).toMatch(/an action of another service is not signed for a page of tokens unasked/);
        });
    it("a channel no page of this frame opened is nobody's: nothing is signed for it", async () => {
        expect(askerOf([TOKENS, SHOP], { app: "tokens" })).toBeUndefined();
        expect(await signFor([TOKENS, SHOP], { app: "shop" }, "shop", { shop: "alice" })).toBe("not this frame's");
    });
});
