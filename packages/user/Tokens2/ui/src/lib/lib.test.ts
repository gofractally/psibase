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
    sumAmounts,
    toUnits,
} from "./decimal";
import { activityChanged, mergeHead, readUntilSettled } from "./history-merge";
import {
    buildRequestLink,
    daysText,
    invoiceReturn,
    parseInvoice,
    parsePermissionRequest,
    parseRequest,
} from "./request-link";
import { type Wallet, zWallet } from "./schemas";
import {
    TOKEN_NAME_PATTERN,
    followsToken,
    listedBalances,
    noteTokens,
    noteWalletTokens,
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

    it("adds amounts of one token exactly, and writes the sum as the token does", () => {
        expect(sumAmounts(["0.1000", "0.2000"], 4)).toBe("0.3000");
        expect(sumAmounts(["25.5000", "4.0000", "0.0001"], 4)).toBe("29.5001");
        expect(sumAmounts(["3", "4"], 0)).toBe("7");
        expect(sumAmounts([], 2)).toBe("0.00");
        // More than a double holds exactly.
        expect(sumAmounts(["9007199254740993.01", "0.01"], 2)).toBe(
            "9007199254740993.02",
        );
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
    /** A place: who held it, and for whom. One name: that account's balance. */
    type Place = string | [holder: string, owner: string];
    const place = (p: Place) => (typeof p === "string" ? [p, p] : p);
    const entry = (
        kind: string,
        from: Place,
        to: Place,
        effect: Effect = "neither",
    ) => ({
        kind,
        fromHolder: place(from)[0],
        fromOwner: place(from)[1],
        toHolder: place(to)[0],
        toOwner: place(to)[1],
        effect,
        amount: "5.0000",
    });
    const nowhere: Place = ["", ""];
    /** As alice reads it. */
    const say = (...args: Parameters<typeof entry>) =>
        describeActivity(entry(...args), "alice");
    const title = (...args: Parameters<typeof entry>) => say(...args).title;

    it("says who and which way", () => {
        expect(say("transferred", "alice", "bob", "outgoing")).toEqual({
            title: "Sent to bob",
            effect: "out",
        });
        expect(say("transferred", "bob", "alice", "incoming")).toEqual({
            title: "Received from bob",
            effect: "in",
        });
        expect(say("minted", nowhere, "alice", "incoming").title).toBe(
            "Minted",
        );
        expect(say("burned", "alice", nowhere, "outgoing").title).toBe(
            "Burned",
        );
    });

    it("words a transfer that waits from each side", () => {
        // alice sent bob one that waits: alice holds it for bob.
        const hers: Place = ["alice", "bob"];
        expect(say("credited", "alice", hers, "outgoing")).toEqual({
            title: "Sent to bob, for them to accept",
            effect: "out",
        });
        expect(say("debited", hers, "bob")).toEqual({
            title: "bob accepted your transfer",
            effect: "none",
        });
        expect(say("returned", hers, "alice", "incoming")).toEqual({
            title: "Transfer to bob came back",
            effect: "in",
        });
        // bob sent alice one.
        const his: Place = ["bob", "alice"];
        expect(say("credited", "bob", his)).toEqual({
            title: "bob sent this, for you to accept",
            effect: "none",
        });
        expect(say("debited", his, "alice", "incoming")).toEqual({
            title: "Received from bob",
            effect: "in",
        });
        expect(say("returned", his, "bob")).toEqual({
            title: "Transfer from bob went back",
            effect: "none",
        });
    });

    it("does not tell a bystander that a transfer was sent to them", () => {
        // The exchange pays carol out of what it holds for alice, and
        // carol has yet to accept: alice is told because it was hers.
        expect(
            title("credited", ["exchange", "alice"], ["exchange", "carol"]),
        ).toBe(
            "exchange sent carol 5.0000 out of what it held for you, for them to accept",
        );
        // bob passes on, to carol, a transfer alice sent him that waited.
        expect(title("credited", ["alice", "bob"], ["bob", "carol"])).toBe(
            "bob sent carol 5.0000 out of what you held for them, for them to accept",
        );
    });

    it("words a recall by where it was taken from", () => {
        expect(say("recalled", "alice", nowhere, "outgoing")).toEqual({
            title: "Recalled by issuer",
            effect: "out",
        });
        expect(title("recalled", "bob", nowhere)).toBe("Recalled from bob");
        // Not from a balance: nobody's balance moves.
        expect(say("recalled", ["alice", "bob"], nowhere)).toEqual({
            title: "The issuer recalled 5.0000 you held for bob",
            effect: "none",
        });
        expect(title("recalled", ["exchange", "alice"], nowhere)).toBe(
            "The issuer recalled 5.0000 that exchange held for you",
        );
        expect(title("recalled", ["exchange", "bob"], nowhere)).toBe(
            "Recalled from what exchange held for bob",
        );
    });

    it("says fuel is fuel: bought, given, and paid from", () => {
        const hers: Place = ["vserver", "alice"];
        expect(say("fueled", "alice", hers, "outgoing")).toEqual({
            title: "Bought fuel",
            effect: "out",
        });
        expect(say("fueled", "genesis", hers)).toEqual({
            title: "genesis gave you fuel",
            effect: "none",
        });
        // Not from a balance: who paid is not known.
        expect(title("fueled", ["exchange", "alice"], hers)).toBe(
            "Fuel was added for you",
        );
        const bobs: Place = ["vserver", "bob"];
        expect(title("fueled", "alice", bobs, "outgoing")).toBe(
            "Bought fuel for bob",
        );
        expect(title("fueled", "carol", bobs)).toBe(
            "carol bought fuel for bob",
        );
        expect(say("fuel-used", hers, "vserver")).toEqual({
            title: "Paid from your fuel",
            effect: "none",
        });
        expect(title("fuel-used", bobs, "vserver")).toBe(
            "Paid from the fuel of bob",
        );
        expect(say("fuel-returned", "vserver", hers)).toEqual({
            title: "vserver gave fuel back",
            effect: "none",
        });
        expect(title("fuel-returned", "vserver", bobs)).toBe(
            "vserver gave fuel back to bob",
        );
    });

    it("tells a deposit from each side", () => {
        const hers: Place = ["exchange", "alice"];
        // alice deposits her own with the exchange.
        expect(say("held", "alice", hers, "outgoing")).toEqual({
            title: "Deposited with exchange",
            effect: "out",
        });
        // The exchange sets its own aside for alice.
        expect(say("held", "exchange", hers)).toEqual({
            title: "exchange now holds 5.0000 for you",
            effect: "none",
        });
        // carol pays into what the exchange holds for alice.
        expect(title("held", "carol", hers)).toBe(
            "carol added 5.0000 to what exchange holds for you",
        );
        // alice pays into what the resource service holds for bob.
        expect(say("held", "alice", ["vserver", "bob"], "outgoing")).toEqual({
            title: "Paid into what vserver holds for bob",
            effect: "out",
        });
        // alice is the one who holds.
        const forBob: Place = ["alice", "bob"];
        expect(title("held", "alice", forBob, "outgoing")).toBe(
            "You set aside 5.0000 as held for bob",
        );
        expect(title("held", "bob", forBob)).toBe(
            "bob deposited 5.0000 with you",
        );
        expect(title("held", "carol", forBob)).toBe(
            "carol added 5.0000 to what you hold for bob",
        );
        // And her own savings.
        expect(title("held", "alice", ["alice", "alice"], "outgoing")).toBe(
            "You set aside 5.0000 for yourself",
        );
    });

    it("says where what left an escrow went, and not who moved it", () => {
        const hers: Place = ["exchange", "alice"];
        // Into alice's own balance: a withdrawal, or a payout.
        expect(say("released", hers, "alice", "incoming")).toEqual({
            title: "From what exchange held for you",
            effect: "in",
        });
        // Into the exchange's balance: it took it, or she gave it up.
        expect(say("released", hers, "exchange")).toEqual({
            title: "5.0000 that exchange held for you went to exchange's own balance",
            effect: "none",
        });
        // What was held for alice went to carol; what was held for bob
        // came to alice.
        expect(title("released", hers, "carol")).toBe(
            "5.0000 that exchange held for you went to carol",
        );
        expect(
            say("released", ["exchange", "bob"], "alice", "incoming"),
        ).toEqual({
            title: "Received from what exchange held for bob",
            effect: "in",
        });
        // alice is the one who held.
        const forBob: Place = ["alice", "bob"];
        expect(say("released", forBob, "alice", "incoming")).toEqual({
            title: "5.0000 you held for bob came back to your balance",
            effect: "in",
        });
        expect(title("released", forBob, "bob")).toBe(
            "5.0000 you held for bob went to their balance",
        );
        expect(title("released", forBob, "carol")).toBe(
            "5.0000 you held for bob went to carol",
        );
        expect(title("released", ["alice", "alice"], "alice", "incoming")).toBe(
            "5.0000 you had set aside came back to your balance",
        );
    });

    it("tells a move between two escrows, of one holder or of two", () => {
        // One holder: an exchange fills a trade.
        expect(
            say("moved", ["exchange", "bob"], ["exchange", "alice"]),
        ).toEqual({
            title: "5.0000 that exchange held for bob is now held for you",
            effect: "none",
        });
        expect(title("moved", ["exchange", "alice"], ["exchange", "bob"])).toBe(
            "5.0000 that exchange held for you is now held for bob",
        );
        expect(title("moved", ["alice", "bob"], ["alice", "carol"])).toBe(
            "5.0000 you held for bob is now held for carol",
        );
        expect(
            title("moved", ["exchange", "alice"], ["exchange", "alice"]),
        ).toBe(
            "5.0000 that exchange held for you was moved between two escrows",
        );
        // Two holders: bob puts a transfer alice sent him, still waiting,
        // into what the exchange holds for him. Each of the three reads
        // something true.
        const entryOf = entry("moved", ["alice", "bob"], ["exchange", "bob"]);
        expect(describeActivity(entryOf, "alice").title).toBe(
            "5.0000 you held for bob is now held by exchange for bob",
        );
        expect(describeActivity(entryOf, "bob").title).toBe(
            "5.0000 that alice held for you is now held by exchange for you",
        );
        expect(describeActivity(entryOf, "exchange").title).toBe(
            "5.0000 that alice held for bob is now held by you for bob",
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
        balances: [
            { tokenId: 1, amount, heldForMe, heldForOthers: "0", state },
        ],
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
                {
                    custodian: "exchange",
                    account: "alice",
                    tokenId: 1,
                    amount: "5",
                },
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

    it("follows the symbols of the wallet's own tokens, and of no others", () => {
        noteWalletTokens(parse([]).tokens);
        expect([followsToken(1), followsToken(2), followsToken(9)]).toEqual([
            true,
            true,
            false,
        ]);
        // A token read on its own is named, and has to be read again to
        // know that it is still called that.
        noteTokens([{ ...parse([]).tokens[0], id: 9, symbol: "tea" }]);
        expect(tokenName(9)).toBe("TEA");
        expect(followsToken(9)).toBe(false);
        // The next wallet no longer mentions token 2.
        noteWalletTokens([parse([]).tokens[0]]);
        expect(followsToken(2)).toBe(false);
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

describe("an invoice from another app", () => {
    const ROOT = "psibase.localhost:8080";
    const read = (query: string) =>
        parseInvoice(new URLSearchParams(query), ROOT);

    it("says who is paid, which token, how much and what for", () => {
        const got = read("to=storeapp&token=3&amount=12.50&memo=order+17");
        expect(got).toEqual({
            invoice: {
                to: "storeapp",
                token: 3,
                symbol: undefined,
                amount: "12.50",
                memo: "order 17",
            },
        });
        // A token by its symbol.
        const bySymbol = read("to=storeapp&token=CFE&amount=1");
        expect("invoice" in bySymbol && bySymbol.invoice.symbol).toBe("cfe");
    });

    it("is not an invoice without a payee, a token and an amount", () => {
        expect(read("token=3&amount=1")).toEqual({
            problem: "It does not say who is to be paid.",
        });
        expect(read("to=NOT+AN+ACCOUNT&token=3&amount=1")).toEqual({
            problem: "It does not say who is to be paid.",
        });
        expect(read("to=storeapp&amount=1")).toEqual({
            problem: "It does not say which token.",
        });
        expect(read("to=storeapp&token=3")).toEqual({
            problem: "It does not say how much.",
        });
        expect(read("to=storeapp&token=3&amount=0.00")).toEqual({
            problem: "It does not say how much.",
        });
        expect(read("to=storeapp&token=3&amount=-5")).toEqual({
            problem: "It does not say how much.",
        });
    });

    it("goes back only to the site of the account that is paid", () => {
        const back = (address: string) => {
            const got = read(
                `to=storeapp&token=3&amount=1&return=${encodeURIComponent(address)}`,
            );
            if (!("invoice" in got)) throw new Error("not an invoice");
            return got.invoice;
        };
        const ok = back(`https://storeapp.${ROOT}/thanks?order=17`);
        expect(ok.returnTo).toBe(`https://storeapp.${ROOT}/thanks?order=17`);
        expect(ok.refusedReturn).toBeUndefined();
        for (const elsewhere of [
            `https://otherapp.${ROOT}/thanks`, // another app of this network
            `https://storeapp.${ROOT}.evil.example/thanks`, // the name inside another site's
            `https://evil.example/?x=storeapp.${ROOT}`,
            `http://storeapp.${ROOT}/thanks`, // not https
            `https://${ROOT}/thanks`, // the network's own page
            "javascript:alert(1)",
            "/thanks",
            "not an address",
        ]) {
            const refused = back(elsewhere);
            expect(refused.returnTo, elsewhere).toBeUndefined();
            expect(refused.refusedReturn, elsewhere).toBe(elsewhere);
        }
    });

    it("says on the way back what the user did, and keeps what the app put in the address", () => {
        expect(
            invoiceReturn("https://storeapp.x/thanks?order=17", "paid"),
        ).toBe("https://storeapp.x/thanks?order=17&status=paid");
        expect(
            invoiceReturn("https://storeapp.x/thanks?status=paid", "declined"),
        ).toBe("https://storeapp.x/thanks?status=declined");
    });
});

describe("an app's request to take payments without asking", () => {
    const ROOT = "psibase.localhost:8080";
    const read = (query: string) =>
        parsePermissionRequest(new URLSearchParams(query), ROOT);
    const ALL = "app=storeapp&token=3&each=5.00&total=50&days=30";

    it("says which app, which token, both limits and over how many days", () => {
        expect(read(`${ALL}&user=alice`)).toEqual({
            request: {
                app: "storeapp",
                token: 3,
                each: "5.00",
                total: "50",
                days: 30,
                user: "alice",
            },
        });
        // A token by its symbol, either way of naming it.
        for (const query of [
            "app=storeapp&token=CFE&each=1&total=2&days=1",
            "app=storeapp&symbol=CFE&each=1&total=2&days=1",
        ]) {
            const got = read(query);
            expect("request" in got && got.request.symbol, query).toBe("cfe");
            expect("request" in got && got.request.token, query).toBe(
                undefined,
            );
        }
    });

    it("is not a request unless it says everything", () => {
        const without = (name: string) =>
            read(
                ALL.split("&")
                    .filter((part) => !part.startsWith(`${name}=`))
                    .join("&"),
            );
        expect(without("app")).toEqual({
            problem: "It does not say which app asks.",
        });
        expect(read(ALL.replace("storeapp", "Store+App"))).toEqual({
            problem: "It does not say which app asks.",
        });
        expect(without("token")).toEqual({
            problem: "It does not say which token.",
        });
        expect(without("each")).toEqual({
            problem: "It does not say how much one payment may be.",
        });
        expect(without("total")).toEqual({
            problem: "It does not say how much may be taken in all.",
        });
        for (const total of ["0", "0.00", "-5", "lots", "1e9"])
            expect(
                read(ALL.replace("total=50", `total=${total}`)),
                total,
            ).toEqual({
                problem: "It does not say how much may be taken in all.",
            });
        for (const days of ["", "0", "367", "1000", "30.5", "-1", "many"])
            expect(read(ALL.replace("days=30", `days=${days}`)), days).toEqual({
                problem: "It does not say over how many days, from 1 to 366.",
            });
        expect(read(ALL.replace("days=30", "days=366"))).toHaveProperty(
            "request.days",
            366,
        );
        expect(read(`${ALL}&user=NOT+ONE`)).toEqual({
            problem: "It does not say whose account it asks about.",
        });
    });

    it("goes back only to the site of the app that asks", () => {
        const back = (address: string) => {
            const got = read(`${ALL}&return=${encodeURIComponent(address)}`);
            if (!("request" in got)) throw new Error("not a request");
            return got.request;
        };
        expect(back(`https://storeapp.${ROOT}/account`).returnTo).toBe(
            `https://storeapp.${ROOT}/account`,
        );
        for (const elsewhere of [
            `https://otherapp.${ROOT}/account`,
            `https://storeapp.${ROOT}.evil.example/`,
            `http://storeapp.${ROOT}/account`,
            "javascript:alert(1)",
        ]) {
            expect(back(elsewhere).returnTo, elsewhere).toBeUndefined();
            expect(back(elsewhere).refusedReturn, elsewhere).toBe(elsewhere);
        }
        expect(
            invoiceReturn(
                `https://storeapp.${ROOT}/account?tab=pay`,
                "allowed",
            ),
        ).toBe(`https://storeapp.${ROOT}/account?tab=pay&status=allowed`);
    });

    it("writes a stretch of days as a person does", () => {
        expect(daysText(1)).toBe("1 day");
        expect(daysText(30)).toBe("30 days");
    });
});

describe("a history list catching up with what the wallet showed", () => {
    const run = async (gains: boolean[], stillCurrent = () => true) => {
        const waited: number[] = [];
        let i = 0;
        const reads = await readUntilSettled(
            async () => gains[i++] ?? false,
            stillCurrent,
            [0, 600, 2000],
            async (ms) => void waited.push(ms),
        );
        return { reads, waited };
    };

    it("reads once more after a read that gained, in case that was not the newest", async () => {
        // One movement: the first read has it, the second confirms.
        expect(await run([true, false])).toEqual({ reads: 2, waited: [600] });
        // Two movements in one block, the second stored a moment later.
        expect(await run([true, true, false])).toEqual({
            reads: 3,
            waited: [600, 2000],
        });
    });

    it("keeps reading while the node has not stored the entry yet, and gives up in the end", async () => {
        expect(await run([false, true])).toEqual({
            reads: 3,
            waited: [600, 2000],
        });
        expect(await run([false, false, false])).toEqual({
            reads: 3,
            waited: [600, 2000],
        });
    });

    it("is not caught up by a read that gains nothing if it comes before the source has had time to store the newest", async () => {
        // As the wallet reads: at 0, 0.7, 2, 3.5 and 6 s, and not caught
        // up before 3 s.
        const run = async (gains: boolean[]) => {
            const waited: number[] = [];
            let i = 0;
            const reads = await readUntilSettled(
                async () => gains[i++] ?? false,
                () => true,
                [0, 700, 1300, 1500, 2500],
                async (ms) => void waited.push(ms),
                3000,
            );
            return { reads, waited };
        };
        // What was seen: the read at 0.7 s gained an older entry, the one
        // at 2 s nothing, and the newest was stored after that.
        expect(await run([false, true, false, true])).toEqual({
            reads: 5,
            waited: [700, 1300, 1500, 2500],
        });
        // One movement, there at once: confirmed by the read at 3.5 s.
        expect(await run([true, false, false, false])).toEqual({
            reads: 4,
            waited: [700, 1300, 1500],
        });
        // Nothing by 3.5 s: read once more.
        expect(await run([false, false, false, false, true])).toEqual({
            reads: 5,
            waited: [700, 1300, 1500, 2500],
        });
    });

    it("stops when a later change has taken over", async () => {
        let current = true;
        const waited: number[] = [];
        const reads = await readUntilSettled(
            async () => true,
            () => current,
            [0, 600, 2000],
            async (ms) => {
                waited.push(ms);
                current = false;
            },
        );
        expect({ reads, waited }).toEqual({ reads: 1, waited: [600] });
    });
});
