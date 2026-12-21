// WHAT THE EXCHANGE'S NODE WALK DECIDES WITH NO BROWSER AND NO CHAIN (ex-walk.mjs, walk-lib.mjs). Given texts and
// figures, answering words: tested by walk-rules.test.mjs in the page's unit gate. One function here is run IN the
// page (`readHistory`: how the History that is drawn is read): the mock walk (ex-mock.mjs) holds it, and the rule that
// reads its answer, to the page as it is built.

// ------------------------------------------------------------------ signed out: what is left of a person, and the way back
/**
 * THE FIGURES OF A PERSON'S PAGE THAT ARE THEIRS TO A READER: of the cells given (their balances as their page wrote
 * them), the numbers of eight digits or more. A shorter one (1,000; 50) is also a price, a fee or a pool's size on
 * any visitor's page, and names nobody.
 */
export const marksOf = (cells) => [...new Set(cells.map((cell) => String(cell).trim()).filter((cell) => /^[\d,]+(\.\d+)?$/.test(cell) && cell.replace(/\D/g, "").length >= 8))];
/** WHAT OF THOSE IS DRAWN: `texts`, the words of EVERY document of a tab (its page and each frame, `{ where, text }`). Each one found, with where. */
export const shownOf = (texts, marks) => texts.flatMap(({ where, text }) => marks.filter((mark) => String(text).includes(mark)).map((mark) => `"${mark}" in ${where}`));
/**
 * WHERE THE SIGN-IN PAGE BRINGS THE PERSON BACK TO IS THE EXCHANGE AT THE PLACE ASKED FOR: the exchange's own address
 * with that place (the node sent the tab on), or Home's address of the exchange at that place (Home did, with its
 * own address as where to come back to). `app`, `path`: what the sign-in page was told. `place`: path and query.
 */
export const comesBackTo = (app, path, place) => (app === "ex" && path === place) || (app === "home" && path === `/@ex${place}`);

/** A figure a page shows, as atoms of a token of so many places. */
export const atoms = (text, places) => {
    const [whole, part = ""] = String(text).replace(/[,\s]/g, "").split(".");
    return BigInt(whole || "0") * 10n ** BigInt(places) + BigInt((part + "0".repeat(places)).slice(0, places) || "0");
};

// ------------------------------------------------------------------ the history, against what the person did
/**
 * RUN IN THE PAGE, on the account's panel (`#acct`): THE HISTORY AS IT IS DRAWN NOW. Its lines, newest first, each
 * `{ what, cells }`: the kind the page marks the line with, and its cells in the table's order, each with its words
 * and whether the window shows it (a column the window's width hides has words in the page and none for a reader).
 * Its resting orders the same way, `{ cells }`. `mark`: the page's own word over a list that is not what the exchange
 * holds now ("Not available", "Not live"), or none.
 */
export const readHistory = (acct) => {
    const cells = (tr) => [...tr.children].map((td) => ({ text: td.innerText.replace(/\s+/g, " ").trim(), shown: td.getClientRects().length > 0 }));
    return {
        lines: [...acct.querySelectorAll("#hlines tbody tr[data-seq]")].map((tr) => ({ what: tr.getAttribute("data-what"), cells: cells(tr) })),
        resting: [...acct.querySelectorAll("#hresting tbody tr[data-resting]")].map((tr) => ({ cells: cells(tr) })),
        mark: (acct.querySelector(".unread .badge")?.innerText ?? "").replace(/\s+/g, " ").trim(),
    };
};
const OWN = ["FILL", "PAYOUT", "ENTER", "EXIT"];
const literal = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
/** "12.83 prod.aurum" as atoms of that token; null: it is not an amount of it. */
const part = (text, [name, places]) => {
    const m = new RegExp(`^([\\d,]+(?:\\.\\d+)?) ${literal(name)}$`).exec(text);
    return m ? atoms(m[1], places) : null;
};
/**
 * THE HISTORY'S LINES AS THE PAGE SAYS THEM, AGAINST WHAT THE PERSON DID.
 *
 * `lines`: the page's lines, newest first (`readHistory`), cells in the table's order: Time, What, Market, Amount,
 * Price, Fee. A cell the window's width hides is not something the page says, and is not compared.
 * `wanted`: what the person did that is a line of the exchange's own, newest first, each `{ what, says, base, quote,
 * price, fee, order, of }`: the kind; its words ("Bought", "Sold", "Order paid out", "Cancelled orders paid out",
 * "Enter pool", "Exit pool"); atoms of the base and of the quote token (0n: none of it); for a trade its price as a
 * person reads it (the quote paid by the base got) and its fee, `[atoms, "base" | "quote"]`; for a payout the order
 * paid (its number; null: of several, and the line names none; not given: one order whose number is not known here).
 * `of`: `{ pair, base: [name, places], quote: [name, places] }`, the market's names (a line's own `of` goes first).
 *
 * Compared, each line with the one at its place: the kind; the words; the market's name; the amount, to the atom (a
 * trade's: of the base token alone; a payout's and a pool's: of each token that is in it, and no other); a trade's
 * price, to half of the last digit written; a trade's fee, to the atom, in the token it was taken in. Lines that are
 * not the exchange's own (a deposit, a withdrawal: the wallet's transfers) are counted, and not compared.
 * Answers `{ wrong, compared, others, said }`: every difference in words; how many lines were compared; how many
 * were not the exchange's own; each line of the exchange's own as the page says it.
 */
export const historyAgainst = (lines, wanted, of) => {
    const own = lines.filter((line) => OWN.includes(line.what));
    const others = lines.length - own.length;
    const told = (line) => line.cells.filter((cell) => cell.shown).map((cell) => cell.text).slice(1).join(" | "); // prettier-ignore
    const said = own.map(told);
    if (own.length !== wanted.length) {
        const have = own.map((line) => line.cells[1]?.text ?? line.what).join("; ") || "none";
        return { wrong: [`the page has ${own.length} lines of the exchange's own (${have}), and the person did ${wanted.length} things that are a line (${wanted.map((want) => want.says).join("; ") || "none"})`], compared: 0, others, said };
    }
    const wrong = [];
    own.forEach((line, at) => {
        const want = wanted[at], o = want.of ?? of, nth = `line ${at + 1} (${want.says})`, miss = (text) => void wrong.push(`${nth}: ${text}`); // prettier-ignore
        const [, what, market, amount, price, fee] = line.cells;
        if (line.what !== want.what) return miss(`the page has a line of the kind ${line.what} there ("${told(line)}"), not ${want.what}`);
        if (!what?.shown || !amount?.shown) return miss(`what it is, or its amount, is not drawn ("${told(line)}")`);
        const words = want.what !== "PAYOUT" || want.order === null ? `^${literal(want.says)}$` : `^${literal(want.says)} #${want.order === undefined ? "\\d+" : literal(String(want.order))}$`;
        if (!new RegExp(words).test(what.text)) miss(`the page says "${what.text}", not "${want.says}${want.what === "PAYOUT" && want.order !== null ? ` #${want.order ?? "(its order)"}` : ""}"`);
        if (market?.shown && !market.text.includes(o.pair)) miss(`the market is "${market.text}", not ${o.pair}`);
        // THE AMOUNT: a trade's is of the base token alone; a payout's and a pool's is of each token that is in it, joined by " + ".
        const parts = amount.text.split(" + ");
        if (want.what === "FILL") {
            if (part(amount.text, o.base) !== want.base) miss(`the amount is "${amount.text}"; the trade was of ${want.base} atoms of ${o.base[0]}`);
        } else {
            const base = parts.map((text) => part(text, o.base)).find((n) => n !== null) ?? 0n;
            const quote = parts.map((text) => part(text, o.quote)).find((n) => n !== null) ?? 0n;
            const tokens = parts.length <= 2 && parts.every((text) => part(text, o.base) !== null || part(text, o.quote) !== null) && parts.length === (want.base ? 1 : 0) + (want.quote ? 1 : 0);
            if (!tokens || base !== want.base || quote !== want.quote) miss(`the amount is "${amount.text}"; it was ${want.base} atoms of ${o.base[0]} and ${want.quote} of ${o.quote[0]}`);
        }
        if (want.what !== "FILL") return;
        // THE PRICE: the person's own, the quote paid by the base got, to half of the last digit the page writes.
        if (price?.shown) {
            const text = price.text.replace(/,/g, ""), places = (text.split(".")[1] ?? "").length; // prettier-ignore
            if (!/^\d+(\.\d+)?$/.test(text) || Math.abs(Number(text) - want.price) > 0.5 / 10 ** places + 1e-9) miss(`the price is "${price.text}"; what was paid by what was got is ${want.price}`);
        }
        // THE FEE: of the token it was taken in, to the atom; none taken, none written.
        if (fee?.shown) {
            const [taken, token] = want.fee;
            if (taken === 0n ? fee.text !== "—" : part(fee.text, o[token]) !== taken) miss(`the fee is "${fee.text}"; it was ${taken} atoms of ${o[token][0]}`);
        }
    });
    return { wrong, compared: own.length, others, said };
};
/**
 * THE PERSON'S ORDERS THAT REST, the history's first group, as the page says them: `rows` in the page's order (newest
 * first; `readHistory`), cells in the table's order: Open order, Side, Price, Amount left, To collect. `wanted`, each
 * `{ side: "Buy" | "Sell", left }`: what still rests, in atoms of the base token; nothing of it was bought, so
 * nothing is to collect. Answers every difference in words.
 */
export const restingAgainst = (rows, wanted, of) => {
    if (rows.length !== wanted.length) return [`the page has ${rows.length} resting orders, and the person has ${wanted.length} (${wanted.map((want) => `${want.side} ${want.left}`).join("; ") || "none"})`];
    const wrong = [];
    rows.forEach((row, at) => {
        const want = wanted[at], told = row.cells.filter((cell) => cell.shown).map((cell) => cell.text).join(" | "); // prettier-ignore
        const [order, side, , left, collect] = row.cells;
        // (Narrow, the side is a second line of the order's own cell: wherever the window shows it, it is that side's word.)
        if (![order, side].some((cell) => cell?.shown && new RegExp(`(^| )${want.side}$`).test(cell.text))) wrong.push(`resting order ${at + 1}: the page does not say ${want.side} ("${told}")`);
        if (!left?.shown || part(left.text, of.base) !== want.left) wrong.push(`resting order ${at + 1}: what is left is "${left?.shown ? left.text : ""}"; ${want.left} atoms of ${of.base[0]} rest ("${told}")`);
        if (!collect?.shown || collect.text !== "—") wrong.push(`resting order ${at + 1}: "${collect?.shown ? collect.text : ""}" is said to be ready to collect, and nothing of it was bought ("${told}")`);
    });
    return wrong;
};
