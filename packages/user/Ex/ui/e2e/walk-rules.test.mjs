// The node walk's own rules (walk-rules.mjs): what it decides with no browser and no chain.
import { describe, expect, test } from "vitest";
import { MARGIN_STOPS, STOPS, atoms, chainIdOf, comesBackTo, engineOf, historyAgainst, historyAnswer, marksOf, noteOf, restingAgainst, shownOf, stopOf, stopsOf, verdict, walletMoves } from "./walk-rules.mjs";

describe("signed out: what is left of a person, and the way back", () => {
    test("a person's marks are the long figures of their own cells: a short one, a dash and words are nobody's", () => {
        const cells = ["prod.aurum", "999,999,999,889.9977", "—", "3,050", "prod.argent", "1,779.19574441", "0", "1,000,000", "12345678", "999,999,999,889.9977"];
        expect(marksOf(cells)).toEqual(["999,999,999,889.9977", "1,779.19574441", "12345678"]);
    });
    test("a figure of the person's drawn in a FRAME is found, with where; the tab's own page having none of it does not clear the tab", () => {
        const marks = ["999,999,999,889.9977", "1,779.19574441"];
        const page = { where: "the tab's page (home/@ex/)", text: "Welcome Sign in to open your apps." };
        const frame = { where: "a frame (ex/)", text: "Balances prod.aurum 999,999,999,889.9977 prod.argent 1,779.19574441" };
        expect(shownOf([page], marks)).toEqual([]);
        expect(shownOf([page, frame], marks)).toEqual(['"999,999,999,889.9977" in a frame (ex/)', '"1,779.19574441" in a frame (ex/)']);
        // (a visitor's page of the same market, with other figures, is nobody's)
        expect(shownOf([page, { where: "a frame (ex/)", text: "prod.aurum/prod.argent 4.172 Pool 696,626 Available —" }], marks)).toEqual([]);
    });
    test("the way back is the exchange at the place asked for: by its own address, or by Home's address of it; another app, another place or Home's front is not", () => {
        const place = "/?market=4&atab=balances";
        expect(comesBackTo("ex", place, place)).toBe(true);
        expect(comesBackTo("home", `/@ex${place}`, place)).toBe(true);
        expect(comesBackTo("ex", "/", place)).toBe(false);
        expect(comesBackTo("ex", "/?market=1&atab=balances", place)).toBe(false);
        expect(comesBackTo("home", "/", place)).toBe(false);
        expect(comesBackTo("home", place, place)).toBe(false);
        expect(comesBackTo("home", `/@tokens${place}`, place)).toBe(false);
        expect(comesBackTo("tokens", place, place)).toBe(false);
        expect(comesBackTo("", "", place)).toBe(false);
    });
});

// THE LINES BELOW ARE IN THE WORDS OF A NODE'S PAGE: what the exchange's page wrote for two people on a chain (21 Dec
// 2026), with the model's answers to the same steps of the same run (atoms: aurum has 4 places, argent 8). Word for
// word from that run: the sale's line, the pool's lines, the resting bid. Written here from the model's figures,
// because that run's log did not keep them: the payout's amount, and the buy's price and fee, which a window 390
// wide has in the page and does not show (nor the market's name).
const OF = { pair: "prod.aurum/prod.argent", base: ["prod.aurum", 4], quote: ["prod.argent", 8] };
const line = (what, texts, hidden = []) => ({ what, cells: texts.map((text, at) => ({ text, shown: !hidden.includes(at) })) });
const NARROW = [2, 4, 5];
const oneDrew = () => [
    line("FILL", ["Dec 21, 2:52 PM", "Sold", OF.pair, "1 prod.aurum", "4.172", "0.0024 prod.aurum"]),
    line("PAYOUT", ["Dec 21, 2:51 PM", "Order paid out #9", OF.pair, "25.024 prod.argent", "—", "—"]),
    line("ENTER", ["Dec 21, 2:49 PM", "Enter pool", OF.pair, "100 prod.aurum + 200 prod.argent", "—", "—"]),
];
const oneDid = () => [
    { what: "FILL", says: "Sold", base: 10000n, quote: 417174441n, price: 417174441 / 10000 / 1e4, fee: [24n, "base"] },
    { what: "PAYOUT", says: "Order paid out", order: "9", base: 0n, quote: 2502400000n },
    { what: "ENTER", says: "Enter pool", base: 1000000n, quote: 20000000000n },
];
const twoDrew = () => [
    line("EXIT", ["Dec 21, 2:52 PM", "Exit pool", OF.pair, "12.9874 prod.aurum + 53.5731366 prod.argent", "—", "—"], NARROW),
    line("ENTER", ["Dec 21, 2:51 PM", "Enter pool", OF.pair, "12.83 prod.aurum + 54.22866185 prod.argent", "—", "—"], NARROW),
    line("FILL", ["Dec 21, 2:50 PM", "Bought", OF.pair, "28.3503 prod.aurum", "2.468", "0.16130858 prod.argent"], NARROW),
];
const twoDid = () => [
    { what: "EXIT", says: "Exit pool", base: 129874n, quote: 5357313660n },
    { what: "ENTER", says: "Enter pool", base: 128300n, quote: 5422866185n },
    { what: "FILL", says: "Bought", base: 283503n, quote: 6997284856n, price: 6997284856 / 283503 / 1e4, fee: [16130858n, "quote"] },
];
/** The page's lines with one cell of one line written otherwise. */
const with1 = (drew, at, cell, text) => drew.map((l, n) => (n === at ? { ...l, cells: l.cells.map((c, k) => (k === cell ? { ...c, text } : c)) } : l));

describe("a figure a page shows, as atoms", () => {
    test("to the atom, beyond 2^53, with the thousands' commas, and with fewer places written than the token has", () => {
        expect(atoms("1,000,000,000,000.0001", 4)).toBe(10000000000000001n);
        expect(atoms("0.0024", 4)).toBe(24n);
        expect(atoms("50", 8)).toBe(5000000000n);
        expect(atoms("53.5731366", 8)).toBe(5357313660n);
        expect(atoms("0", 8)).toBe(0n);
    });
});

describe("the history's lines against what the person did", () => {
    test("the lines a node's page wrote are what the model says the two did: nothing differs, wide and narrow", () => {
        expect(historyAgainst(oneDrew(), oneDid(), OF)).toEqual({
            wrong: [],
            compared: 3,
            others: 0,
            said: ["Sold | prod.aurum/prod.argent | 1 prod.aurum | 4.172 | 0.0024 prod.aurum", "Order paid out #9 | prod.aurum/prod.argent | 25.024 prod.argent | — | —", "Enter pool | prod.aurum/prod.argent | 100 prod.aurum + 200 prod.argent | — | —"],
        });
        const two = historyAgainst(twoDrew(), twoDid(), OF);
        expect(two.wrong).toEqual([]);
        expect(two.compared).toBe(3);
        expect(two.said).toEqual(["Exit pool | 12.9874 prod.aurum + 53.5731366 prod.argent", "Enter pool | 12.83 prod.aurum + 54.22866185 prod.argent", "Bought | 28.3503 prod.aurum"]);
    });
    test.each([
        ["a sale written as a buy", 0, 1, "Bought", /^line 1 \(Sold\): the page says "Bought", not "Sold"$/],
        ["a trade's amount an atom off", 0, 3, "1.0001 prod.aurum", /^line 1 \(Sold\): the amount is "1.0001 prod.aurum"; the trade was of 10000 atoms of prod.aurum$/],
        ["a trade's amount in the other token", 0, 3, "4.17174441 prod.argent", /^line 1 \(Sold\): the amount is "4.17174441 prod.argent"/],
        ["a trade's amount of both tokens", 0, 3, "1 prod.aurum + 4.17174441 prod.argent", /^line 1 \(Sold\): the amount is/],
        ["a price beyond half of its last digit", 0, 4, "4.173", /^line 1 \(Sold\): the price is "4.173"; what was paid by what was got is 4.17174441$/],
        ["no price where there was a trade", 0, 4, "—", /^line 1 \(Sold\): the price is "—"/],
        ["a fee an atom off", 0, 5, "0.0025 prod.aurum", /^line 1 \(Sold\): the fee is "0.0025 prod.aurum"; it was 24 atoms of prod.aurum$/],
        ["a fee in the other token", 0, 5, "0.0024 prod.argent", /^line 1 \(Sold\): the fee is "0.0024 prod.argent"/],
        ["no fee where one was taken", 0, 5, "—", /^line 1 \(Sold\): the fee is "—"/],
        ["a fee of the same count of atoms, in the other token", 0, 5, "0.00000024 prod.argent", /^line 1 \(Sold\): the fee is "0.00000024 prod.argent"; it was 24 atoms of prod.aurum$/],
        ["another market's name", 0, 2, "prod.aurum/prod.cuprum", /^line 1 \(Sold\): the market is "prod.aurum\/prod.cuprum", not prod.aurum\/prod.argent$/],
        ["a payout of another order", 1, 1, "Order paid out #8", /^line 2 \(Order paid out\): the page says "Order paid out #8", not "Order paid out #9"$/],
        ["a payout that names no order", 1, 1, "Order paid out", /^line 2 \(Order paid out\): the page says "Order paid out", not "Order paid out #9"$/],
        ["a payout an atom off", 1, 3, "25.02400001 prod.argent", /^line 2 \(Order paid out\): the amount is "25.02400001 prod.argent"; it was 0 atoms of prod.aurum and 2502400000 of prod.argent$/],
        ["a payout with a token that was not paid", 1, 3, "10 prod.aurum + 25.024 prod.argent", /^line 2 \(Order paid out\): the amount is/],
        ["a payout with a second amount, of a token of neither name", 1, 3, "25.024 prod.argent + 3 prod.cuprum", /^line 2 \(Order paid out\): the amount is/],
        ["a pool's line with one token only", 2, 3, "100 prod.aurum", /^line 3 \(Enter pool\): the amount is "100 prod.aurum"; it was 1000000 atoms of prod.aurum and 20000000000 of prod.argent$/],
        ["a pool's line with the second token an atom off", 2, 3, "100 prod.aurum + 200.00000001 prod.argent", /^line 3 \(Enter pool\): the amount is/],
        ["a pool's line of a token of neither name", 2, 3, "100 prod.aurum + 200 prod.cuprum", /^line 3 \(Enter pool\): the amount is/],
        ["an entry written as an exit", 2, 1, "Exit pool", /^line 3 \(Enter pool\): the page says "Exit pool", not "Enter pool"$/],
    ])("%s is one difference, said with its line", (_name, at, cell, text, said) => {
        const { wrong, compared } = historyAgainst(with1(oneDrew(), at, cell, text), oneDid(), OF);
        expect(compared).toBe(3);
        expect(wrong).toHaveLength(1);
        expect(wrong[0]).toMatch(said);
    });
    test("a price is right to half of the last digit the page writes, however many it writes", () => {
        for (const text of ["4.172", "4.17", "4.1717", "4.17174441", "4"]) expect(historyAgainst(with1(oneDrew(), 0, 4, text), oneDid(), OF).wrong, text).toEqual([]);
        for (const text of ["4.171", "4.18", "4.1718", "5", "4.172 prod.argent", ""]) expect(historyAgainst(with1(oneDrew(), 0, 4, text), oneDid(), OF).wrong, text).toHaveLength(1);
    });
    test("the lines are compared in their order, newest first: two that changed places are two differences of kind", () => {
        const [a, b, c] = oneDrew();
        const { wrong } = historyAgainst([b, a, c], oneDid(), OF);
        expect(wrong).toEqual([expect.stringMatching(/^line 1 \(Sold\): the page has a line of the kind PAYOUT there/), expect.stringMatching(/^line 2 \(Order paid out\): the page has a line of the kind FILL there/)]);
    });
    test("a line too few, a line too many, and none where the person did things: said with both counts, and nothing is called compared", () => {
        const few = historyAgainst(oneDrew().slice(1), oneDid(), OF);
        expect(few.compared).toBe(0);
        expect(few.wrong).toEqual(["the page has 2 lines of the exchange's own (Order paid out #9; Enter pool), and the person did 3 things that are a line (Sold; Order paid out; Enter pool)"]);
        expect(historyAgainst([...oneDrew(), oneDrew()[2]], oneDid(), OF).wrong).toHaveLength(1);
        expect(historyAgainst([], oneDid(), OF)).toEqual({ wrong: ["the page has 0 lines of the exchange's own (none), and the person did 3 things that are a line (Sold; Order paid out; Enter pool)"], compared: 0, others: 0, said: [] });
        expect(historyAgainst([], [], OF)).toEqual({ wrong: [], compared: 0, others: 0, said: [] });
    });
    test("a deposit and a withdrawal are the wallet's transfers: counted apart, not compared, and they do not shift the lines that are", () => {
        const [a, b, c] = oneDrew();
        const drew = [line("WITHDRAW", ["t", "Withdraw", "—", "50 prod.argent", "—", "—"]), a, b, line("DEPOSIT", ["t", "Deposit", "—", "2,000 prod.argent", "—", "—"]), c];
        expect(historyAgainst(drew, oneDid(), OF)).toMatchObject({ wrong: [], compared: 3, others: 2 });
    });
    test("what the window's width hides is not compared; shown, the same words are", () => {
        const off = with1(with1(twoDrew(), 2, 4, "9.999"), 2, 5, "9 prod.argent");
        expect(historyAgainst(off, twoDid(), OF).wrong).toEqual([]);
        const shown = off.map((l) => ({ ...l, cells: l.cells.map((c) => ({ ...c, shown: true })) }));
        expect(historyAgainst(shown, twoDid(), OF).wrong).toEqual([expect.stringMatching(/^line 3 \(Bought\): the price is "9.999"/), expect.stringMatching(/^line 3 \(Bought\): the fee is "9 prod.argent"; it was 16130858 atoms of prod.argent$/)]);
        // (the buy as a node's wide page would write it: its fee is of the quote token)
        expect(historyAgainst(twoDrew().map((l) => ({ ...l, cells: l.cells.map((c) => ({ ...c, shown: true })) })), twoDid(), OF).wrong).toEqual([]);
        // (a line whose words or amount the window does not show says nothing a person could read)
        const blind = twoDrew().map((l, n) => (n === 0 ? { ...l, cells: l.cells.map((c, k) => (k === 3 ? { ...c, shown: false } : c)) } : l));
        expect(historyAgainst(blind, twoDid(), OF).wrong).toEqual([expect.stringMatching(/^line 1 \(Exit pool\): what it is, or its amount, is not drawn/)]);
    });
    test("a payout names its order: the one known; any one, where the number is not known; and none, where several were paid at once", () => {
        const paid = (words) => [line("PAYOUT", ["t", words, OF.pair, "25.024 prod.argent", "—", "—"])];
        const did = (says, order) => [{ what: "PAYOUT", says, base: 0n, quote: 2502400000n, ...(order === undefined ? {} : { order }) }];
        expect(historyAgainst(paid("Order paid out #9"), did("Order paid out", 9), OF).wrong).toEqual([]);
        expect(historyAgainst(paid("Order paid out #19"), did("Order paid out", 9), OF).wrong).toHaveLength(1);
        expect(historyAgainst(paid("Order paid out #412"), did("Order paid out"), OF).wrong).toEqual([]);
        expect(historyAgainst(paid("Order paid out"), did("Order paid out"), OF).wrong).toHaveLength(1);
        expect(historyAgainst(paid("Cancelled orders paid out"), did("Cancelled orders paid out", null), OF).wrong).toEqual([]);
        expect(historyAgainst(paid("Cancelled orders paid out #9"), did("Cancelled orders paid out", null), OF).wrong).toHaveLength(1);
    });
    test("a line of another market is read by that market's names and places", () => {
        const other = { pair: "BTC/USD", base: ["BTC", 8], quote: ["USD", 2] };
        const drew = [line("FILL", ["t", "Bought", "BTC/USD", "0.5 BTC", "67,250.10", "33.63 USD"]), oneDrew()[2]];
        const did = [{ what: "FILL", says: "Bought", base: 50000000n, quote: 3362505n, price: 67250.1, fee: [3363n, "quote"], of: other }, oneDid()[2]];
        expect(historyAgainst(drew, did, OF).wrong).toEqual([]);
        expect(historyAgainst(drew, [{ ...did[0], of: undefined }, did[1]], OF).wrong.length).toBeGreaterThan(0);
    });
});

// THE LINES BELOW ARE IN THE WORDS OF A PAGE THAT CALLS A TOKEN WHAT ITS MARKET CALLS IT, as two engines wrote the
// same cells of a person's History 390 wide on a chain (24 Dec 2026): Chromium with the space at a line's break,
// WebKit without it. The names are the ones the page's strip writes; the figures are that run's, to the atom.
const NAMED = { pair: "AURUM / ARGENT", base: ["AURUM", 4], quote: ["ARGENT", 8] };
const pooledDrew = (exit, enter) => [
    line("EXIT", ["Dec 25,4:34 PM", "Exit pool", "AURUM / ARGENT 0.21%", exit, "—", "—"], NARROW),
    line("ENTER", ["Dec 25,4:33 PM", "Enter pool", "AURUM / ARGENT 0.21%", enter, "—", "—"], NARROW),
];
const chromiumDrew = () => pooledDrew("12.9887 AURUM + 53.57614076 ARGENT", "12.8313 AURUM + 54.23175574 ARGENT");
const webkitDrew = () => pooledDrew("12.9887 AURUM +53.57614076 ARGENT", "12.8313 AURUM +54.23175574 ARGENT");
const pooledDid = () => [
    { what: "EXIT", says: "Exit pool", base: 129887n, quote: 5357614076n },
    { what: "ENTER", says: "Enter pool", base: 128313n, quote: 5423175574n },
];
/** Every cell of the lines shown, as a window wide enough shows them. */
const wideOf = (drew) => drew.map((l) => ({ ...l, cells: l.cells.map((c) => ({ ...c, shown: true })) }));

describe("the history's lines by the names the page calls the tokens, in each engine's own text", () => {
    test("Chromium's text of the lines is what the two did, word for word, in Chromium and where no engine is named", () => {
        expect(historyAgainst(chromiumDrew(), pooledDid(), NAMED, "chromium")).toMatchObject({ wrong: [], compared: 2 });
        expect(historyAgainst(chromiumDrew(), pooledDid(), NAMED)).toMatchObject({ wrong: [], compared: 2 });
    });
    test("WebKit's text of the same lines has no space where a cell's line breaks: in WebKit it is what the two did", () => {
        expect(historyAgainst(webkitDrew(), pooledDid(), NAMED, "webkit")).toMatchObject({ wrong: [], compared: 2 });
    });
    test("that text is a difference in Chromium, and where no engine is named: there every space is held", () => {
        expect(historyAgainst(webkitDrew(), pooledDid(), NAMED, "chromium").wrong).toHaveLength(2);
        expect(historyAgainst(webkitDrew(), pooledDid(), NAMED).wrong).toHaveLength(2);
    });
    test.each([
        ["two digits that changed places", 3, "12.9878 AURUM +53.57614076 ARGENT"],
        ["the second amount an atom off", 3, "12.9887 AURUM +53.57614077 ARGENT"],
        ["the two names changed over", 3, "12.9887 ARGENT +53.57614076 AURUM"],
        ["the two amounts changed over", 3, "53.57614076 AURUM +12.9887 ARGENT"],
        ["a token of neither name", 3, "12.9887 AURUM +53.57614076 CUPRUM"],
        ["one token only", 3, "12.9887 AURUM"],
        ["another market's name", 2, "AURUM / CUPRUM 0.21%"],
        ["the names of the market the other way round", 2, "ARGENT / AURUM 0.21%"],
        ["an exit written as an entry", 1, "Enter pool"],
    ])("in WebKit %s is still one difference", (_name, cell, text) => {
        const { wrong, compared } = historyAgainst(wideOf(with1(webkitDrew(), 0, cell, text)), pooledDid(), NAMED, "webkit");
        expect(compared).toBe(2);
        expect(wrong).toHaveLength(1);
        expect(wrong[0]).toMatch(/^line 1 \(Exit pool\): /);
    });
    test("a trade and a payout by those names, in WebKit: the amount, the fee in its own token, the order's number", () => {
        const drew = [
            line("FILL", ["Dec 25,4:34 PM", "Sold", "AURUM / ARGENT 0.21%", "1 AURUM", "4.172", "0.0022 AURUM"]),
            line("PAYOUT", ["Dec 25,4:33 PM", "Order paid out #1", "AURUM / ARGENT 0.21%", "25.024 ARGENT", "—", "—"]),
        ];
        const did = [
            { what: "FILL", says: "Sold", base: 10000n, quote: 417174441n, price: 417174441 / 10000 / 1e4, fee: [22n, "base"] },
            { what: "PAYOUT", says: "Order paid out", order: "1", base: 0n, quote: 2502400000n },
        ];
        expect(historyAgainst(drew, did, NAMED, "webkit").wrong).toEqual([]);
        // (the same lines with the space lost at a break: "1AURUM", "Order paid out#1")
        expect(historyAgainst(with1(with1(drew, 0, 3, "1AURUM"), 1, 1, "Order paid out#1"), did, NAMED, "webkit").wrong).toEqual([]);
        expect(historyAgainst(with1(drew, 0, 5, "0.0022 ARGENT"), did, NAMED, "webkit").wrong).toEqual([expect.stringMatching(/^line 1 \(Sold\): the fee is "0.0022 ARGENT"/)]);
        expect(historyAgainst(with1(drew, 0, 3, "2 AURUM"), did, NAMED, "webkit").wrong).toEqual([expect.stringMatching(/^line 1 \(Sold\): the amount is "2 AURUM"/)]);
        expect(historyAgainst(with1(drew, 1, 1, "Order paid out #2"), did, NAMED, "webkit").wrong).toEqual([expect.stringMatching(/^line 2 \(Order paid out\): the page says "Order paid out #2"/)]);
    });
});

describe("the person's orders that rest, in the history", () => {
    const wide = () => [{ cells: [{ text: "prod.aurum/prod.argent #12", shown: true }, { text: "Buy", shown: true }, { text: "1.400", shown: true }, { text: "10 prod.aurum", shown: true }, { text: "—", shown: true }] }];
    const narrow = () => [{ cells: [{ text: "prod.aurum/prod.argent #12 Buy", shown: true }, { text: "Buy", shown: false }, { text: "1.400", shown: false }, { text: "10 prod.aurum", shown: true }, { text: "—", shown: true }] }];
    const did = [{ side: "Buy", left: 100000n }];
    const put = (rows, cell, text) => rows.map((r) => ({ cells: r.cells.map((c, k) => (k === cell ? { ...c, text } : c)) }));
    test("a bid that rests, as a node's page wrote it wide and narrow: its side, what is left to the atom, nothing to collect", () => {
        expect(restingAgainst(wide(), did, OF)).toEqual([]);
        expect(restingAgainst(narrow(), did, OF)).toEqual([]);
        expect(restingAgainst([], [], OF)).toEqual([]);
    });
    test("the other side, another amount left, something to collect, and an order too many or too few are each said", () => {
        expect(restingAgainst(put(wide(), 1, "Sell"), did, OF)).toEqual([expect.stringMatching(/^resting order 1: the page does not say Buy/)]);
        expect(restingAgainst(put(narrow(), 0, "prod.aurum/prod.argent #12 Sell"), did, OF)).toEqual([expect.stringMatching(/^resting order 1: the page does not say Buy/)]);
        expect(restingAgainst(put(wide(), 3, "9.9999 prod.aurum"), did, OF)).toEqual([expect.stringMatching(/^resting order 1: what is left is "9.9999 prod.aurum"; 100000 atoms of prod.aurum rest/)]);
        expect(restingAgainst(put(wide(), 3, "10 prod.argent"), did, OF)).toHaveLength(1);
        expect(restingAgainst(put(wide(), 4, "3 prod.aurum"), did, OF)).toEqual([expect.stringMatching(/^resting order 1: "3 prod.aurum" is said to be ready to collect/)]);
        expect(restingAgainst([], did, OF)).toEqual(["the page has 0 resting orders, and the person has 1 (Buy 100000)"]);
        expect(restingAgainst([...wide(), ...wide()], did, OF)).toHaveLength(1);
        expect(restingAgainst(wide(), [], OF)).toEqual(["the page has 1 resting orders, and the person has 0 (none)"]);
    });
    test("by the names the page calls the tokens: in WebKit with the spaces left out, in Chromium word for word", () => {
        // (narrow, as each engine wrote the order's own cell: its side is the cell's second line)
        const row = (first) => [{ cells: [{ text: first, shown: true }, { text: "Buy", shown: false }, { text: "1.400", shown: false }, { text: "10 AURUM", shown: true }, { text: "—", shown: true }] }];
        expect(restingAgainst(row("AURUM / ARGENT 0.21% #4 Buy"), did, NAMED, "chromium")).toEqual([]);
        expect(restingAgainst(row("AURUM / ARGENT 0.21% #4Buy"), did, NAMED, "webkit")).toEqual([]);
        expect(restingAgainst(row("AURUM / ARGENT 0.21% #4Buy"), did, NAMED, "chromium")).toEqual([expect.stringMatching(/^resting order 1: the page does not say Buy/)]);
        expect(restingAgainst(row("AURUM / ARGENT 0.21% #4Sell"), did, NAMED, "webkit")).toEqual([expect.stringMatching(/^resting order 1: the page does not say Buy/)]);
        expect(restingAgainst(put(row("AURUM / ARGENT 0.21% #4Buy"), 3, "10AURUM"), did, NAMED, "webkit")).toEqual([]);
        expect(restingAgainst(put(row("AURUM / ARGENT 0.21% #4Buy"), 3, "10 ARGENT"), did, NAMED, "webkit")).toEqual([expect.stringMatching(/^resting order 1: what is left is "10 ARGENT"/)]);
        expect(restingAgainst(put(row("AURUM / ARGENT 0.21% #4Buy"), 3, "1 AURUM"), did, NAMED, "webkit")).toEqual([expect.stringMatching(/^resting order 1: what is left is "1 AURUM"/)]);
    });
});

describe("a run: its engine, where it stops, how it ends", () => {
    test("the engine is named, and is one of the two: any other name, and none, is refused with what to say", () => {
        expect(engineOf("chromium")).toBe("chromium");
        expect(engineOf("webkit")).toBe("webkit");
        for (const named of ["firefox", "Chromium", "webkit ", "safari", "", "chromium,webkit"]) expect(() => engineOf(named), named).toThrow(`ENGINE is "${named}": a run walks one engine and names it, ENGINE=chromium or ENGINE=webkit`);
        expect(() => engineOf(undefined)).toThrow("ENGINE is not set: a run walks one engine and names it, ENGINE=chromium or ENGINE=webkit");
    });
    test("a run is stopped only at one of the walk's own places: none asked is none, a name that is no place is refused", () => {
        expect(stopOf(undefined)).toBeUndefined();
        expect(stopOf("")).toBeUndefined();
        for (const place of STOPS) expect(stopOf(place)).toBe(place);
        expect(STOPS).toEqual(["tokens", "open", "read", "said", "figure", "take"]);
        expect(() => stopOf("taek")).toThrow('STOP is "taek": the walk can be stopped after tokens, open, read, said, figure, take, and nowhere else');
        expect(() => stopOf("1")).toThrow(/nowhere else/);
    });
    test("each walk has its own places, by its file: a place of one walk is refused by the other, and a walk with none refuses every place", () => {
        expect(stopsOf("/somewhere/ui/e2e/ex-walk.mjs")).toBe(STOPS);
        expect(stopsOf("/somewhere/ui/e2e/ex-walk-margin.mjs")).toEqual(["tokens", "market", "pool", "one-in", "one-order", "one-refused", "one-part", "one-all", "two-in", "two-order", "two-refused", "two-part", "two-all"]);
        for (const other of ["/somewhere/ui/e2e/ex-walk-moving.mjs", "/somewhere/ex-walk.mjs/chain.mjs", "", undefined]) expect(stopsOf(other), String(other)).toEqual([]);
        for (const place of MARGIN_STOPS) expect(stopOf(place, MARGIN_STOPS)).toBe(place);
        expect(() => stopOf("figure", MARGIN_STOPS)).toThrow('STOP is "figure": the walk can be stopped after tokens, market, pool, one-in, one-order, one-refused, one-part, one-all, two-in, two-order, two-refused, two-part, two-all, and nowhere else');
        expect(() => stopOf("tokens", [])).toThrow('STOP is "tokens": this walk can be stopped nowhere');
        expect(stopOf(undefined, [])).toBeUndefined();
    });
    test("the margin walk ends by the same rule under its own name: whole, 0 or 1; stopped where asked, never 0", () => {
        expect(verdict({ walk: "ex margin node walk", engine: "webkit", ok: 55, fail: 0, reds: 0, seconds: "248" })).toEqual({ line: "ex margin node walk webkit: 55 passed, 0 failed (0 red), 248 s", code: 0 });
        expect(verdict({ walk: "ex margin node walk", engine: "webkit", ok: 54, fail: 1, reds: 0, seconds: "248" }).code).toBe(1);
        expect(verdict({ walk: "ex margin node walk", engine: "chromium", ok: 12, fail: 0, reds: 0, seconds: "80", stopped: "pool" })).toEqual({ line: 'ex margin node walk chromium: stopped at "pool" as asked (STOP), NOT THE WHOLE WALK: 12 passed, 0 failed (0 red), 80 s', code: 3 });
        expect(verdict({ walk: "ex margin node walk", engine: "chromium", ok: 12, fail: 1, reds: 0, seconds: "80", stopped: "pool" }).code).toBe(1);
    });
    test("a whole walk ends as it always did: 0 where nothing failed and nothing is red, 1 otherwise, a red counted as one failure", () => {
        expect(verdict({ engine: "chromium", ok: 40, fail: 0, reds: 0, seconds: "612" })).toEqual({ line: "ex walk chromium: 40 passed, 0 failed (0 red), 612 s", code: 0 });
        expect(verdict({ engine: "webkit", ok: 38, fail: 1, reds: 0, seconds: "600" })).toEqual({ line: "ex walk webkit: 38 passed, 1 failed (0 red), 600 s", code: 1 });
        expect(verdict({ engine: "webkit", ok: 39, fail: 0, reds: 2, outside: 1, seconds: "600" })).toEqual({ line: "ex walk webkit: 39 passed, 1 failed (2 red, 1 of them outside Ex), 600 s", code: 1 });
    });
    test("a run stopped where it was asked to is NOT the whole walk: its line says so before its counts, and its code is never 0", () => {
        const stopped = verdict({ engine: "chromium", ok: 9, fail: 0, reds: 0, seconds: "140", stopped: "read" });
        expect(stopped).toEqual({ line: 'ex walk chromium: stopped at "read" as asked (STOP), NOT THE WHOLE WALK: 9 passed, 0 failed (0 red), 140 s', code: 3 });
        expect(verdict({ engine: "chromium", ok: 9, fail: 1, reds: 0, seconds: "140", stopped: "read" }).code).toBe(1);
        expect(verdict({ engine: "chromium", ok: 9, fail: 0, reds: 1, seconds: "140", stopped: "read" })).toEqual({ line: 'ex walk chromium: stopped at "read" as asked (STOP), NOT THE WHOLE WALK: 9 passed, 1 failed (1 red), 140 s', code: 1 });
    });
});

describe("the walk's note, and the chain it is of", () => {
    const A = "3f9a0c5d2e7b4816a0c5d2e7b48163f9a0c5d2e7b48163f9a0c5d2e7b4816aa01";
    const B = "77aa0c5d2e7b4816a0c5d2e7b48163f9a0c5d2e7b48163f9a0c5d2e7b4816bb02";
    test("the chain's id is the node's own word: a JSON string of hex from an answer of 200, lower case; anything else is no id", () => {
        expect(chainIdOf(200, JSON.stringify(A.toUpperCase()))).toBe(A);
        expect(chainIdOf(200, `"${A}"\n`)).toBe(A);
        expect(() => chainIdOf(401, JSON.stringify(A))).toThrow("the node did not say which chain it is: /common/chainid answered 401");
        expect(() => chainIdOf(200, "<!doctype html><title>Sign in</title>")).toThrow(/answered 200, "<!doctype html>/);
        expect(() => chainIdOf(200, '"not hex at all, though a string"')).toThrow(/did not say which chain/);
        expect(() => chainIdOf(200, '"c0ffee"')).toThrow(/did not say which chain/);
        expect(() => chainIdOf(200, JSON.stringify({ chain: A }))).toThrow(/did not say which chain/);
        expect(() => chainIdOf(200, "")).toThrow(/did not say which chain/);
    });
    test("with no note, a new one of this chain; a note of this chain is the one used, as it is", () => {
        expect(noteOf(undefined, A, "the note")).toEqual({ chain: A, runs: 0 });
        const kept = { chain: A, runs: 4, base: 2, quote: 3, market: 1 };
        expect(noteOf(JSON.stringify(kept), A, "the note")).toEqual(kept);
    });
    test("a note of another chain is refused, loudly, and nothing of it is used", () => {
        const other = JSON.stringify({ chain: B, runs: 4, base: 2, quote: 3, market: 1 });
        expect(() => noteOf(other, A, "setup.json in the walk's folder")).toThrow(/^THE WALK'S NOTE IS OF ANOTHER CHAIN and is not used: setup\.json in the walk's folder was written on chain 77aa0c5d2e7b4816…, and this chain is 3f9a0c5d2e7b4816…\./);
    });
    test("a note that names no chain (an earlier walk's) is refused as another chain's, and so is one that is no note", () => {
        expect(() => noteOf(JSON.stringify({ runs: 4, base: 2, quote: 3, market: 1 }), A, "the note")).toThrow(/^THE WALK'S NOTE IS OF ANOTHER CHAIN and is not used: the note was written on a chain it does not name \(an earlier walk's note\)/);
        for (const text of ["", "{", "[]", "null", '"a note"', JSON.stringify({ chain: A }), JSON.stringify({ chain: A, runs: "4" })]) expect(() => noteOf(text, A, "the note"), text).toThrow(/^THE WALK'S NOTE IS NOT A NOTE and is not used: the note\./);
        expect(() => noteOf(undefined, "", "the note")).toThrow("the walk's note is asked for with no chain named");
    });
});

describe("what a page of the wallet's says it moves", () => {
    const out = "Wallet @oneaetu52 This app asks to move your tokens @ex Take 50.00000000 prod.argent out of your account at @ex into your balance.";
    const into = "Wallet @oneaetu52 This app asks to move your tokens @ex Move 2,000.00000000 prod.argent from your balance to your account at @ex.";
    test("the amount, to the atom, of the token asked about, the way asked about", () => {
        expect(walletMoves(out, "out", "argent", 8)).toBe(5000000000n);
        expect(walletMoves(into, "in", "argent", 8)).toBe(200000000000n);
    });
    test("a page that says the other way, another token, or nothing of it, moves nothing of that; and no page moves nothing", () => {
        expect(walletMoves(out, "in", "argent", 8)).toBeNull();
        expect(walletMoves(into, "out", "argent", 8)).toBeNull();
        expect(walletMoves(out, "out", "aurum", 4)).toBeNull();
        expect(walletMoves("Wallet @oneaetu52 This app asks to read your balances @ex", "out", "argent", 8)).toBeNull();
        expect(walletMoves(undefined, "out", "argent", 8)).toBeNull();
        expect(walletMoves(out.replace("50.00000000", "5.00000000"), "out", "argent", 8)).toBe(500000000n);
    });
});

describe("a panel that has drawn, and one that has not yet", () => {
    const nothing = { lines: [], resting: [], mark: "" };
    test("the History has answered where it has lines, resting orders, its mark, or its own words for none", () => {
        expect(historyAnswer({ ...nothing, lines: [{}, {}] }, "")).toBe("2 lines, 0 resting orders");
        expect(historyAnswer({ ...nothing, resting: [{}] }, "")).toBe("0 lines, 1 resting orders");
        expect(historyAnswer({ lines: [{}], resting: [], mark: "Not live" }, "")).toBe('1 lines, 0 resting orders, marked "Not live"');
        expect(historyAnswer({ ...nothing, mark: "Not available" }, "Not available Refresh")).toBe('marked "Not available"');
        expect(historyAnswer(nothing, " No history yet ")).toBe("No history yet");
    });
    test("a History that has drawn nothing yet has not answered: an empty state with no words, no empty state, or another panel's words", () => {
        expect(historyAnswer(nothing, "")).toBeUndefined();
        expect(historyAnswer(nothing, undefined)).toBeUndefined();
        expect(historyAnswer(nothing, "No open orders")).toBeUndefined();
        expect(historyAnswer(nothing, "Deposit")).toBeUndefined();
    });
});
