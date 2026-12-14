import { describe, expect, it } from "vitest";

import { cardOf, cardsOf, categoriesOf, dockOf, keepDock, keptDock, namedOf, pageOf, pictureOf, searchOf } from "./store";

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

    it("the dock is the account's apps in the store's order: a listing's own words, or the network's name for an app with no listing; one with neither is left out", () => {
        const cards = cardsOf([card("tokens", { name: "Wallet", line: "Send and receive.", icon: "/listing/tokens/icon?v=b1", pre_added: true }), card("contacts", { pre_added: true }), card("bridge", { pre_added: true }), card("nobody", { pre_added: true }), card("tokens", { name: "Twice" })]);
        expect(cards.map((c) => c.account)).toEqual(["tokens", "contacts", "bridge", "nobody"]);
        const dock = dockOf(cards, CANDIDATES, "alice");
        expect(dock).toEqual([
            { app: "tokens", name: "Wallet", about: "Send and receive.", icon: "/proxy/appstore/listing/tokens/icon?v=b1" },
            { app: "contacts", name: "Contacts", about: "Accounts you named." },
            CANDIDATES.find((c) => c.app === "bridge"),
        ]);
        expect(namedOf(cards[1], "alice")).toBeUndefined();
        expect(namedOf(cards[0], "alice")?.name).toBe("Wallet");
    });

    it("a page of the store's list gives its cards and whether there is more", () => {
        const page = pageOf({ edges: [{ node: card("forum", { name: "Forum" }), cursor: "forum" }, { node: null }, 7], pageInfo: { hasNextPage: true, endCursor: "forum" } });
        expect(page.cards.map((c) => c.account)).toEqual(["forum"]);
        expect(page.next).toBe("forum");
        expect(pageOf({ edges: [], page_info: { has_next_page: false, end_cursor: "" } })).toEqual({ cards: [], next: undefined });
        expect(pageOf("nonsense")).toEqual({ cards: [], next: undefined });
    });

    it("only the store's own categories are shown, and a search is asked only if it can be", () => {
        expect(categoriesOf(["games", "money", "<b>", 7, "money"])).toEqual(["games", "money"]);
        expect(searchOf("  for ")).toBe("for");
        expect(searchOf('a") { x }')).toBe("");
        expect(searchOf("x".repeat(41))).toBe("");
    });

    it("the device keeps the last answer per account, and gives back only what it could have kept", () => {
        const dock = [{ app: "tokens", name: "Wallet", about: "", icon: "/proxy/appstore/listing/tokens/icon?v=b1" }, { app: "contacts", name: "Contacts", about: "x" }];
        const kept = keepDock(null, "alice", dock);
        expect(keptDock(kept, "alice")).toEqual(dock);
        expect(keptDock(kept, "bob")).toBeUndefined();
        expect(keptDock(JSON.stringify({ alice: [{ app: "tokens", name: "Wallet", icon: "https://evil.example/x" }, { app: "x y", name: "Bad" }, { app: "forum", name: "" }] }), "alice")).toEqual([{ app: "tokens", name: "Wallet", about: "" }]);
        expect(keptDock("not json", "alice")).toBeUndefined();
        let all: string | null = null;
        for (let i = 0; i < 20; i++) all = keepDock(all, `acct${i}`, dock);
        expect(Object.keys(JSON.parse(all!) as object).length).toBe(12);
        expect(keptDock(all, "acct19")).toEqual(dock);
    });
});
