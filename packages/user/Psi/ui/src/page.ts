// The psi page: a VIEW of the psi app's client plugin. See index.html.
//
// EVERYTHING SHOWN IS A WATCHED ANSWER. Five live queries (queries/): what
// everybody sees at the time the page means, what the budget's lines are due
// then, the signed-in person's own, and the past days and closings; while a
// person types an amount into a pool's panel, what it would buy; and, while
// the Supply section is shown, where every psi is and what falls due on the
// bonds, closing by closing. After a
// payment, a claim or a redemption the page reads nothing: the plugin hands
// it the changed answers (marked pending until the chain has said so), and
// they are drawn. A second open view of the same account, this page or the
// terminal's, is handed the same answers and shows the same.
//
// What the page keeps: which section is open, what the person is in the
// middle of typing, and its own clock. With the clock it counts down to the
// times the plugin told it, and asks about a later time once one has passed
// (model.ts). It keeps no figure of its own.
//
// A screen shows figures and little else. What a figure means is one step
// away: an "i" beside a heading says it in a sentence or two, and links to
// the part of the write-up (guide.ts, the place #how) that says the rest.
import { type Column, type Position, columnChart, lineChart, ringChart } from "./chart";
import { type Child, account, closeInfo, h, head, info, svg, token } from "./dom";
import { amount, axisShort, dayIn, dayOf, left, moons, priceOf, share, short, tickFar, tickOf, typedAmount, u64, when, yearlyOf } from "./format";
import { btcQuoteQuery } from "./generated/btcQuote.pql";
import { daysQuery } from "./generated/days.pql";
import { dueQuery } from "./generated/due.pql";
import { maturingQuery } from "./generated/maturing.pql";
import { mineQuery } from "./generated/mine.pql";
import { poolsQuery } from "./generated/pools.pql";
import { publicQuery } from "./generated/public.pql";
import { quoteQuery } from "./generated/quote.pql";
import { supplyQuery } from "./generated/supply.pql";
import bondTerms from "../../terms/bond.md?raw";
import psiTerms from "../../terms/psi.md?raw";
import { type Block, TERMS, TERMS_HERE, guide } from "./guide";
import { markdown } from "./markdown";
import { WAITING, watch } from "./live";
import { type Ask, type Asked, type Config, type PastPool, DONE, DUE_SHOWN, NOT_FOLLOWED, NOT_SIGNED_IN, NOT_STARTED, SIGN_IN, SIGN_IN_ACCEPT, SIGN_IN_SUPPLY, askAgain, bidState, closingsShown, cover, daysShown, dueAgain, dueSpan, moonPhase, priceLine, quoteOf, sameAsked, samePayment, start, supplyParts, termShown, testCalendar } from "./model";
import type { PsiPlugin } from "./plugin";

export type Hooks = {
    plugin: PsiPlugin;
    /** The time, in seconds since 1970. */
    now: () => number;
    /** `work` every `ms` while the page is shown to the person. Returns the stop. */
    every: (ms: number, work: () => void) => () => void;
};

/** The page, mounted. */
export type Page = {
    /** A place of this page, by its fragment ("#history", "#how/bonds", "" for the first section): gone to without the frame moving. */
    go: (hash: string) => void;
    /** Everything the page asked for is let go. */
    unmount: () => void;
};

export const SECTIONS = [
    ["auctions", "Auctions"],
    ["yours", "Yours"],
    ["history", "History"],
    ["supply", "Supply"],
    ["budget", "Budget"],
    ["terms", "Terms"],
] as const;
type SectionId = (typeof SECTIONS)[number][0] | "how";
/** A place that had another name before. */
const MOVED: Record<string, SectionId> = { bonds: "yours", reserves: "supply" };

/** A section's picture: drawn over its name in a phone's section bar. */
const TAB_ICON: Record<(typeof SECTIONS)[number][0], string> = {
    auctions: "M12 4a8 8 0 1 0 0 16a8 8 0 0 0 0-16zM12 4a4.5 8 0 0 0 0 16",
    yours: "M4 7h16v10H4zM8 11h8M8 14h5",
    history: "M4 5v14h16M7 15l4-4 3 3 5-6",
    supply: "M11 5a8 8 0 1 0 8 8h-8zM14 3v7h7a7 7 0 0 0-7-7z",
    budget: "M4 6h16v12H4zM4 10h16M8 14h3M15 14h1",
    terms: "M6 3h9l3 3v15H6zM9 9h6M9 12h6M9 15h4",
};

/** The plugin's refusal, as a person can be told it. */
const wordsOf = (error: unknown): string => {
    const message = (error as Error | null)?.message || String(error);
    // (`needs-user: <app> <id>: <the app's sentence>`: only the sentence is for the person.)
    const at = message.startsWith("needs-user: ") ? message.indexOf(": ", "needs-user: ".length) : -1;
    return at < 0 ? message : message.slice(at + 2);
};

/** The moon beside the countdown, as it is in the sky: `fraction` 0 or 1 full, 0.5 new (model.ts, `moonPhase`). */
const moonIcon = (fraction: number) => {
    const r = 15;
    const root = svg("svg", { viewBox: "-18 -18 36 36", class: "moon", "aria-hidden": "true" });
    root.append(svg("circle", { r, class: "moon-lit" }));
    // The dark part: grows from the right after a full moon, shrinks to the left before one.
    const waning = fraction < 0.5;
    const f = waning ? fraction : 1 - fraction;
    const rx = Math.abs(Math.cos(2 * Math.PI * f)) * r;
    const shade = svg("path", { d: `M0,${-r}A${r},${r} 0 0,1 0,${r}A${rx.toFixed(2)},${r} 0 0,${f < 0.25 ? 0 : 1} 0,${-r}Z`, class: "moon-dark" });
    if (!waning) shade.setAttribute("transform", "scale(-1,1)");
    root.append(shade);
    return root;
};

const tile = (label: string, value: Child, note?: Child) => h("div", { class: "tile" }, h("p", { class: "tile-label" }, label), h("p", { class: "tile-value" }, value), note && h("p", { class: "muted small" }, note));
/** A table's column names; from column `numbersFrom` on they stand over figures. */
const heads = (names: string[], numbersFrom = 1) => h("thead", {}, h("tr", {}, names.map((name, i) => h("th", { scope: "col", class: i >= numbersFrom && name ? "num" : "" }, name))));
/** A figure in a table. `label` names it where the table is drawn as cards. */
const cell = (label: string, ...content: Child[]) => h("td", { class: "num", "data-label": label }, content);
const none = (words: string) => h("span", { class: "muted" }, words);
/** A time counted down to: the tick rewrites it each second. */
const countdown = (now: number, then: bigint | number) => h("span", { "data-left": Number(then) }, left(now, then));
const matured = () => h("span", { class: "status good" }, h("span", { class: "tick-mark", "aria-hidden": "true" }, "✓"), " Matured");

export const mount = (doc: Document, hooks: Hooks): Page => {
    const { plugin } = hooks;
    const win = doc.defaultView!;
    const $ = (id: string) => doc.getElementById(id)!;
    const view = $("view");
    const said = $("said");

    const m = start(hooks.now());
    /** `paying`: a term's number, or "btc" for today's btc pool, or null. `busy`: something the person asked is on its way. `term`: the term History's chart was last asked to be about, or null. `allDue`: every closing at which bonds fall due is listed, not the first few. */
    const ui = { paying: null as number | "btc" | null, typed: "", busy: false, term: null as number | null, allDue: false };
    /** What to take down before the view is drawn again (a chart's observer). */
    let undo: (() => void)[] = [];
    const stops: { pub?: () => void; due?: () => void; mine?: () => void; days?: () => void; pools?: () => void; quote?: () => void; supply?: () => void; falling?: () => void } = {};
    /** The time the open query of what falls due is of; 0: none is open. */
    let fallingOf = 0;
    let daysOf = "";
    let poolsOf = "";
    /** The payment the open quote is of. */
    let asked: Asked | undefined;
    /** Says the open panel's button and its line anew; undefined: no panel is drawn. */
    let tellPanel: (() => void) | undefined;

    // ------------------------------------------------------------------ where the page is
    const place = (): { id: SectionId; part?: string } => {
        const [asked, part] = win.location.hash.slice(1).split("/");
        const id = MOVED[asked] ?? asked;
        return { id: id === "how" || SECTIONS.some(([s]) => s === id) ? (id as SectionId) : "auctions", part };
    };

    // ------------------------------------------------------------------ saying figures
    const places = () => m.pub.data?.config?.precision ?? 4;
    const btcPlaces = () => m.pub.data?.config?.btcPrecision ?? 8;
    const psi = (units: bigint) => amount(units, places());
    const btc = (units: bigint) => amount(units, btcPlaces());
    // (A price, with the plugin's word on whether it is under the token's smallest unit: format.ts `priceOf`.)
    const psiPrice = (of: { price: bigint; priceTiny: boolean }) => priceOf(of.price, places(), of.priceTiny);
    const btcPrice = (of: { price: bigint; priceTiny: boolean }) => priceOf(of.price, btcPlaces(), of.priceTiny);
    const me = () => (m.user ? (m.mine.data?.me ?? undefined) : undefined);

    const say = (result: { ok: boolean; words: string } | null) => {
        said.hidden = result === null;
        said.className = `said ${result?.ok ? "ok" : "refused"}`;
        said.textContent = result?.words ?? "";
    };

    // ------------------------------------------------------------------ what the person asks
    const call = (ask: Ask): Promise<unknown> => {
        switch (ask.do) {
            case "bid":
                return plugin.call("bid", { term: ask.term, amount: u64(ask.amount) });
            case "bid_btc":
                return plugin.call("bid_btc", { amount: u64(ask.amount) });
            case "claim":
                return plugin.call("claim", { closing: ask.closing, term: ask.term });
            case "redeem":
                return plugin.call("redeem", { closing: ask.closing, term: ask.term });
            case "redeem_bonds":
                return plugin.call("redeem_bonds", { maturity: ask.maturity, amount: u64(ask.amount) });
            case "claim_day":
                return plugin.call("claim_day", { day: ask.day });
            case "pay_line":
                return plugin.call("pay_line", { id: ask.id });
            case "take_out":
                return plugin.call("take_out", { token: ask.token, amount: u64(ask.amount) });
            case "accept":
                return plugin.call("accept", {});
        }
    };
    /** One thing at a time: while it is on its way nothing else can be pressed. What it changed is drawn when the plugin answers, not here. */
    const send = async (ask: Ask) => {
        if (ui.busy) return;
        ui.busy = true;
        say(null);
        draw();
        try {
            await call(ask);
            if (ask.do === "bid" || ask.do === "bid_btc") {
                ui.paying = null;
                ui.typed = "";
            }
            say({ ok: true, words: DONE[ask.do] });
        } catch (e) {
            say({ ok: false, words: wordsOf(e) });
        }
        ui.busy = false;
        draw();
    };
    const press = (words: Child, ask: Ask, quiet = false) => h("button", { class: quiet ? "quiet" : "primary", disabled: ui.busy || !m.user, onclick: () => void send(ask) }, words);

    // ------------------------------------------------------------------ Auctions
    /** The amount typed into the open panel, in the smallest unit of what its pool takes; null: no panel is open, or what is typed is no amount. */
    const typedUnits = () => (ui.paying === null ? null : typedAmount(ui.typed.trim(), ui.paying === "btc" ? btcPlaces() : places()));
    /**
     * WHAT THE TYPED PAYMENT WOULD BUY IS THE PLUGIN'S TO SAY. The page asks it about the amount as it is typed (one
     * live query, open while the panel is open on an amount; another when the amount, the pool or the time meant is
     * another) and draws what it answers, again whenever the pool is paid into meanwhile.
     */
    const askQuote = () => {
        const want = place().id === "auctions" ? quoteOf(m, ui.paying, typedUnits()) : undefined;
        if (sameAsked(want, asked)) return;
        // (The same payment asked about a later time: what was said of it stands until that is answered.)
        if (!samePayment(want, asked)) m.quote = m.btcQuote = WAITING;
        asked = want;
        stops.quote?.();
        stops.quote = undefined;
        if (!want) return;
        // (An answer to a question the page no longer means is not drawn.)
        const mine = <T>(keep: (answer: T) => void) => (answer: T) => {
            if (asked !== want) return;
            keep(answer);
            tellPanel?.();
        };
        stops.quote =
            want.pool === "btc"
                ? watch(plugin, btcQuoteQuery, { now: want.at, amount: want.amount }, mine((answer) => (m.btcQuote = answer)))
                : watch(plugin, quoteQuery, { now: want.at, term: want.pool, amount: want.amount }, mine((answer) => (m.quote = answer)));
    };
    /**
     * The line under the amount, and whether the pool takes it: of the plugin's answer, where that is of the closing
     * (or the day) the panel's pool is of; nothing while there is none.
     */
    const quoted = (): { words: string; refused: boolean } => {
        const open = m.pub.data?.open;
        if (ui.paying === "btc") {
            const q = m.btcQuote.data?.quoteBtc;
            return { words: q ? (q.day === open?.today?.day ? `As the pool stands: ≈ ${psi(q.psi)} psi at ${btcPrice(q)} btc a psi.` : "") : (m.btcQuote.error ?? ""), refused: false };
        }
        const q = m.quote.data?.quote;
        if (!q) return { words: m.quote.error ?? "", refused: false };
        if (q.closing !== open?.closing) return { words: "", refused: false };
        if (!q.fits) return { words: q.room > 0n ? `The pool has room for ${psi(q.room)} psi.` : "The pool is full.", refused: true };
        return { words: `As the pool stands: ≈ ${psi(q.bonds)} bonds at ${psiPrice(q)} psi a bond${q.yearly === null ? "" : `, ${yearlyOf(q.yearly, q.yearlyAtLeast, true)} a year`}.`, refused: false };
    };
    const payPanel = (label: string, unit: string, unitPlaces: number, ask: (units: bigint) => Ask) => {
        const input = h("input", { id: "pay-amount", type: "text", inputmode: "decimal", autocomplete: "off", placeholder: "0", value: ui.typed });
        const button = h("button", { class: "primary" }, "Pay in");
        const note = h("p", { class: "estimate", "aria-live": "polite" });
        const tell = () => {
            const units = typedAmount(input.value.trim(), unitPlaces);
            const { words, refused } = units === null ? { words: "", refused: false } : quoted();
            button.disabled = units === null || refused || ui.busy;
            // The press is final, so the button says what it will pay.
            button.textContent = units === null ? "Pay in" : `Pay ${amount(units, unitPlaces)} ${unit}`;
            note.textContent = units !== null ? words : input.value.trim() === "" ? "" : `An amount of ${unit}, to ${unitPlaces} decimal places at most.`;
        };
        input.addEventListener("input", () => {
            ui.typed = input.value;
            askQuote();
            tell();
        });
        button.addEventListener("click", () => {
            const units = typedAmount(input.value.trim(), unitPlaces);
            if (units !== null) void send(ask(units));
        });
        tell();
        tellPanel = tell;
        return h(
            "div",
            { class: "panel" },
            h("label", { for: "pay-amount" }, label),
            h("div", { class: "panel-line" }, input, button, h("button", { class: "quiet", onclick: () => ((ui.paying = null), (ui.typed = ""), draw()) }, "Close")),
            note,
            h("p", { class: "caution" }, "A payment cannot be taken back. ", h("a", { href: TERMS_HERE }, "Paying in accepts the terms"), "."),
        );
    };
    const openPanel = (what: number | "btc") => {
        ui.paying = ui.paying === what ? null : what;
        ui.typed = "";
        draw();
        doc.getElementById("pay-amount")?.focus();
    };

    const maturesOn = (at: bigint | number) => dayIn(at, m.pub.data?.config?.period ?? 86400);
    const dayLabel = (day: number) => {
        const length = m.pub.data?.config?.day ?? 86400;
        return length === 86400 ? dayOf(day * length) : when(day * length);
    };

    const btcChart = () => {
        const open = m.pub.data!.open!;
        const { from, to } = daysShown(open);
        const days = m.days.data?.days;
        if (!days) return h("p", { class: "empty" }, m.days.error ?? "…");
        const one = 10 ** btcPlaces();
        const columns: Column[] = [];
        for (let day = from; day <= to; day++) {
            const d = days.find((x) => x.day === day);
            columns.push({
                value: d ? Number(d.btc) / one : 0,
                tick: (to - day) % 5 === 0 ? dayLabel(day).slice(5) : "",
                heading: dayLabel(day),
                rows: d
                    ? [
                          { name: "btc paid", value: btc(d.btc) },
                          { name: "psi sold for it", value: psi(d.psi) },
                          { name: "btc a psi", value: btcPrice(d) },
                      ]
                    : [{ name: "btc paid", value: btc(0n) }],
            });
        }
        const box = h("div", {});
        undo.push(columnChart(box, { label: `btc paid into the pool on each of the last ${columns.length} days`, columns, yFormat: (v) => String(Number(v.toPrecision(3))) }));
        return h("div", { class: "card" }, box);
    };

    const auctions = (): Child[] => {
        const pub = m.pub.data!;
        const open = pub.open!;
        const cfg = pub.config!;
        const mine = me();
        const one = 10n ** BigInt(cfg.precision);
        // (Where a "moon" is not the moon's month, the closings do not follow the moon in the picture: said first,
        // so that "in 4m" beside a full moon a week away is not read as the network's.)
        const test = testCalendar(cfg);
        const hero = h(
            "section",
            { class: "hero" },
            moonIcon(moonPhase(m.now)),
            h(
                "div",
                {},
                test && h("p", { class: "test-calendar", id: "test-calendar" }, h("span", { class: "badge" }, "Test calendar"), h("span", { class: "words" }, test.words), info(test.more, "auctions")),
                h("p", { class: "eyebrow" }, `Bond pools close · closing ${open.closing}`, info("At every closing seven pools close, one for each term. A bond pays one psi on the day it matures.", "auctions")),
                h("p", { class: "hero-figure" }, countdown(m.now, open.closesAt)),
                h("p", { class: "muted" }, `${when(open.closesAt)} UTC`),
            ),
        );
        const row = (pool: (typeof open.pools)[number]) => {
            const paying = ui.paying === pool.term;
            const bid = mine?.bids.find((b) => b.closing === open.closing && b.term === pool.term);
            const full = pool.price >= one;
            const share = pool.bonds > 0n ? Math.min(100, Number((pool.paid * 1000n) / pool.bonds) / 10) : 0;
            const rows = [
                h(
                    "tr",
                    { class: paying ? "open" : "" },
                    h("th", { scope: "row" }, h("strong", {}, moons(pool.term)), h("span", { class: "sub" }, `matures ${maturesOn(pool.maturesAt)}`)),
                    cell("For sale", psi(pool.bonds), pool.carried > 0n && h("span", { class: "sub rolled" }, `${psi(pool.carried)} rolled over`)),
                    cell(
                        "In the pool",
                        psi(pool.paid),
                        h("span", { class: `sub${full ? " full" : ""}` }, full ? "full" : `of ${psi(pool.bonds)}`),
                        h("span", { class: "meter small", role: "img", "aria-label": `${share.toFixed(1)}% of what the pool takes` }, h("span", { class: "meter-fill", width: `${share.toFixed(1)}%` })),
                    ),
                    cell("Price", pool.paid > 0n ? psiPrice(pool) : none("none yet")),
                    cell("Yield a year", pool.yearly === null ? none("–") : yearlyOf(pool.yearly, pool.yearlyAtLeast)),
                    cell("Yours", bid ? [psi(bid.paid), h("span", { class: "sub" }, `≈ ${psi(bid.bonds)} bonds`)] : none("nothing")),
                    h("td", { class: "do" }, h("button", { class: "primary", disabled: !m.user || full || ui.busy, "aria-expanded": String(paying), onclick: () => openPanel(pool.term) }, full ? "Full" : "Pay in")),
                ),
            ];
            if (paying) rows.push(h("tr", { class: "panel-row" }, h("td", { colspan: 7 }, payPanel(`psi into the ${moons(pool.term)} pool`, "psi", cfg.precision, (units) => ({ do: "bid", term: pool.term, amount: units })))));
            return rows;
        };
        const out: Child[] = [
            hero,
            !m.user && h("p", { class: "notice" }, SIGN_IN),
            head("h2", "This closing's pools", `Pay psi into a term's pool before the closing. Then the pool's bonds are divided by what each paid, so everyone in a pool pays the same price. A pool is full at one psi a bond. Every closing adds ${psi(cfg.forSale)} bonds to each term; what nobody bought rolls over into the next pool.`, "auctions"),
            h("table", { class: "rtable markets" }, heads(["Term", "For sale, bonds", "In the pool, psi", "Price, psi a bond", "Yield a year", "Yours, psi", ""]), h("tbody", {}, open.pools.map(row))),
        ];
        const today = open.today;
        if (today) {
            const paying = ui.paying === "btc";
            const bid = mine?.btcBids.find((b) => b.day === today.day);
            const fact = (label: string, value: Child, note?: string) => h("div", { class: "fact" }, h("p", { class: "tile-label" }, label), h("p", { class: "fact-value" }, value), note && h("p", { class: "muted small" }, note));
            out.push(
                head("h2", "Today's btc pool", `Every day ${psi(cfg.btcRate)} psi is put up for sale for btc. When the day ends, the pool's psi is divided among those who paid btc in, by what each paid. A day nobody paid in rolls over into the next.`, "btc", { id: "btc-pool" }),
                h(
                    "div",
                    { class: `card pool${paying ? " open" : ""}` },
                    h(
                        "div",
                        { class: "facts-row" },
                        fact("Closes", countdown(m.now, today.endsAt), `${when(today.endsAt)} UTC`),
                        fact("For sale", `${psi(today.psi)} psi`, today.carried > 0n ? `${psi(today.carried)} rolled over` : undefined),
                        fact("In the pool", `${btc(today.btc)} btc`),
                        fact("Price now", today.btc > 0n ? `${btcPrice(today)} btc` : none("none yet"), "a psi"),
                    ),
                    h(
                        "div",
                        { class: "pool-do" },
                        h("button", { class: "primary", disabled: !m.user || ui.busy, "aria-expanded": String(paying), onclick: () => openPanel("btc") }, "Pay in btc"),
                        bid && h("span", { class: "yours" }, `Yours: ${btc(bid.paid)} btc ≈ ${psi(bid.psi)} psi`),
                    ),
                    paying && payPanel("btc into today's pool", "btc", cfg.btcPrecision, (units) => ({ do: "bid_btc", amount: units })),
                ),
                head("h3", "btc paid in, last 30 days", "One column a day: the btc paid for that day's psi.", "btc"),
                btcChart(),
                h("p", { class: "more" }, h("a", { href: "#history" }, "Day by day")),
            );
        }
        return out;
    };

    // ------------------------------------------------------------------ Yours
    const yours = (): Child[] => {
        const cfg = m.pub.data!.config!;
        const title = head("h1", "Yours", "What you paid into pools and have not taken yet, and what psi holds for you: bonds, psi and btc.", "held");
        if (!m.user) return [title, h("p", { class: "notice" }, SIGN_IN)];
        const mine = me();
        if (!mine) return [title, h("p", { class: "empty" }, m.mine.error ?? "…")];
        const out: Child[] = [title, h("p", { class: "muted" }, account(mine.account))];

        const bonds = mine.bonds ?? [];
        out.push(head("h2", "Bonds", "A bond is a token named for the day it matures. From that day it is redeemed for one psi, sent to your own balance. If your Wallet asks before it lets psi in, the psi waits there until you accept it.", "bonds"));
        if (mine.heldFailed) out.push(h("p", { class: "notice" }, `The Wallet could not say what is held: ${mine.heldFailed}`));
        else if (mine.bonds === null) out.push(h("p", { class: "empty" }, "…"));
        else if (!bonds.length) out.push(h("p", { class: "empty" }, "No bonds yet."));
        else
            out.push(
                h(
                    "table",
                    { class: "rtable" },
                    heads(["Bond", "Matures", "Held at psi", ""], 2),
                    h(
                        "tbody",
                        {},
                        bonds.map((b) => {
                            const due = m.now >= Number(b.maturesAt);
                            return h(
                                "tr",
                                {},
                                h("th", { scope: "row", "data-label": "Bond" }, token(b.name)),
                                h("td", { "data-label": "Matures" }, `${when(b.maturesAt)} UTC`, due ? matured() : h("span", { class: "sub" }, countdown(m.now, b.maturesAt))),
                                cell("Held at psi", psi(b.amount)),
                                h(
                                    "td",
                                    { class: "do" },
                                    due && press(`Redeem for ${psi(b.amount)} psi`, { do: "redeem_bonds", maturity: b.maturity, amount: b.amount }),
                                    press("Take out", { do: "take_out", token: b.token, amount: b.amount }, true),
                                ),
                            );
                        }),
                    ),
                ),
            );
        if (mine.moreBonds) out.push(h("p", { class: "muted small" }, "psi has made more bonds than are looked at here: a later one you hold is in your Wallet."));

        out.push(head("h2", "In the pools", "A payment stays in its pool until the pool closes. Then you take its bonds, or, once they have matured, their psi.", "auctions"));
        if (!mine.bids.length && !mine.btcBids.length) out.push(h("p", { class: "empty" }, "Nothing paid in."));
        else
            out.push(
                h(
                    "table",
                    { class: "rtable" },
                    heads(["Pool", "Paid in", "Buys", ""], 1),
                    h(
                        "tbody",
                        {},
                        mine.bids.map((b) => {
                            const state = bidState(b, m.now);
                            const at = { closing: b.closing, term: b.term };
                            return h(
                                "tr",
                                {},
                                h("th", { scope: "row", "data-label": "Pool" }, h("strong", {}, moons(b.term)), h("span", { class: "sub" }, state === "open" ? ["closes ", countdown(m.now, b.closesAt)] : `closed ${when(b.closesAt)} UTC`)),
                                cell("Paid in", `${psi(b.paid)} psi`),
                                cell("Buys", `${state === "open" ? "≈ " : ""}${psi(b.bonds)} bonds`, h("span", { class: "sub" }, state === "matured" ? matured() : `mature ${maturesOn(b.maturesAt)}`)),
                                h(
                                    "td",
                                    { class: "do" },
                                    state === "open" && none("not yet"),
                                    state === "matured" && press(`Redeem for ${psi(b.bonds)} psi`, { do: "redeem", ...at }),
                                    state !== "open" && press("Take the bonds", { do: "claim", ...at }, state === "matured"),
                                ),
                            );
                        }),
                        mine.btcBids.map((b) => {
                            const over = m.now >= Number(b.endsAt);
                            return h(
                                "tr",
                                {},
                                h("th", { scope: "row", "data-label": "Pool" }, h("strong", {}, "btc pool"), h("span", { class: "sub" }, over ? `ended ${when(b.endsAt)} UTC` : ["ends ", countdown(m.now, b.endsAt)])),
                                cell("Paid in", `${btc(b.paid)} btc`),
                                cell("Buys", `${over ? "" : "≈ "}${psi(b.psi)} psi`),
                                h("td", { class: "do" }, over ? press("Take the psi", { do: "claim_day", day: b.day }) : none("not yet")),
                            );
                        }),
                    ),
                ),
            );
        if (mine.moreBids || mine.moreBtcBids) out.push(h("p", { class: "muted small" }, "The first 64 are shown. Take those to see the rest."));

        const held = (mine.held ?? []).filter((x) => (x.token === cfg.token || (cfg.btc !== 0 && x.token === cfg.btc)) && x.amount > 0n);
        out.push(head("h2", "Held at psi", "Bonds you took and a day's psi are kept for you at psi until you take them out to your own balance. A redeemed bond's psi is not kept here: it is sent to your balance.", "held"));
        if (mine.heldFailed) out.push(h("p", { class: "empty" }, "Not known."));
        else if (mine.held === null) out.push(h("p", { class: "empty" }, "…"));
        else if (!held.length) out.push(h("p", { class: "empty" }, "Nothing."));
        else
            out.push(
                h(
                    "table",
                    { class: "rtable" },
                    heads(["Token", "Held at psi", ""], 1),
                    h(
                        "tbody",
                        {},
                        held.map((x) => {
                            const isBtc = x.token !== cfg.token;
                            return h(
                                "tr",
                                {},
                                h("th", { scope: "row", "data-label": "Token" }, token(isBtc ? "btc" : "psi")),
                                cell("Held at psi", isBtc ? btc(x.amount) : psi(x.amount)),
                                h("td", { class: "do" }, press("Take out", { do: "take_out", token: x.token, amount: x.amount })),
                            );
                        }),
                    ),
                ),
            );
        return out;
    };

    // ------------------------------------------------------------------ History
    /**
     * WHAT A BOND OF ONE TERM COST, CLOSING BY CLOSING: a line, with the other
     * terms thin and gray behind it. Which term is the person's to pick; a
     * pick draws the chart again in its box and nothing else of the page.
     * Every figure is one of the table's under it.
     */
    const priceChart = (past: PastPool[], range: { from: number; to: number }, cfg: Config): Child[] => {
        const terms: number[] = Array.from(cfg.terms);
        const one = 10 ** cfg.precision;
        const box = h("div", {});
        let stop = () => undefined as void;
        undo.push(() => stop());
        const chips = terms.map((term) =>
            h(
                "button",
                {
                    type: "button",
                    class: "chip",
                    onclick: () => {
                        ui.term = term;
                        show(term);
                    },
                },
                moons(term),
            ),
        );
        const show = (term: number) => {
            chips.forEach((chip, k) => {
                chip.className = terms[k] === term ? "chip on" : "chip";
                chip.setAttribute("aria-pressed", String(terms[k] === term));
            });
            const positions: Position[] = [];
            for (let closing = range.from; closing <= range.to; closing++) {
                const of = past.filter((p) => p.closing === closing);
                const pool = of.find((p) => p.term === term);
                positions.push({
                    tick: of.length ? tickOf(of[0].closesAt, cfg.period) : "",
                    heading: of.length ? `${when(of[0].closesAt)} UTC` : "",
                    rows: pool
                        ? [{ name: `psi a bond of ${moons(term)}`, value: psiPrice(pool) }, ...(pool.yearly !== null ? [{ name: "a year", value: yearlyOf(pool.yearly, pool.yearlyAtLeast, true) }] : []), { name: "psi paid in", value: psi(pool.paid) }]
                        : [{ name: `nobody paid into the ${moons(term)} pool`, value: "–" }],
                    // (The other terms that sold at this closing, shortest first: what the gray lines are there.)
                    others: of.filter((p) => p.term !== term).map((p) => ({ name: moons(p.term), value: psiPrice(p) })),
                });
            }
            stop();
            stop = lineChart(box, {
                label: `What a bond of ${moons(term)} cost at each of the last ${positions.length} closings, in psi; the other terms in gray`,
                names: { main: moons(term), context: "the other terms" },
                positions,
                main: { values: priceLine(past, term, range, one) },
                context: terms.filter((t) => t !== term).map((t) => ({ values: priceLine(past, t, range, one) })),
                yFormat: (v) => String(Number(v.toPrecision(3))),
            });
        };
        show(termShown(past, terms, ui.term));
        return [h("div", { class: "chips", role: "group", "aria-label": "The term the chart is about" }, chips), h("div", { class: "card", id: "prices" }, box)];
    };

    const pastSection = (): Child[] => {
        const pub = m.pub.data!;
        const open = pub.open!;
        const cfg = pub.config!;
        const terms = Array.from(cfg.terms);
        const out: Child[] = [h("h1", {}, "History")];

        out.push(head("h2", "Bond prices, closing by closing", "What one bond of each term cost at each of the last 12 closings, in psi, and what it earns a year at that price. A pool nobody paid into sold nothing: its bonds went into the next pool of its term.", "auctions"));
        const past = m.pools.data?.pools;
        const range = closingsShown(open);
        if (!range) out.push(h("p", { class: "empty" }, "No closing yet."));
        else if (!past) out.push(h("p", { class: "empty" }, m.pools.error ?? "…"));
        else if (!past.length) out.push(h("p", { class: "empty" }, "Nobody paid into a pool at the last 12 closings."));
        else {
            out.push(priceChart(past, range, cfg));
            const closings = [...new Set(past.map((p) => p.closing))].sort((a, b) => b - a);
            // (Eight columns: where every term sold, a yield goes under its price in two lines, "a year" kept whole. A
            // table that still has no room is moved along inside its own box, so the page is never wider than its window.)
            out.push(
                h(
                    "div",
                    { class: "scroll" },
                    h(
                        "table",
                        { class: "rtable terms" },
                        heads(["Closing", ...terms.map(moons)]),
                        h(
                            "tbody",
                            {},
                            closings.map((closing) => {
                                const of = past.filter((p) => p.closing === closing);
                                return h(
                                    "tr",
                                    {},
                                    h("th", { scope: "row", "data-label": "Closing" }, `${when(of[0].closesAt)} UTC`),
                                    terms.map((term) => {
                                        const pool = of.find((p) => p.term === term);
                                        return cell(moons(term), pool ? [psiPrice(pool), pool.yearly !== null && h("span", { class: "sub" }, `${yearlyOf(pool.yearly, pool.yearlyAtLeast)} a\u00a0year`)] : none("–"));
                                    }),
                                );
                            }),
                        ),
                    ),
                ),
            );
        }

        if (open.today) {
            out.push(head("h2", "The btc pool, day by day", "What each of the last 30 days took in, and what a psi cost that day.", "btc"));
            const days = m.days.data?.days;
            if (!days) out.push(h("p", { class: "empty" }, m.days.error ?? "…"));
            else if (!days.length) out.push(h("p", { class: "empty" }, "Nobody paid btc in on the last 30 days."));
            else
                out.push(
                    h(
                        "table",
                        { class: "rtable" },
                        heads(["Day", "btc paid in", "psi sold", "btc a psi"]),
                        h(
                            "tbody",
                            {},
                            [...days]
                                .sort((a, b) => b.day - a.day)
                                .map((d) => h("tr", {}, h("th", { scope: "row", "data-label": "Day" }, dayLabel(d.day), d.day === open.day && h("span", { class: "sub" }, "open")), cell("btc paid in", btc(d.btc)), cell("psi sold", psi(d.psi)), cell("btc a psi", btcPrice(d)))),
                        ),
                    ),
                );
        }
        return out;
    };

    // ------------------------------------------------------------------ Supply
    /** How much of what is owed on bonds the reserves hold. It can be more than all of it. */
    const coverTile = () => {
        const totals = m.pub.data!.totals;
        const label = h("p", { class: "tile-label" }, "Covered by reserves", info("The reserves as a share of what is owed on bonds not yet redeemed.", "reserves"));
        const tenths = cover(totals);
        if (tenths === undefined) return h("div", { class: "tile" }, label, h("p", { class: "tile-value" }, "Nothing owed"));
        const percent = tenths / 10;
        const figure = `${amount(BigInt(tenths), 1)}%`;
        // The track is all that is owed. Where the reserves are more than that, the track is the reserves and a mark stands at what is owed.
        const scale = Math.max(100, percent);
        const over = totals.reserves - totals.owed;
        return h(
            "div",
            { class: "tile" },
            label,
            h("p", { class: "tile-value", id: "cover" }, figure),
            h(
                "div",
                { class: "meter", role: "meter", "aria-valuemin": "0", "aria-valuemax": scale.toFixed(1), "aria-valuenow": percent.toFixed(1), "aria-valuetext": `${figure} of what is owed`, "aria-label": "The reserves, as a share of what is owed on bonds" },
                h("div", { class: "meter-fill", width: `${((percent / scale) * 100).toFixed(1)}%` }),
                over > 0n && h("div", { class: "meter-mark", left: `${((100 / scale) * 100).toFixed(1)}%` }),
            ),
            over > 0n && h("p", { class: "muted small" }, `mark at 100% · ${psi(over)} psi over`),
        );
    };
    /** WHERE EVERY PSI IS IS ASKED WHILE THE SECTION IS SHOWN, and not before it is first opened: the plugin asks the Wallet's plugin for it. */
    const askSupply = () => {
        const want = place().id === "supply";
        if (want === (stops.supply !== undefined)) return;
        stops.supply?.();
        stops.supply = undefined;
        m.supply = WAITING;
        if (want) stops.supply = watch(plugin, supplyQuery, {}, (answer) => ((m.supply = answer), place().id === "supply" && draw()));
    };
    /** The ring and its table: the plugin's three parts of every psi issued or promised. */
    const ring = (): Child => {
        const s = m.supply.data?.supply;
        // (The Wallet says how much of a token there is to a person: the plugin's word for that is said in the page's.)
        if (!s) return h("p", { class: "empty", id: "ring" }, m.supply.error === undefined ? "…" : m.supply.error === NOT_SIGNED_IN ? SIGN_IN_SUPPLY : m.supply.error);
        const parts = supplyParts(s);
        const box = h("div", {});
        undo.push(
            ringChart(box, {
                label: `Every psi issued or promised, ${psi(s.whole)} in all, by where it is now`,
                centre: { figure: `${short(s.whole, places())} psi`, caption: "issued or promised" },
                parts: parts.map((p) => ({
                    name: p.name,
                    cls: p.key,
                    value: Number(p.value),
                    share: share(p.value, s.whole),
                    rows: [
                        { name: "psi", value: psi(p.value) },
                        { name: "of all issued or promised", value: share(p.value, s.whole) },
                    ],
                })),
            }),
        );
        return [
            h(
                "div",
                { class: "supply", id: "ring" },
                h("div", { class: "card" }, box),
                h(
                    "table",
                    { class: "rtable" },
                    heads(["Where", "psi", "Share"]),
                    h(
                        "tbody",
                        {},
                        parts.map((p) => h("tr", { "data-part": p.key }, h("th", { scope: "row", "data-label": "Where" }, h("span", { class: `swatch ${p.key}`, "aria-hidden": "true" }), p.name), cell("psi", psi(p.value)), cell("Share", share(p.value, s.whole)))),
                        h("tr", { class: "total" }, h("th", { scope: "row", "data-label": "Where" }, "Issued or promised"), cell("psi", psi(s.whole)), cell("Share", share(s.whole, s.whole))),
                    ),
                ),
            ),
            h("p", { class: "muted small", id: "issued" }, `${psi(s.issued)} psi ever issued · ${psi(s.existing)} exist`),
        ];
    };
    /**
     * WHAT FALLS DUE IS ASKED WHILE THE SECTION IS SHOWN, of the time the public query is open for (so both are of
     * the same closing). Asked of a later time, what was said stands until that is answered.
     */
    const askFalling = () => {
        const want = place().id === "supply" ? m.askedAt : 0;
        if (want === fallingOf) return;
        fallingOf = want;
        stops.falling?.();
        stops.falling = undefined;
        if (!want) {
            m.falling = WAITING;
            return;
        }
        stops.falling = watch(plugin, maturingQuery, { now: want }, (answer) => {
            // (An answer to a question the page no longer means is not drawn.)
            if (fallingOf !== want) return;
            m.falling = answer;
            if (place().id === "supply") draw();
        });
    };
    /** What psi owes on bonds, by when: the plugin's two sums, a column for each closing to come, and the same closings listed. */
    const fallsDue = (): Child[] => {
        const cfg = m.pub.data!.config!;
        const out: Child[] = [head("h2", "When the bonds fall due", "What psi owes on bonds, by the closing at which they mature. From then on a bond is redeemed for one psi, when its holder asks.", "bonds")];
        const f = m.falling.data?.maturing;
        if (!f) return [...out, h("p", { class: "empty", id: "due" }, m.falling.error ?? "…")];
        if (f.matured === 0n && f.coming === 0n) return [...out, h("p", { class: "empty", id: "due" }, "No bond is owed.")];
        const next = f.closings[0];
        out.push(
            h(
                "div",
                { class: "tiles", id: "due" },
                tile("Matured, not redeemed", `${psi(f.matured)} psi`, f.matured > 0n && "can be redeemed now"),
                tile("Still to mature", `${psi(f.coming)} psi`, f.closings.length > 0 && (f.closings.length === 1 ? "at 1 closing" : `at ${f.closings.length} closings`)),
                next && tile("Next", `${psi(next.bonds)} psi`, [countdown(m.now, next.maturesAt), ` · ${maturesOn(next.maturesAt)}`]),
            ),
        );
        const span = dueSpan(f);
        if (!span.length) return out;
        const one = 10 ** cfg.precision;
        // (About eight dates along the axis. A closing at which no bond matures is so many periods from one at which some do.)
        const every = Math.max(1, Math.ceil(span.length / 8));
        const timeOf = (closing: number) => Number(next.maturesAt) + (closing - next.maturity) * cfg.period;
        const columns: Column[] = span.map(({ closing, due }, i) => ({
            value: due ? Number(due.bonds) / one : 0,
            tick: i % every === 0 ? tickFar(due ? due.maturesAt : timeOf(closing), every * cfg.period) : "",
            heading: due ? `${when(due.maturesAt)} UTC` : "",
            rows: due
                ? [
                      { name: "psi falls due", value: psi(due.bonds) },
                      { name: "the bond's token", value: due.name },
                  ]
                : [],
        }));
        const box = h("div", {});
        undo.push(columnChart(box, { label: `What falls due on bonds at each of the next ${columns.length} closings, in psi`, columns, yFormat: axisShort }));
        const shown = ui.allDue ? f.closings : f.closings.slice(0, DUE_SHOWN);
        out.push(
            h("div", { class: "card", id: "due-chart" }, box),
            h(
                "table",
                { class: "rtable", id: "due-table" },
                heads(["Matures", "Bond", "Falls due, psi"], 2),
                h(
                    "tbody",
                    {},
                    shown.map((due) => h("tr", {}, h("th", { scope: "row", "data-label": "Matures" }, `${when(due.maturesAt)} UTC`, h("span", { class: "sub" }, countdown(m.now, due.maturesAt))), h("td", { "data-label": "Bond" }, token(due.name)), cell("Falls due, psi", psi(due.bonds)))),
                ),
            ),
            f.closings.length > DUE_SHOWN && h("p", { class: "more" }, h("button", { class: "quiet", id: "due-all", onclick: () => ((ui.allDue = !ui.allDue), draw()) }, ui.allDue ? `Show the first ${DUE_SHOWN}` : `Show all ${f.closings.length} closings`)),
        );
        return out;
    };
    const supply = (): Child[] => {
        const pub = m.pub.data!;
        const t = pub.totals;
        const paidRow = (name: string, paid: bigint, minted: bigint) => h("tr", {}, h("th", { scope: "row", "data-label": "Paid for" }, name), cell("Paid out", psi(paid)), cell("From reserves", psi(paid - minted)), cell("Newly issued", psi(minted)));
        return [
            head("h1", "Supply", "Every psi issued or promised, by where it is now. A bond counts as the one psi it will pay. psi's own reserves are in no part.", "supply"),
            ring(),
            head("h2", "Reserves", "What psi holds, what it owes, and how much new psi it has issued. psi pays from its reserves first and issues only what they do not cover.", "reserves"),
            h("div", { class: "tiles" }, tile("Reserves", `${psi(t.reserves)} psi`), tile("Owed on bonds", `${psi(t.owed)} psi`, `${psi(t.sold)} sold · ${psi(t.redeemed)} redeemed`), coverTile(), tile("Newly issued", `${psi(t.minted)} psi`)),
            fallsDue(),
            head("h2", "Paid out", "Everything psi has paid, by what for, and how much of it had to be newly issued.", "reserves"),
            h(
                "table",
                { class: "rtable" },
                heads(["Paid for", "Paid out, psi", "From reserves", "Newly issued"]),
                h("tbody", {}, paidRow("The budget's lines", t.paidLines, t.mintedLines), paidRow("Bonds redeemed", t.redeemed, t.mintedRedeem), pub.config!.btc !== 0 && paidRow("Sold for btc", t.paidBtc, t.mintedBtc)),
            ),
            pub.config!.btc !== 0 && h("div", { class: "tiles" }, tile("btc taken in", `${btc(t.btc)} btc`, "by the daily pools")),
        ];
    };

    // ------------------------------------------------------------------ Budget
    const dueOf = (id: number) => m.due.data?.lines.find((line) => line.id === id)?.due;
    const dueText = (id: number) => {
        const due = dueOf(id);
        return due === undefined ? "…" : psi(due);
    };
    /** The dues alone, in place: they move with the clock and nothing else on the page does. */
    const tellDue = () => {
        for (const node of view.querySelectorAll<HTMLElement>("[data-due]")) node.textContent = dueText(Number(node.dataset.due));
    };
    const budget = (): Child[] => {
        const pub = m.pub.data!;
        const cfg = pub.config!;
        const out: Child[] = [head("h1", "Budget", "How psi is paid out: so much a day to each line. A line builds up by the second and is paid when somebody asks, from the reserves first.", "budget")];
        if (!pub.lines.length) out.push(h("p", { class: "empty" }, "No lines yet."));
        else
            out.push(
                h(
                    "table",
                    { class: "rtable" },
                    heads(["Line", "psi a day", "Due now", "Paid in all", "Newly issued", ""]),
                    h(
                        "tbody",
                        {},
                        pub.lines.map((line) =>
                            h(
                                "tr",
                                {},
                                h("th", { scope: "row", "data-label": "Line" }, account(line.beneficiary), line.trustee !== line.beneficiary && h("span", { class: "sub" }, "kept by ", account(line.trustee))),
                                cell("psi a day", line.rate > 0n ? psi(line.rate) : none("ended")),
                                h("td", { class: "num", "data-label": "Due now", "data-due": line.id }, dueText(line.id)),
                                cell("Paid in all", psi(line.paid)),
                                cell("Newly issued", psi(line.minted)),
                                h("td", { class: "do" }, press("Pay it", { do: "pay_line", id: line.id })),
                            ),
                        ),
                    ),
                ),
            );
        if (cfg.btc !== 0) out.push(h("div", { class: "tiles" }, tile("Sold for btc", `${psi(cfg.btcRate)} psi a day`, h("a", { href: "#auctions" }, "Today's btc pool"))));
        return out;
    };

    // ------------------------------------------------------------------ How psi works: the write-up the "i"s link to
    const block = (b: Block): Child =>
        typeof b === "string" ? b !== "" && h("p", {}, b) : "head" in b ? h("h3", {}, b.head) : "list" in b ? h("ul", {}, b.list.map((x) => h("li", {}, x))) : "formula" in b ? h("p", { class: "formula" }, b.formula) : h("p", {}, b.to.startsWith("#") ? h("a", { href: b.to }, b.link) : h("a", { href: b.to, target: "_blank", rel: "noopener" }, b.link));
    const how = (): Child[] => {
        const parts = guide(m.pub.data?.config ?? undefined);
        return [
            h("h1", {}, "How psi works"),
            h("nav", { class: "guide-nav", "aria-label": "Parts" }, parts.map((g) => h("a", { href: `#how/${g.id}` }, g.title))),
            parts.map((g) => h("section", { class: "prose guide", id: `how-${g.id}` }, h("h2", {}, g.title), g.body.map(block))),
        ];
    };

    // ------------------------------------------------------------------ Terms: the issuer's two texts, and accepting psi at their foot
    /** A bond's terms as they are for every bond: its own name and day are on its own page. */
    const anyBond = bondTerms.replace("{name}", "bYYMMDD, one token for each day on which bonds mature").replace("{date}", "the day its name says");
    const terms = (): Child[] => {
        const accepted = me()?.accepted === true;
        return [
            h("h1", {}, "Terms"),
            h("nav", { class: "guide-nav", "aria-label": "Parts" }, h("a", { href: "#terms/psi" }, "PSI Token Terms"), h("a", { href: "#terms/bond" }, "PSI Bond Terms"), h("a", { href: "#terms/accept" }, "Accept psi")),
            h("article", { class: "prose doc", id: "terms-psi" }, markdown(psiTerms)),
            h("article", { class: "prose doc", id: "terms-bond" }, markdown(anyBond)),
            h(
                "section",
                { class: "card accept", id: "terms-accept" },
                head("h2", "Accept psi", "Accepting is your own action on the chain: it lets psi be paid into your balance. The Wallet asks you once."),
                !m.user
                    ? h("p", { class: "notice" }, SIGN_IN_ACCEPT)
                    : accepted
                      ? h("p", { id: "accepted" }, h("span", { class: "status good" }, h("span", { class: "tick-mark", "aria-hidden": "true" }, "✓"), " Accepted"), " ", account(m.user), " has accepted psi.")
                      : [h("p", {}, "Accepting agrees to the terms above."), h("p", {}, press(["Accept psi as ", account(m.user)], { do: "accept" }))],
            ),
            h("p", { class: "muted small" }, "The token's settings on the chain, with this text: ", h("a", { href: TERMS, target: "_blank", rel: "noopener" }, "psi's own terms page"), "."),
        ];
    };

    // ------------------------------------------------------------------ the frame around the sections
    const tabIcon = (id: (typeof SECTIONS)[number][0]) => {
        const root = svg("svg", { viewBox: "0 0 24 24", class: "tab-icon", "aria-hidden": "true" });
        root.append(svg("path", { d: TAB_ICON[id] }));
        return root;
    };
    const SECTION: Record<SectionId, () => Child[]> = { auctions, yours, history: pastSection, supply, budget, terms, how };

    /** What stands in place of a section while psi's own answer is not there. */
    const waiting = (): Child[] | undefined => {
        if (m.pub.data?.config && m.pub.data.open) return undefined;
        if (m.pub.data && !m.pub.data.config) return [h("p", { class: "notice" }, NOT_STARTED)];
        if (m.pub.error) return [h("p", { class: "notice" }, m.pub.error), h("p", {}, h("button", { class: "primary", onclick: () => openPublic(hooks.now()) }, "Try again"))];
        return [h("p", { class: "empty" }, "…")];
    };

    function draw() {
        // What the person is typing in stays theirs across a redraw.
        const active = doc.activeElement;
        const typing = active instanceof win.HTMLInputElement && active.id ? { id: active.id, start: active.selectionStart, end: active.selectionEnd } : undefined;
        undo.forEach((fn) => fn());
        undo = [];
        closeInfo();
        tellPanel = undefined;
        askQuote();
        askSupply();
        askFalling();
        const now = place().id;
        $("tabs").replaceChildren(...SECTIONS.map(([id, name]) => h("a", { href: `#${id}`, class: id === now ? "tab on" : "tab", "aria-current": id === now ? "page" : null }, tabIcon(id), h("span", { class: "tab-label" }, name))));
        doc.title = `${now === "how" ? "How psi works" : SECTIONS.find(([id]) => id === now)![1]} · psi`;
        $("who").replaceChildren(m.user ? account(m.user) : h("span", { class: "muted" }, "not signed in"));
        const answered = m.pub.data !== undefined;
        $("standing").replaceChildren(
            ...[answered && !m.pub.followed && h("p", { class: "notice" }, NOT_FOLLOWED), (m.pub.pending || m.mine.pending) && h("p", { class: "muted small", id: "pending" }, "Sent. Not yet confirmed by the chain.")].filter((x): x is HTMLParagraphElement => !!x),
        );
        // (The write-up and the terms are words: they are there whatever psi's own answer is.)
        const body = now === "how" ? how() : now === "terms" ? terms() : (waiting() ?? SECTION[now]());
        const nodes: (Node | string)[] = [];
        const flat = (children: Child[]) => {
            for (const child of children) {
                if (Array.isArray(child)) flat(child);
                else if (child !== null && child !== undefined && child !== false) nodes.push(typeof child === "number" ? String(child) : child);
            }
        };
        flat(body);
        view.replaceChildren(...nodes);
        if (typing) {
            const again = doc.getElementById(typing.id);
            if (again instanceof win.HTMLInputElement) {
                again.focus({ preventScroll: true });
                if (typing.start !== null && typing.end !== null) again.setSelectionRange(typing.start, typing.end);
            }
        }
    }
    /** A section starts at its top, wherever the one before was scrolled to; a part of the write-up starts at that part. */
    const settle = () => {
        const { id, part } = place();
        const at = (id === "how" || id === "terms") && part ? doc.getElementById(`${id}-${part}`) : null;
        if (at) at.scrollIntoView();
        else win.scrollTo(0, 0);
    };

    // ------------------------------------------------------------------ the live queries
    /** The past the page shows is of the closing and the day that are open: asked anew only when those change. */
    const past = () => {
        const pub = m.pub.data;
        const open = pub?.open;
        if (!open) return;
        const days = daysShown(open);
        if (open.today && `${days.from}-${days.to}` !== daysOf) {
            daysOf = `${days.from}-${days.to}`;
            stops.days?.();
            stops.days = watch(plugin, daysQuery, days, (answer) => ((m.days = answer), draw()));
        }
        const closings = closingsShown(open);
        if (closings && `${closings.from}-${closings.to}` !== poolsOf) {
            poolsOf = `${closings.from}-${closings.to}`;
            stops.pools?.();
            stops.pools = watch(plugin, poolsQuery, closings, (answer) => ((m.pools = answer), draw()));
        }
    };
    function openPublic(at: number) {
        stops.pub?.();
        m.askedAt = at;
        stops.pub = watch(plugin, publicQuery, { now: at }, (answer) => {
            m.pub = answer;
            past();
            draw();
        });
    }
    const openDue = (at: number) => {
        stops.due?.();
        m.dueAt = at;
        stops.due = watch(plugin, dueQuery, { now: at }, (answer) => ((m.due = answer), tellDue()));
    };
    /** The clock: what counts down is rewritten in place, and a question whose time has passed is asked about the time it is. */
    const tick = () => {
        m.now = hooks.now();
        for (const node of view.querySelectorAll<HTMLElement>("[data-left]")) node.textContent = left(m.now, Number(node.dataset.left));
        const at = askAgain(m);
        if (at !== undefined) openPublic(at);
        const due = dueAgain(m);
        if (due !== undefined) openDue(due);
    };

    const onHash = () => {
        say(null);
        draw();
        settle();
    };
    win.addEventListener("hashchange", onHash);
    /**
     * A PLACE OF THIS PAGE IS GONE TO WITHOUT THE FRAME MOVING: the address is rewritten in place and the section
     * drawn. A link to a fragment that the browser follows is a move of the frame in WebKit's eyes (it reports the
     * frame loaded again), and Home covers a frame that loads without it. A step back to an entry of the frame's own
     * is reported the same way, so none is made: Back leaves psi for where the person was before it.
     */
    const go = (hash: string) => {
        if (hash !== win.location.hash) win.history.replaceState(win.history.state, "", hash || `${win.location.pathname}${win.location.search}`);
        onHash();
    };
    const onClick = (e: MouseEvent) => {
        const on = e.target instanceof win.Element ? e.target : null;
        if (!on?.closest(".info-wrap")) closeInfo();
        // (A link to a place of this page, pressed plainly. One pressed with a key held is the browser's: a tab of its own.)
        const link = on?.closest('a[href^="#"]');
        if (!link || e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
        e.preventDefault();
        go(link.getAttribute("href") ?? "");
    };
    win.addEventListener("click", onClick);
    // Whose the person's own is: asked while somebody is signed in, and anew when that is somebody else.
    const endState = plugin.onState((state) => {
        const user = state.status === "starting" ? "" : state.user;
        if (user === m.user) return;
        m.user = user;
        stops.mine?.();
        stops.mine = undefined;
        m.mine = WAITING;
        if (user) stops.mine = watch(plugin, mineQuery, {}, (answer) => ((m.mine = answer), draw()));
        draw();
    });
    draw();
    tick();
    const endClock = hooks.every(1000, tick);
    if (place().part) settle();

    const unmount = () => {
        endClock();
        endState();
        win.removeEventListener("hashchange", onHash);
        win.removeEventListener("click", onClick);
        for (const stop of Object.values(stops)) stop?.();
        undo.forEach((fn) => fn());
    };
    return { go, unmount };
};
