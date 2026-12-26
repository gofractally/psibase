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
/** A text with its spaces left out. */
const tight = (text) => String(text ?? "").replace(/\s/g, "");
/**
 * WHETHER A CELL'S WORDS ARE HELD TO WHAT IS WANTED WITH THEIR SPACES LEFT OUT: in WebKit, and in no other engine.
 * Where a cell's line breaks, WebKit's text of the cell has no space at the break: a cell 390 wide that Chromium
 * reads as "12.9887 AURUM + 53.57614076 ARGENT" WebKit reads as "12.9887 AURUM +53.57614076 ARGENT", and a time
 * as "Dec 25,4:34 PM" (a walk on a node, 24 Dec 2026). A space there says nothing of what a person sees. In
 * Chromium, and where no engine is named, every cell is compared word for word, spaces and all. The digits, the
 * names and their order are compared in both.
 */
const spaceless = (engine) => engine === "webkit";
/** "12.83 AURUM" as atoms of that token; null: it is not an amount of it. (`loose`: the spaces left out, `spaceless`.) */
const part = (text, [name, places], loose = false) => {
    const m = loose ? new RegExp(`^([\\d,]+(?:\\.\\d+)?)${literal(tight(name))}$`).exec(tight(text)) : new RegExp(`^([\\d,]+(?:\\.\\d+)?) ${literal(name)}$`).exec(text);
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
 * `of`: `{ pair, base: [name, places], quote: [name, places] }`, the market's names AS THE PAGE CALLS THEM THERE (a
 * line's own `of` goes first): the two tokens by the names the market's strip writes, the pair as a line's market
 * cell writes it ("AURUM / ARGENT").
 * `engine`: the engine that drew the lines. In WebKit the words are compared with their spaces left out
 * (`spaceless`, and why); in any other, and where none is named, word for word.
 *
 * Compared, each line with the one at its place: the kind; the words; the market's name; the amount, to the atom (a
 * trade's: of the base token alone; a payout's and a pool's: of each token that is in it, and no other); a trade's
 * price, to half of the last digit written; a trade's fee, to the atom, in the token it was taken in. Lines that are
 * not the exchange's own (a deposit, a withdrawal: the wallet's transfers) are counted, and not compared.
 * Answers `{ wrong, compared, others, said }`: every difference in words; how many lines were compared; how many
 * were not the exchange's own; each line of the exchange's own as the page says it.
 */
export const historyAgainst = (lines, wanted, of, engine) => {
    const loose = spaceless(engine);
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
        if (!(loose ? new RegExp(words.replace(/ /g, "")).test(tight(what.text)) : new RegExp(words).test(what.text))) miss(`the page says "${what.text}", not "${want.says}${want.what === "PAYOUT" && want.order !== null ? ` #${want.order ?? "(its order)"}` : ""}"`);
        if (market?.shown && !(loose ? tight(market.text).includes(tight(o.pair)) : market.text.includes(o.pair))) miss(`the market is "${market.text}", not ${o.pair}`);
        // THE AMOUNT: a trade's is of the base token alone; a payout's and a pool's is of each token that is in it, joined by " + ".
        const parts = loose ? tight(amount.text).split("+") : amount.text.split(" + ");
        if (want.what === "FILL") {
            if (part(amount.text, o.base, loose) !== want.base) miss(`the amount is "${amount.text}"; the trade was of ${want.base} atoms of ${o.base[0]}`);
        } else {
            const base = parts.map((text) => part(text, o.base, loose)).find((n) => n !== null) ?? 0n;
            const quote = parts.map((text) => part(text, o.quote, loose)).find((n) => n !== null) ?? 0n;
            const tokens = parts.length <= 2 && parts.every((text) => part(text, o.base, loose) !== null || part(text, o.quote, loose) !== null) && parts.length === (want.base ? 1 : 0) + (want.quote ? 1 : 0);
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
            if (taken === 0n ? fee.text !== "—" : part(fee.text, o[token], loose) !== taken) miss(`the fee is "${fee.text}"; it was ${taken} atoms of ${o[token][0]}`);
        }
    });
    return { wrong, compared: own.length, others, said };
};
/**
 * THE PERSON'S ORDERS THAT REST, the history's first group, as the page says them: `rows` in the page's order (newest
 * first; `readHistory`), cells in the table's order: Open order, Side, Price, Amount left, To collect. `wanted`, each
 * `{ side: "Buy" | "Sell", left }`: what still rests, in atoms of the base token; nothing of it was bought, so
 * nothing is to collect. `of`, `engine`: as `historyAgainst` takes them. Answers every difference in words.
 */
export const restingAgainst = (rows, wanted, of, engine) => {
    const loose = spaceless(engine);
    if (rows.length !== wanted.length) return [`the page has ${rows.length} resting orders, and the person has ${wanted.length} (${wanted.map((want) => `${want.side} ${want.left}`).join("; ") || "none"})`];
    const wrong = [];
    rows.forEach((row, at) => {
        const want = wanted[at], told = row.cells.filter((cell) => cell.shown).map((cell) => cell.text).join(" | "); // prettier-ignore
        const [order, side, , left, collect] = row.cells;
        // (Narrow, the side is a second line of the order's own cell: wherever the window shows it, it is that side's word.)
        // (WebKit's text of that cell has no space at the break between its two lines: there the side is what the cell ends with.)
        if (![order, side].some((cell) => cell?.shown && (loose ? tight(cell.text).endsWith(want.side) : new RegExp(`(^| )${want.side}$`).test(cell.text)))) wrong.push(`resting order ${at + 1}: the page does not say ${want.side} ("${told}")`);
        if (!left?.shown || part(left.text, of.base, loose) !== want.left) wrong.push(`resting order ${at + 1}: what is left is "${left?.shown ? left.text : ""}"; ${want.left} atoms of ${of.base[0]} rest ("${told}")`);
        if (!collect?.shown || collect.text !== "—") wrong.push(`resting order ${at + 1}: "${collect?.shown ? collect.text : ""}" is said to be ready to collect, and nothing of it was bought ("${told}")`);
    });
    return wrong;
};

// ------------------------------------------------------------------ a run: its engine, where it stops, how it ends
/** THE ENGINE A RUN WALKS IS NAMED, and is one of the two: nothing else is taken for either, and none is guessed. */
export const engineOf = (named) => {
    if (named === "chromium" || named === "webkit") return named;
    throw new Error(`ENGINE is ${named === undefined ? "not set" : `"${named}"`}: a run walks one engine and names it, ENGINE=chromium or ENGINE=webkit`);
};
/** The places the exchange's walk (ex-walk.mjs) can be stopped after (STOP=<place>), in their order. */
export const STOPS = ["tokens", "open", "read", "said", "figure", "take"];
/** The margin walk's (ex-walk-margin.mjs), in their order: three of its own, then five for each borrower it walks (EX_WHO: one, two). */
export const MARGIN_STOPS = ["tokens", "market", "pool", ...["one", "two"].flatMap((who) => ["in", "order", "refused", "part", "all"].map((place) => `${who}-${place}`))];
/**
 * EACH WALK HAS ITS OWN PLACES, found by the walk's file (the script node was started with): a place of one walk is
 * no place of another's. A walk that is not listed has none, and can be stopped nowhere.
 */
export const stopsOf = (script) => ({ "ex-walk.mjs": STOPS, "ex-walk-margin.mjs": MARGIN_STOPS })[String(script ?? "").split(/[\\/]/).pop()] ?? [];
/** Where this run is asked to stop: one of the walk's places (`places`), or nowhere. A name that is no place is refused, not walked past. */
export const stopOf = (named, places = STOPS) => {
    if (named === undefined || named === "") return undefined;
    if (places.includes(named)) return named;
    throw new Error(places.length ? `STOP is "${named}": the walk can be stopped after ${places.join(", ")}, and nowhere else` : `STOP is "${named}": this walk can be stopped nowhere`);
};
/**
 * HOW A RUN ENDS: its last line and its exit code. `walk`: the walk's name, which its last line begins with. A run
 * that was stopped where it was asked to IS NOT THE WHOLE WALK, whichever walk it is: its line says so first, and its
 * code is not 0 (3 where nothing failed: not all of it was walked; 1 where something did, as always).
 */
export const verdict = ({ walk = "ex walk", engine, ok, fail, reds, outside = 0, seconds, stopped }) => {
    const failed = fail + (reds ? 1 : 0);
    const counted = `${ok} passed, ${failed} failed (${reds} red${outside ? `, ${outside} of them outside Ex` : ""}), ${seconds} s`;
    if (stopped) return { line: `${walk} ${engine}: stopped at "${stopped}" as asked (STOP), NOT THE WHOLE WALK: ${counted}`, code: failed ? 1 : 3 };
    return { line: `${walk} ${engine}: ${counted}`, code: failed ? 1 : 0 };
};

// ------------------------------------------------------------------ the walk's note, and the chain it is of
/** The chain's id as the node says it (`/common/chainid`: a JSON string of hex): lower case. Anything else is not an id. */
export const chainIdOf = (status, text) => {
    let said;
    try {
        said = JSON.parse(text);
    } catch {
        said = undefined;
    }
    if (status !== 200 || typeof said !== "string" || !/^[0-9a-f]{16,}$/i.test(said)) throw new Error(`the node did not say which chain it is: /common/chainid answered ${status}, "${String(text).slice(0, 120)}"`);
    return said.toLowerCase();
};
/**
 * THE WALK'S NOTE of what it made on a chain (its two tokens, its count of runs, the first market) IS OF ONE CHAIN,
 * whose id it carries. `text`: the note as it lies in the walk's folder (undefined: there is none). With none, a new
 * note of this chain. A note of another chain, or of none it names (an earlier walk's), IS REFUSED AND NOT USED: its
 * tokens are numbers of that chain, and its count is what keeps the people's market's fee from one already there.
 * The walk removes nothing: the walker looks, and removes it or names another folder. `where`: the note's place.
 */
export const noteOf = (text, chain, where) => {
    if (typeof chain !== "string" || !chain) throw new Error("the walk's note is asked for with no chain named");
    if (text === undefined) return { chain, runs: 0 };
    let kept;
    try {
        kept = JSON.parse(text);
    } catch {
        kept = undefined;
    }
    if (!kept || typeof kept !== "object" || !Number.isInteger(kept.runs)) throw new Error(`THE WALK'S NOTE IS NOT A NOTE and is not used: ${where}. Look at it; remove it, or name another folder for what the walk writes`);
    if (kept.chain !== chain)
        throw new Error(
            `THE WALK'S NOTE IS OF ANOTHER CHAIN and is not used: ${where} was written on ${kept.chain ? `chain ${String(kept.chain).slice(0, 16)}…` : "a chain it does not name (an earlier walk's note)"}, and this chain is ${chain.slice(0, 16)}…. Its tokens, its count of runs and its first market are that chain's. Look at it; remove it, or name another folder for what the walk writes`,
        );
    return kept;
};

// ------------------------------------------------------------------ what a page of the wallet's says it moves
/**
 * The amount a page of the wallet's says it moves for the exchange, as atoms: `way` "in", from the person's balance
 * to their account at the exchange; "out", out of that account into their balance. Nothing: it does not say so of
 * that token.
 */
export const walletMoves = (said, way, name, places) => {
    const sentence = way === "in" ? `Move ([\\d.,]+) prod\\.${name} from your balance to your account at @ex` : `Take ([\\d.,]+) prod\\.${name} out of your account at @ex into your balance`;
    const m = new RegExp(sentence).exec(said ?? "");
    return m ? atoms(m[1], places) : null;
};

// ------------------------------------------------------------------ a panel that has drawn, and one that has not yet
/**
 * WHAT THE HISTORY SAYS OF ITSELF, from what is drawn of it (`readHistory`) and the words of its empty state: it has
 * lines or resting orders; it is marked as not read ("Not available") or not current ("Not live"); or it says "No
 * history yet", which the page says only of an answer. NOTHING: it has not answered yet, and a look at the person's
 * panels now would be a look at a page that has drawn nothing of anybody. (Of the account's panels the History alone
 * tells "none" from "not known yet": Balances and Open orders draw their empty state before the node has answered.)
 */
export const historyAnswer = (drawn, empty) => {
    if (drawn.lines.length || drawn.resting.length) return `${drawn.lines.length} lines, ${drawn.resting.length} resting orders${drawn.mark ? `, marked "${drawn.mark}"` : ""}`;
    if (drawn.mark) return `marked "${drawn.mark}"`;
    return String(empty ?? "").trim() === "No history yet" ? "No history yet" : undefined;
};
