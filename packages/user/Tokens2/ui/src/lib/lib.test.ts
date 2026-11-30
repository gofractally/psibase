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
import { type Wallet, zWallet } from "./schemas";
import {
    TOKEN_NAME_PATTERN,
    listedBalances,
    noteTokens,
    spendable,
    stateOf,
    tokenName,
} from "./wallet";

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

    it("takes a token named by its symbol", () => {
        expect(parseRequest(new URLSearchParams({ token: "CFE" }))).toEqual({
            symbol: "cfe",
        });
        // Not a symbol (two letters, or a digit in it) and not a number.
        expect(parseRequest(new URLSearchParams({ token: "ab" }))).toEqual({});
        expect(parseRequest(new URLSearchParams({ token: "cf3" }))).toEqual({});
    });
});

describe("describeActivity", () => {
    type Effect = "neither" | "incoming" | "outgoing";
    const entry = (
        kind: string,
        account: string,
        counterparty = "",
        custodian = "",
        effect: Effect = "neither",
    ) => ({ kind, account, counterparty, custodian, effect, amount: "5.0000" });
    const say = (...args: Parameters<typeof entry>) =>
        describeActivity(entry(...args), "alice");

    it("says who and which way", () => {
        expect(say("transferred", "alice", "bob", "", "outgoing")).toEqual({
            title: "Sent to bob",
            effect: "out",
        });
        expect(say("transferred", "bob", "alice", "", "incoming")).toEqual({
            title: "Received from bob",
            effect: "in",
        });
        expect(say("credited", "alice", "bob", "", "outgoing")).toEqual({
            title: "Sent to bob, for them to accept",
            effect: "out",
        });
        expect(say("credited", "bob", "alice")).toEqual({
            title: "bob sent this, for you to accept",
            effect: "none",
        });
        expect(say("debited", "bob", "alice", "", "incoming")).toEqual({
            title: "Received from bob",
            effect: "in",
        });
        expect(say("debited", "alice", "bob")).toEqual({
            title: "bob accepted your transfer",
            effect: "none",
        });
        // A waiting transfer went back to alice, who sent it; and one
        // bob sent alice went back to bob.
        expect(say("returned", "alice", "bob", "", "incoming")).toEqual({
            title: "Transfer to bob came back",
            effect: "in",
        });
        expect(say("returned", "bob", "alice")).toEqual({
            title: "Transfer from bob went back",
            effect: "none",
        });
        expect(say("minted", "alice", "", "", "incoming").title).toBe("Minted");
        expect(say("burned", "alice", "", "", "outgoing").title).toBe("Burned");
        expect(say("recalled", "alice", "", "", "outgoing")).toEqual({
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

    it("takes the effect on the balance as the plugin gives it", () => {
        // The same words, whatever it did: a transfer that waits and one
        // paid out of an escrow read alike and differ in the balance.
        expect(say("credited", "alice", "bob", "", "neither").effect).toBe(
            "none",
        );
    });

    it("tells a deposit from each side", () => {
        // alice deposits her own with the exchange.
        expect(say("held", "alice", "alice", "exchange", "outgoing")).toEqual({
            title: "Deposited with exchange",
            effect: "out",
        });
        // The exchange sets its own aside for alice.
        expect(say("held", "exchange", "alice", "exchange")).toEqual({
            title: "exchange now holds 5.0000 for you",
            effect: "none",
        });
        // carol pays into what the exchange holds for alice.
        expect(say("held", "carol", "alice", "exchange").title).toBe(
            "carol added 5.0000 to what exchange holds for you",
        );
        // alice pays into what the resource service holds for bob.
        expect(say("held", "alice", "bob", "vserver", "outgoing")).toEqual({
            title: "Paid into what vserver holds for bob",
            effect: "out",
        });
        // alice is the custodian.
        expect(say("held", "alice", "bob", "alice", "outgoing").title).toBe(
            "You set aside 5.0000 as held for bob",
        );
        expect(say("held", "bob", "bob", "alice").title).toBe(
            "bob deposited 5.0000 with you",
        );
        expect(say("held", "carol", "bob", "alice").title).toBe(
            "carol added 5.0000 to what you hold for bob",
        );
    });

    it("tells what left an escrow from each side", () => {
        // Into alice's own balance: a withdrawal.
        expect(say("released", "alice", "alice", "exchange", "incoming")).toEqual(
            { title: "From what exchange held for you", effect: "in" },
        );
        // The exchange took it back.
        expect(say("released", "exchange", "alice", "exchange")).toEqual({
            title: "exchange took back 5.0000 it held for you",
            effect: "none",
        });
        // What was held for alice went to carol; and what was held for
        // bob came to alice.
        expect(say("released", "carol", "alice", "exchange").title).toBe(
            "5.0000 that exchange held for you went to carol",
        );
        expect(say("released", "alice", "bob", "exchange", "incoming")).toEqual({
            title: "Received from what exchange held for bob",
            effect: "in",
        });
        // alice is the custodian.
        expect(say("released", "alice", "bob", "alice", "incoming")).toEqual({
            title: "You took back 5.0000 you held for bob",
            effect: "in",
        });
        expect(say("released", "bob", "bob", "alice").title).toBe(
            "5.0000 you held for bob went to their balance",
        );
        expect(say("released", "carol", "bob", "alice").title).toBe(
            "5.0000 you held for bob went to carol",
        );
    });

    it("tells a move between two escrows from each side", () => {
        expect(say("moved", "bob", "alice", "exchange")).toEqual({
            title: "exchange moved 5.0000 into what it holds for you",
            effect: "none",
        });
        expect(say("moved", "alice", "bob", "exchange").title).toBe(
            "5.0000 that exchange held for you is now held for bob",
        );
        expect(say("moved", "bob", "carol", "alice").title).toBe(
            "You moved 5.0000 you held for bob to what you hold for carol",
        );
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
    const wallet = (amount: string, state = "ask", heldForMe = "0") => ({
        balances: [{ tokenId: 1, amount, heldForMe, heldForOthers: "0", state }],
        pending: [],
        heldForMe: [] as unknown[],
    });

    it("sees a balance change and ignores a setting", () => {
        expect(activityChanged(wallet("1"), wallet("2"))).toBe(true);
        expect(activityChanged(wallet("1"), wallet("1", "accept"))).toBe(false);
    });

    it("sees a change in what is held for the user", () => {
        expect(activityChanged(wallet("1"), wallet("1", "ask", "5"))).toBe(
            true,
        );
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
    const token = (id: number, symbol: string) => ({
        id,
        precision: 4,
        symbol,
        unrecallable: false,
        issued: "100.0000",
        burned: "0.0000",
        maxIssued: "1000.0000",
        iconHash: "",
    });
    const balance = (tokenId: number, amount: string, state: string) => ({
        tokenId,
        amount,
        heldForMe: "0.0000",
        heldForOthers: "0.0000",
        state,
    });
    const answer = (balances: unknown[]) => ({
        user: "alice",
        block: 7,
        sysToken: 0,
        tokens: [token(1, "cfe"), token(2, "")],
        balances,
        pending: [],
        heldForMe: [],
    });
    const parse = (balances: unknown[]): Wallet =>
        zWallet.parse(answer(balances));

    it("says what the user does with each token", () => {
        const wallet = parse([
            balance(1, "5.0000", "accept"),
            balance(2, "0.0000", "reject"),
        ]);
        expect(stateOf(wallet, 1)).toBe("accept");
        expect(stateOf(wallet, 2)).toBe("reject");
        // No record of a token: its transfers wait to be accepted.
        expect(stateOf(wallet, 3)).toBe("ask");
    });

    it("is refused with a state the page does not know", () => {
        expect(
            zWallet.safeParse(answer([balance(1, "5.0000", "maybe")])).success,
        ).toBe(false);
    });

    it("lists the tokens the user has or chose to accept, and sends only what they have", () => {
        const wallet = parse([
            balance(1, "5.0000", "ask"),
            // Chosen, none yet: listed, nothing to send.
            balance(2, "0.0000", "accept"),
            // Only something waiting, and only a refusal: neither is listed.
            { ...balance(3, "0.0000", "ask"), heldForMe: "2.0000" },
            balance(4, "0.0000", "reject"),
        ]);
        expect(listedBalances(wallet).map((b) => b.tokenId)).toEqual([1, 2]);
        expect(spendable(wallet).map((b) => b.tokenId)).toEqual([1]);
    });

    it("names a token by its symbol where it has one, by its number where not", () => {
        noteTokens(parse([]).tokens);
        expect(tokenName(1)).toBe("CFE");
        expect(tokenName(2)).toBe("Token #2");
        // Never told about it.
        expect(tokenName(77)).toBe("Token #77");
    });

    it("knows what a person may type for a token", () => {
        for (const ok of ["3", "#3", "cfe", "CFE", "abcdefg"]) {
            expect(TOKEN_NAME_PATTERN.test(ok)).toBe(true);
        }
        for (const bad of ["", "0", "ab", "abcdefgh", "cf3", "#cfe", "3 "]) {
            expect(TOKEN_NAME_PATTERN.test(bad)).toBe(false);
        }
    });
});
