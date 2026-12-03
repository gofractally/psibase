import { describe, expect, it } from "vitest";

import {
    byteLength,
    commaHint,
    exampleAmount,
    formatAmount,
    fromUnits,
    isZero,
    largestAmount,
    normalizeAmount,
    notAnAmount,
    plainAmount,
    sumAmounts,
    toUnits,
} from "./decimal";
import { mergeHead } from "./history-merge";
import {
    buildRequestLink,
    custodyLink,
    daysText,
    invoiceReturn,
    parseCustody,
    parseInvoice,
    parsePermissionRequest,
    parseRequest,
} from "./request-link";

describe("amounts", () => {
    it("reads what a person types", () => {
        expect(toUnits("1.5", 4)).toBe(15000n);
        expect(toUnits(" 1,000 ", 2)).toBe(100000n);
        expect(toUnits(".5", 1)).toBe(5n);
        expect(toUnits("7", 0)).toBe(7n);
        expect(toUnits("7.", 0)).toBe(7n);
        expect(toUnits("1,000.5", 2)).toBe(100050n);
        expect(toUnits("12,345,678", 0)).toBe(12345678n);
    });

    it("never reads a comma as anything but a thousands separator", () => {
        // A keyboard that writes decimals with a comma: not fifteen.
        expect(toUnits("1,5", 4)).toBeNull();
        expect(toUnits(",5", 4)).toBeNull();
        expect(toUnits("1,0000", 4)).toBeNull();
        expect(toUnits("1,000,", 4)).toBeNull();
        expect(toUnits("1000,000", 4)).toBeNull();
        expect(toUnits("1.000,5", 4)).toBeNull();
        expect(toUnits("1.5,000", 4)).toBeNull();
        expect(normalizeAmount("1,5", 4)).toBeNull();
        expect(commaHint("1,5")).toMatch(/comma only groups thousands/);
        expect(commaHint("1,000.5")).toBeNull();
        expect(commaHint("1.5")).toBeNull();
        expect(notAnAmount("1,5", 4)).toMatch(/comma/);
        expect(notAnAmount("x", 4)).toBe(
            "Enter a number with at most 4 decimal places.",
        );
        expect(notAnAmount("x", 0)).toBe("Enter a whole number.");
        expect(notAnAmount("x")).toBe("Enter a number.");
    });

    it("reads an amount for a token whose decimal places are not known", () => {
        expect(plainAmount(".1")).toBe("0.1");
        expect(plainAmount("1.")).toBe("1");
        expect(plainAmount(" 1,000.50 ")).toBe("1000.50");
        expect(plainAmount("12")).toBe("12");
        expect(plainAmount(".")).toBeNull();
        expect(plainAmount("")).toBeNull();
        expect(plainAmount("1,5")).toBeNull();
        expect(plainAmount("lots")).toBeNull();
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

    it("takes an amount written without the zero before the point", () => {
        const amount = (text: string) =>
            parseRequest(new URLSearchParams({ amount: text })).amount;
        expect(amount(".1")).toBe("0.1");
        expect(amount(".0500")).toBe("0.0500");
        expect(amount("0.1")).toBe("0.1");
        expect(amount("12")).toBe("12");
        // Not amounts: a point alone, nothing after the point, two points.
        expect(amount(".")).toBeUndefined();
        expect(amount("1.")).toBeUndefined();
        expect(amount("1..2")).toBeUndefined();
        expect(amount(".1.2")).toBeUndefined();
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

describe("a deposit with a custodian, or a withdrawal from one", () => {
    const ROOT = "psibase.localhost:8080";
    const read = (query: string) =>
        parseCustody(new URLSearchParams(query), ROOT);

    it("says who holds it, in which of its holdings, and which token; the amount is a suggestion", () => {
        expect(read("custodian=exchange&kind=16&token=3&amount=12.50")).toEqual(
            {
                request: {
                    custodian: "exchange",
                    kind: 16,
                    token: 3,
                    symbol: undefined,
                    amount: "12.50",
                },
            },
        );
        // Without an amount the user types one; a token by its symbol.
        const bare = read("custodian=exchange&kind=255&token=CFE");
        expect("request" in bare && bare.request).toEqual({
            custodian: "exchange",
            kind: 255,
            token: undefined,
            symbol: "cfe",
            amount: undefined,
        });
        // An amount that is not one is dropped, not shown.
        const odd = read("custodian=exchange&kind=16&token=3&amount=1e9");
        expect("request" in odd && odd.request.amount).toBeUndefined();
    });

    it("reads nothing else from the address: no memo, no tag, nobody else to hold it for", () => {
        const got = read(
            "custodian=exchange&kind=16&token=3&memo=hello&tag=000000000000000000000000000000a7&beneficiary=mallory&to=mallory",
        );
        expect(got).toEqual({
            request: {
                custodian: "exchange",
                kind: 16,
                token: 3,
                symbol: undefined,
                amount: undefined,
            },
        });
    });

    it("is not one without a custodian, one of its holdings and a token", () => {
        expect(read("kind=16&token=3")).toEqual({
            problem: "It does not say who holds it.",
        });
        expect(read("custodian=NOT+AN+ACCOUNT&kind=16&token=3")).toEqual({
            problem: "It does not say who holds it.",
        });
        for (const kind of ["", "x", "016", "256", "1000", "-1", "16.0"]) {
            expect(
                read(`custodian=exchange&kind=${kind}&token=3`),
                kind,
            ).toEqual({ problem: "It does not say in which of its holdings." });
        }
        expect(read("custodian=exchange&kind=16")).toEqual({
            problem: "It does not say which token.",
        });
    });

    it("refuses the network's own holdings: a transfer that waits, fuel, anything below a custodian's types", () => {
        for (const kind of [0, 1, 2, 15]) {
            const got = read(`custodian=exchange&kind=${kind}&token=3`);
            expect("problem" in got && got.problem, String(kind)).toMatch(
                /not a custodian's/,
            );
        }
    });

    it("goes back only to the site of the custodian", () => {
        const back = (address: string) => {
            const got = read(
                `custodian=exchange&kind=16&token=3&return=${encodeURIComponent(address)}`,
            );
            if (!("request" in got)) throw new Error("not read");
            return got.request;
        };
        const ok = back(`https://exchange.${ROOT}/market/7`);
        expect(ok.returnTo).toBe(`https://exchange.${ROOT}/market/7`);
        for (const elsewhere of [
            `https://otherapp.${ROOT}/market/7`,
            `https://exchange.${ROOT}.evil.example/`,
            `http://exchange.${ROOT}/`,
            "javascript:alert(1)",
            "/market/7",
        ]) {
            const refused = back(elsewhere);
            expect(refused.returnTo, elsewhere).toBeUndefined();
            expect(refused.refusedReturn, elsewhere).toBe(elsewhere);
        }
        expect(
            invoiceReturn(`https://exchange.${ROOT}/market/7`, "deposited"),
        ).toBe(`https://exchange.${ROOT}/market/7?status=deposited`);
    });

    it("is linked to from the wallet's own list by the same address it reads", () => {
        const link = custodyLink("withdraw", {
            custodian: "exchange",
            kind: 16,
            tokenId: 3,
        });
        expect(link).toBe("/withdraw?custodian=exchange&kind=16&token=3");
        expect(read(link.slice(link.indexOf("?") + 1))).toEqual({
            request: {
                custodian: "exchange",
                kind: 16,
                token: 3,
                symbol: undefined,
                amount: undefined,
            },
        });
    });
});
