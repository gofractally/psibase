import { describe, expect, it } from "vitest";

import { calledBy, cardOf, cardsOf, categoriesOf, namedOf, pictureOf, searchOf } from "./store";

const card = (account: string, more: Record<string, unknown> = {}) => ({ account, name: "", line: "", category: "", icon: "", banner: "", control: "", added: 0, pre_added: false, published: 0, updated: 0, ...more });
const CANDIDATES = [
    { app: "tokens", name: "Wallet", about: "Your tokens." },
    { app: "contacts", name: "Contacts", about: "Accounts you named." },
    { app: "bridge", name: "Bridge", about: "Another network." },
];

describe("the store's answers, as the dock takes them", () => {
    it("a card is text cut to length, and its picture only the store's own door for that app", () => {
        const got = cardOf(card("forum", { name: "  Forum\n", line: "x".repeat(300), category: "Social", icon: "/listing/forum/icon?v=bafyabc", pre_added: true }));
        expect(got).toEqual({ account: "forum", name: "Forum", line: "x".repeat(100), category: "social", icon: "/listing/forum/icon?v=bafyabc", preAdded: true });
        expect(cardOf(card("Not An Account"))).toBeUndefined();
        for (const icon of ["https://evil.example/x.svg", "//evil.example/x", "/listing/tokens/icon", "/listing/forum/../x", "/listing/forum/icon?v=a&x=1", "javascript:1"]) expect(cardOf(card("forum", { icon }))?.icon).toBe("");
        expect(pictureOf("/listing/forum/icon?v=bafyabc", "alice")).toBe("/proxy/appstore/listing/forum/icon?v=bafyabc");
        expect(pictureOf("https://evil.example/", "alice")).toBe("");
    });

    it("a list of cards names each account once, and a card with no name of its own names no app", () => {
        const cards = cardsOf([card("tokens", { name: "Wallet", line: "Send and receive.", icon: "/listing/tokens/icon?v=b1", pre_added: true }), card("contacts", { pre_added: true }), card("bridge", { pre_added: true }), card("nobody", { pre_added: true }), card("tokens", { name: "Twice" })]);
        expect(cards.map((c) => c.account)).toEqual(["tokens", "contacts", "bridge", "nobody"]);
        expect(namedOf(cards[1], "alice")).toBeUndefined();
        expect(namedOf(cards[0], "alice")).toEqual({ app: "tokens", name: "Wallet", about: "Send and receive.", icon: "/proxy/appstore/listing/tokens/icon?v=b1" });
    });

    it("what the dock calls an app: the listing's own words where the store named it, else the network's name for it, else nothing (calledBy)", () => {
        const listing = { app: "tokens", name: "Coins", about: "As its listing says.", icon: "/proxy/appstore/listing/tokens/icon?v=b1" };
        const called = calledBy(new Map([["tokens", listing]]), CANDIDATES);
        expect(called("tokens")).toEqual(listing);
        expect(called("contacts")).toEqual({ app: "contacts", name: "Contacts", about: "Accounts you named." });
        expect(called("shop")).toBeUndefined();
    });

    it("only the store's own categories are shown, and a search is asked only if it can be", () => {
        expect(categoriesOf(["games", "money", "<b>", 7, "money"])).toEqual(["games", "money"]);
        expect(searchOf("  for ")).toBe("for");
        expect(searchOf('a") { x }')).toBe("");
        expect(searchOf("x".repeat(41))).toBe("");
    });
});
