import { describe, expect, it } from "vitest";

import { describeActivity } from "./activity";
import {
    byteLength,
    exampleAmount,
    formatAmount,
    fromUnits,
    isZero,
    largestAmount,
    normalizeAmount,
    toUnits,
} from "./decimal";
import { activityChanged, mergeHead } from "./history-merge";
import { buildRequestLink, parseRequest } from "./request-link";
import { zWallet } from "./schemas";

describe("amounts", () => {
    it("reads what a person types", () => {
        expect(toUnits("1.5", 4)).toBe(15000n);
        expect(toUnits(" 1,000 ", 2)).toBe(100000n);
        expect(toUnits(".5", 1)).toBe(5n);
        expect(toUnits("7", 0)).toBe(7n);
        expect(toUnits("7.", 0)).toBe(7n);
    });

    it("refuses what the token cannot hold", () => {
        expect(toUnits("", 4)).toBeNull();
        expect(toUnits(".", 4)).toBeNull();
        expect(toUnits("-1", 4)).toBeNull();
        expect(toUnits("1e3", 4)).toBeNull();
        expect(toUnits("1.23", 1)).toBeNull();
        expect(toUnits("18446744073709551616", 0)).toBeNull();
        expect(toUnits("18446744073709551615", 0)).toBe(18446744073709551615n);
    });

    it("writes exactly the token's decimal places", () => {
        expect(fromUnits(15000n, 4)).toBe("1.5000");
        expect(fromUnits(5n, 4)).toBe("0.0005");
        expect(fromUnits(0n, 2)).toBe("0.00");
        expect(fromUnits(42n, 0)).toBe("42");
        expect(normalizeAmount("1.5", 4)).toBe("1.5000");
        expect(normalizeAmount("x", 4)).toBeNull();
        expect(largestAmount(18)).toBe("18.446744073709551615");
    });

    it("keeps every digit of a large amount", () => {
        expect(normalizeAmount("12345678901.12345678", 8)).toBe(
            "12345678901.12345678",
        );
    });

    it("formats and recognises zero", () => {
        expect(formatAmount("1234567.8900")).toBe("1,234,567.8900");
        expect(formatAmount("999")).toBe("999");
        expect(exampleAmount(0)).toBe("1,250");
        expect(exampleAmount(4)).toBe("1,250.5000");
        expect(isZero("0.0000")).toBe(true);
        expect(isZero("0.0100")).toBe(false);
    });

    it("counts a memo in bytes", () => {
        expect(byteLength("abc")).toBe(3);
        expect(byteLength("é")).toBe(2);
    });
});

describe("payment request links", () => {
    it("round-trips", () => {
        const link = buildRequestLink("https://tokens2.example.com", {
            to: "alice",
            token: 3,
            amount: "1.50",
            memo: "lunch & coffee",
        });
        const url = new URL(link);
        expect(url.pathname).toBe("/send");
        expect(parseRequest(url.searchParams)).toEqual({
            to: "alice",
            token: 3,
            amount: "1.50",
            memo: "lunch & coffee",
        });
    });

    it("drops what does not have the right form", () => {
        expect(
            parseRequest(
                new URLSearchParams({
                    to: "Not An Account",
                    token: "-1",
                    amount: "lots",
                    memo: "x".repeat(81),
                }),
            ),
        ).toEqual({});
        expect(parseRequest(new URLSearchParams({ token: "0" }))).toEqual({});
    });
});

describe("describeActivity", () => {
    const entry = (kind: string, account: string, counterparty = "") => ({
        kind,
        account,
        counterparty,
        amount: "5.0000",
    });

    it("says who and which way", () => {
        const say = (kind: string, a: string, b = "") =>
            describeActivity(entry(kind, a, b), "alice");
        expect(say("transferred", "alice", "bob")).toEqual({
            title: "Sent to bob",
            effect: "out",
        });
        expect(say("transferred", "bob", "alice")).toEqual({
            title: "Received from bob",
            effect: "in",
        });
        expect(say("credited", "alice", "bob")).toEqual({
            title: "Sent to bob, for them to accept",
            effect: "out",
        });
        expect(say("credited", "bob", "alice").effect).toBe("none");
        expect(say("debited", "bob", "alice")).toEqual({
            title: "Received from bob",
            effect: "in",
        });
        expect(say("debited", "alice", "bob").effect).toBe("none");
        expect(say("uncredited", "alice", "bob").effect).toBe("in");
        expect(say("rejected", "alice", "bob").effect).toBe("in");
        expect(say("rejected", "bob", "alice").effect).toBe("none");
        expect(say("minted", "alice").title).toBe("Minted");
        expect(say("burned", "alice").title).toBe("Burned");
        expect(say("recalled", "alice")).toEqual({
            title: "Recalled by issuer",
            effect: "out",
        });
        // From what alice held for bob, or had sent bob: not her balance.
        expect(say("recalled", "alice", "bob").effect).toBe("none");
        expect(say("recalled", "bob")).toEqual({
            title: "Recalled from bob",
            effect: "none",
        });
    });

    it("tells holding and releasing from each side", () => {
        const say = (kind: string, a: string, b = "") =>
            describeActivity(entry(kind, a, b), "alice");
        // The custodian: its own balance moves.
        expect(say("held", "alice", "bob")).toEqual({
            title: "You set aside 5.0000 as held for bob",
            effect: "out",
        });
        expect(say("released", "alice", "bob")).toEqual({
            title: "You released 5.0000 you held for bob",
            effect: "in",
        });
        // The depositor: told, and their balance does not move.
        expect(say("held", "exchange", "alice")).toEqual({
            title: "exchange now holds 5.0000 for you",
            effect: "none",
        });
        expect(say("released", "exchange", "alice")).toEqual({
            title: "exchange released 5.0000 it held for you",
            effect: "none",
        });
    });
});

describe("mergeHead", () => {
    const item = (cursor: string) => ({ cursor });
    const page = (cursors: string[], next = "") => ({
        items: cursors.map(item),
        next,
    });

    it("puts new entries in front and keeps the later pages", () => {
        const old = {
            pages: [page(["c", "b"], "b"), page(["a"])],
            pageParams: ["", "b"],
        };
        const merged = mergeHead(old, page(["e", "d", "c"], "c"));
        expect(merged.pages[0].items.map((i) => i.cursor)).toEqual([
            "e",
            "d",
            "c",
            "b",
        ]);
        expect(merged.pages[0].next).toBe("b");
        expect(merged.pages[1]).toBe(old.pages[1]);
    });

    it("changes nothing when there is nothing new", () => {
        const old = { pages: [page(["b", "a"])], pageParams: [""] };
        expect(mergeHead(old, page(["b", "a"]))).toBe(old);
    });

    it("starts over when the new page does not reach what is shown", () => {
        const old = { pages: [page(["b", "a"])], pageParams: [""] };
        const fresh = page(["z", "y"], "y");
        expect(mergeHead(old, fresh)).toEqual({
            pages: [fresh],
            pageParams: [""],
        });
    });

    it("fills an empty list", () => {
        const old = { pages: [page([])], pageParams: [""] };
        expect(
            mergeHead(old, page(["a"])).pages[0].items.map((i) => i.cursor),
        ).toEqual(["a"]);
        expect(mergeHead(undefined, page(["a"])).pages).toHaveLength(1);
    });
});

describe("activityChanged", () => {
    const wallet = (amount: string, keepZero = false) => ({
        balances: [{ tokenId: 1, amount }],
        pending: [],
        heldForMe: [] as unknown[],
        holding: [],
        keepZero,
    });

    it("sees a balance change and ignores a setting", () => {
        expect(activityChanged(wallet("1"), wallet("2"))).toBe(true);
        expect(activityChanged(wallet("1"), wallet("1", true))).toBe(false);
    });

    it("sees a change in what is held for the user", () => {
        const held = {
            ...wallet("1"),
            heldForMe: [
                { custodian: "exchange", account: "alice", tokenId: 1, amount: "5" },
            ],
        };
        expect(activityChanged(wallet("1"), held)).toBe(true);
    });
});

describe("the wallet a plugin answers with", () => {
    const answer = (agreed: unknown) => ({
        user: "alice",
        block: 7,
        sysToken: 0,
        tokens: [],
        balances: [],
        pending: [],
        keepZero: false,
        tokenSettings: [],
        agreed,
        heldForMe: [],
        holding: [],
    });
    // A plugin's `list<u32>` reaches the page as a Uint32Array. The page
    // works with an array (`includes`), so the schema makes it one.
    it("has its list of agreed tokens as an array, though it arrives typed", () => {
        expect(zWallet.parse(answer(new Uint32Array([3, 9]))).agreed).toEqual([3, 9]);
        expect(zWallet.parse(answer([3])).agreed).toEqual([3]);
        expect(zWallet.parse(answer(new Uint32Array())).agreed).toEqual([]);
    });
    it("is refused without that list", () => {
        expect(zWallet.safeParse(answer(undefined)).success).toBe(false);
        expect(zWallet.safeParse(answer("3")).success).toBe(false);
    });
});
