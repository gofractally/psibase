// The psi page: a view of what data.js says. It keeps what the person is in
// the middle of typing and which section is open, and nothing else.
//
// A screen shows figures and little else. What a figure means is one step
// away: an "i" beside a heading says it in a sentence or two, and links to the
// part of the write-up (guide.js, the place #how) that says the rest.
//
// It runs in a frame of the network's home page (the dock). The page library
// (/common/common-lib.js, served by the network) says who is signed in, tells
// the dock where the page is, and hides what the dock already draws
// (`data-dock-hide`). Opened at psi's own address, the tab is handed to Home
// with psi open at the same place (`onlyInHome`), as every app does.

import { account as signedIn, dock, onlyInHome } from "/common/common-lib.js";
import * as data from "./data.js";
import { columnChart, lineChart, pieChart } from "./charts.js";
import { ABOUT, GUIDE } from "./guide.js";
import { TERMS, termLabel } from "./moon.js";

const UNIT = data.UNIT;
const TOKENS = data.TOKENS;

// ------------------------------------------------------------------ making elements
const h = (tag, attrs = {}, ...children) => {
    const node = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
        if (v === false || v === null || v === undefined) continue;
        if (k === "class") node.className = v;
        else if (k === "width" || k === "left") node.style[k] = v;
        else if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
        else if (v === true) node.setAttribute(k, "");
        else node.setAttribute(k, v);
    }
    for (const c of children.flat(Infinity)) if (c !== null && c !== undefined && c !== false) node.append(c);
    return node;
};
/** An account's name, shown one way everywhere: the @ mark and its own style. */
const account = (name) => h("span", { class: "acct" }, `@${name}`);
/** A token's name as the token service writes it: issuer.name. */
const token = (name) => h("span", { class: "token" }, `psi.${name}`);

// ------------------------------------------------------------------ the "i"
let shown = null; // closes the "i" that is open, if one is
/** An "i": a sentence or two on hover, focus or a tap, and a link to the write-up's part `part`. */
const info = (words, part) => {
    const tip = h("span", { class: "info-tip", role: "note", hidden: true }, h("span", { class: "info-box" }, h("span", {}, words), part && h("a", { href: `#how/${part}` }, "How it works")));
    const button = h("button", { class: "info", type: "button", "aria-label": "What this is", "aria-expanded": "false" }, "i");
    const wrap = h("span", { class: "info-wrap" }, button, tip);
    let pinned = false;
    const close = () => {
        tip.hidden = true;
        pinned = false;
        button.setAttribute("aria-expanded", "false");
        if (shown === close) shown = null;
    };
    const open = () => {
        if (shown && shown !== close) shown();
        shown = close;
        tip.hidden = false;
        button.setAttribute("aria-expanded", "true");
        // Kept inside the page, whichever side of it the "i" is on.
        tip.style.left = "0px";
        const over = tip.getBoundingClientRect().right - (document.documentElement.clientWidth - 8);
        tip.style.left = `${Math.max(8 - wrap.getBoundingClientRect().left, over > 0 ? -over : 0)}px`;
    };
    wrap.addEventListener("pointerenter", (e) => e.pointerType === "mouse" && open());
    wrap.addEventListener("pointerleave", (e) => e.pointerType === "mouse" && !pinned && close());
    button.addEventListener("focus", open);
    button.addEventListener("click", () => (pinned ? close() : ((pinned = true), open())));
    wrap.addEventListener("focusout", (e) => !wrap.contains(e.relatedTarget) && close());
    wrap.addEventListener("keydown", (e) => e.key === "Escape" && close());
    return wrap;
};
addEventListener("click", (e) => shown && !(e.target instanceof Element && e.target.closest(".info-wrap")) && shown());
/** A heading with its "i". */
const head = (tag, text, words, part, attrs = {}) => h(tag, attrs, text, words && info(words, part));
/** What a chart's lines are: a mark and a name for each. */
const legend = (...items) => h("p", { class: "legend" }, items.map(([cls, name]) => h("span", { class: "legend-item" }, h("span", { class: `key ${cls}`, "aria-hidden": "true" }), name)));

// ------------------------------------------------------------------ saying figures
const group = (whole) => String(whole).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
/** An amount in a token's smallest unit: up to the token's places, none it does not need. */
const amountOf = (atoms, places) => {
    const unit = 10 ** places;
    const whole = Math.floor(atoms / unit);
    const part = String(atoms % unit).padStart(places, "0").replace(/0+$/, "");
    return part ? `${group(whole)}.${part}` : group(whole);
};
/** An amount of psi, or of bonds, which are counted as psi is. */
const amount = (atoms) => amountOf(atoms, 4);
/** An amount of what a pool is paid in. */
const paid = (pay, atoms) => amountOf(atoms, TOKENS[pay].places);
/** A large amount to the nearest whole psi, for a figure read at a glance. */
const whole = (atoms) => group(Math.round(atoms / UNIT));
/** A large amount of psi in a few characters. */
const short = (atoms) => {
    const v = atoms / UNIT;
    return v >= 1e9 ? `${(v / 1e9).toFixed(2)}B` : v >= 1e6 ? `${(v / 1e6).toFixed(1)}M` : group(Math.round(v));
};
/** What one bond costs, in psi. */
const price = (p) => (p === null ? "none yet" : p.toFixed(4));
const percent = (y) => {
    if (y === null || y === undefined) return "none yet";
    const text = Math.abs(y * 100).toFixed(2);
    return `${y < 0 && Number(text) > 0 ? "\u2212" : ""}${text}%`;
};
const share = (part, total) => (total > 0 ? `${((part / total) * 100).toFixed(1)}%` : "none");
const axisAmount = (atoms) => {
    const v = atoms / UNIT;
    return v >= 1000000 ? `${Number((v / 1000000).toFixed(1))}M` : v >= 10000 ? `${Number((v / 1000).toFixed(0))}K` : group(v);
};
const axisBtc = (atoms) => String(Number((atoms / TOKENS.btc.unit).toFixed(2)));
// Days are said as the network counts them (UTC), the same day a bond is named for.
const day = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" });
const dayTime = new Intl.DateTimeFormat(undefined, { weekday: "short", day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });
const utcTime = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit", timeZone: "UTC" });
const clockTime = new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit", timeZone: "UTC" });
const monthYear = new Intl.DateTimeFormat(undefined, { month: "short", year: "2-digit", timeZone: "UTC" });
const date = (s) => day.format(new Date(s * 1000));
/** A day by its number since 1970 (UTC), and the same in few characters for an axis. */
const dayOnly = (number) => day.format(new Date(number * 86400000));
const dayShort = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", timeZone: "UTC" });
/** A moment, in few characters, as the network counts it (UTC). */
const stamp = (s) => `${utcTime.format(new Date(s * 1000))} UTC`;
const dateTime = (s) => `${dayTime.format(new Date(s * 1000))} (${utcTime.format(new Date(s * 1000))} UTC)`;
const until = (seconds) => {
    if (seconds < 60) return "less than a minute";
    const d = Math.floor(seconds / 86400);
    const hr = Math.floor((seconds % 86400) / 3600);
    const min = Math.floor((seconds % 3600) / 60);
    const say = (n, word) => `${n} ${word}${n === 1 ? "" : "s"}`;
    return d >= 10 ? say(d, "day") : d > 0 ? `${say(d, "day")} ${say(hr, "hour")}` : hr > 0 ? `${say(hr, "hour")} ${say(min, "minute")}` : say(min, "minute");
};
/** What was typed as an amount of a token of `places` places, in its smallest unit; NaN if it is no amount. */
const typed = (text, places = 4) => {
    const clean = text.replace(/[,\s]/g, "");
    if (!new RegExp(`^\\d*(\\.\\d{0,${places}})?$`).test(clean) || clean === "" || clean === ".") return NaN;
    const [whole, part = ""] = clean.split(".");
    return Number(whole || "0") * 10 ** places + Number((part + "0".repeat(places)).slice(0, places));
};
/** The price of one psi in btc, to ten places: a psi is a few millionths of a btc. */
const btcPrice = (p) => (p === null ? "none yet" : p.toFixed(10));
/** The same in sats (a sat is 0.00000001 btc), for an axis. */
const sats = (p) => (p * 1e8).toFixed(1);

// ------------------------------------------------------------------ what the page itself keeps
const SECTIONS = [
    ["auctions", "Auctions"],
    ["bonds", "My bonds"],
    ["history", "History"],
    ["supply", "Supply"],
    ["budget", "Budget"],
    ["terms", "Terms"],
];
/** A place that had another name before. */
const MOVED = { reserves: "supply" };
/** `paying`: a term's number, or "btc" for today's btc pool, or null. */
const ui = { paying: null, typed: "", hist: "bonds", market: 12, allClosings: false, allDays: false, allMoons: false };
let undo = []; // what to take down before the view is drawn again (the charts' observers)
const view = document.getElementById("view");
const said = document.getElementById("said");
/** Where the page is: a section, and for the write-up (#how/part) one of its parts. */
const place = () => {
    const [asked, part] = location.hash.slice(1).split("/");
    const id = MOVED[asked] || asked;
    return { id: id === "how" || SECTIONS.some(([s]) => s === id) ? id : "auctions", part };
};
const section = () => place().id;

const say = (result) => {
    said.hidden = false;
    said.className = `said ${result.ok ? "ok" : "refused"}`;
    said.textContent = result.words;
};
const act = (result) => (say(result), result);

// ------------------------------------------------------------------ small pieces
const moonIcon = (fraction) => {
    const NS = "http://www.w3.org/2000/svg";
    const r = 15;
    const root = document.createElementNS(NS, "svg");
    root.setAttribute("viewBox", "-18 -18 36 36");
    root.setAttribute("class", "moon");
    root.setAttribute("aria-hidden", "true");
    const disc = document.createElementNS(NS, "circle");
    disc.setAttribute("r", r);
    disc.setAttribute("class", "moon-lit");
    root.append(disc);
    // The dark part: grows from the right after a full moon, shrinks to the left before one.
    const waning = fraction < 0.5;
    const f = waning ? fraction : 1 - fraction;
    const rx = Math.abs(Math.cos(2 * Math.PI * f)) * r;
    const shade = document.createElementNS(NS, "path");
    shade.setAttribute("d", `M0,${-r}A${r},${r} 0 0,1 0,${r}A${rx.toFixed(2)},${r} 0 0,${f < 0.25 ? 0 : 1} 0,${-r}Z`);
    shade.setAttribute("class", "moon-dark");
    if (!waning) shade.setAttribute("transform", "scale(-1,1)");
    root.append(shade);
    return root;
};
const tile = (label, value, note) => h("div", { class: "tile" }, h("p", { class: "tile-label" }, label), h("p", { class: "tile-value" }, value), note && h("p", { class: "muted small" }, note));
/** A table's column names; from column `numbersFrom` on they stand over figures. */
const heads = (names, numbersFrom = 1) => h("thead", {}, h("tr", {}, names.map((t, i) => h("th", { scope: "col", class: i >= numbersFrom && t ? "num" : "" }, t))));
/** A figure in a table. `label` names it where the table is drawn as cards. */
const cell = (label, ...content) => h("td", { class: "num", "data-label": label }, content);
const more = (all, count, word, flip) => h("button", { class: "quiet", onclick: () => (flip(), draw()) }, all ? "Show fewer" : `Show all ${count} ${word}`);

// ------------------------------------------------------------------ Auctions
const auctions = () => {
    const c = data.clock();
    const u = data.user();
    const hero = h(
        "section",
        { class: "hero" },
        moonIcon(c.fraction),
        h(
            "div",
            {},
            h("p", { class: "eyebrow" }, `Bond auctions close · moon ${c.moon}`, info("At every full moon seven auctions close, one for each term. A bond pays one psi on the day it matures.", "auctions")),
            h("p", { class: "hero-figure" }, "in ", h("span", { id: "countdown" }, until(c.closes - c.now))),
            h("p", { class: "muted" }, dateTime(c.closes)),
        ),
    );
    const standing = !u.account
        ? h("p", { class: "notice" }, "Sign in to take part.")
        : !u.accepted
        ? h("p", { class: "notice" }, "Accept psi to take part: ", h("a", { href: "#terms" }, "Terms"), ".")
        : h("p", { class: "muted" }, account(u.account), ` holds ${amount(u.psi)} psi and ${paid("btc", u.btc)} btc.`);

    const row = (m) => {
        const open = ui.paying === m.term;
        const cells = [
            h("th", { scope: "row" }, h("strong", {}, termLabel(m.term)), h("span", { class: "sub" }, token(m.token), ` · ${date(m.matures)}`)),
            cell(
                "In the pool",
                whole(m.pooled),
                h("span", { class: "sub" }, m.full ? "full" : `of ${whole(m.forSale)}`),
                h("span", { class: "meter small", role: "img", "aria-label": `${share(m.pooled, m.forSale)} of what the pool takes` }, h("span", { class: "meter-fill", width: `${Math.min(100, (m.pooled / m.forSale) * 100).toFixed(1)}%` })),
            ),
            cell("Price", price(m.price)),
            cell("Yield a year", percent(m.yearly)),
            cell("Yours", m.mine > 0 ? [amount(m.mine), h("span", { class: "sub" }, `≈ ${amount(m.mineBonds)} bonds`)] : h("span", { class: "muted" }, "nothing")),
            h(
                "td",
                { class: "do" },
                h("button", { class: "primary", disabled: !u.account || !u.accepted || m.full, "aria-expanded": String(open), onclick: () => ((ui.paying = open ? null : m.term), (ui.typed = ""), draw()) }, m.full ? "Full" : "Pay in"),
            ),
        ];
        const rows = [h("tr", { class: open ? "open" : "" }, cells)];
        if (open) rows.push(h("tr", { class: "panel-row" }, h("td", { colspan: "6" }, payPanel(m, u))));
        return rows;
    };
    const table = h("table", { class: "rtable markets" }, heads(["Term", "In the pool, psi", "Price, psi a bond", "Yield a year", "Yours, psi", ""]), h("tbody", {}, data.markets().map(row)));
    return [
        hero,
        standing,
        head("h2", "This moon's pools", "Pay psi into a term's pool before the full moon. At the closing the term's 1,000,000 bonds are divided by what each paid, so everyone in a pool pays the same price. A pool is full at one psi a bond.", "auctions"),
        table,
        head("h2", "Today's btc pool", "Every day 70,000 psi is sold for btc. At 00:00 UTC it is divided among those who paid btc in, by what each paid. The btc then goes into the psi/btc market.", "btc", { id: "btc-pool" }),
        btcPool(u),
        head("h3", "btc paid in, last 30 days", "One column a day: the btc paid for that day's 70,000 psi.", "btc"),
        h("div", { class: "card" }, proceedsChart(data.btcDays(30))),
        h("p", { class: "more" }, h("a", { href: "#history", onclick: () => (ui.hist = "btc") }, "Day by day")),
    ];
};

const payPanel = (m, u) => {
    const held = u.psi;
    const estimate = h("p", { class: "estimate", "aria-live": "polite" });
    const input = h("input", { id: "pay-amount", type: "text", inputmode: "decimal", autocomplete: "off", placeholder: "0", value: ui.typed });
    const button = h("button", { class: "primary" }, "Pay in");
    const tell = () => {
        ui.typed = input.value;
        const atoms = typed(input.value, 4);
        const real = Number.isInteger(atoms) && atoms > 0;
        const fits = real && atoms <= held && atoms <= m.room;
        button.disabled = !fits;
        // The press is final, so the button says what it will pay.
        button.textContent = fits ? `Pay ${amount(atoms)} psi` : "Pay in";
        if (input.value.trim() === "") estimate.textContent = `You hold ${amount(held)} psi. The pool has room for ${amount(m.room)} psi.`;
        else if (!real) estimate.textContent = "An amount of psi, to 4 decimal places at most.";
        else if (atoms > held) estimate.textContent = `More than the ${amount(held)} psi you hold.`;
        else if (atoms > m.room) estimate.textContent = `The pool has room for ${amount(m.room)} psi only.`;
        else {
            const q = data.quote(m.term, atoms);
            estimate.replaceChildren(`≈ ${amount(q.mineBonds)} `, token(m.token), ` at ${price(q.price)} psi a bond, ${percent(q.yearly)} a year, if it closed now.`, q.full ? " Fills the pool." : "");
        }
    };
    input.addEventListener("input", tell);
    button.addEventListener("click", () => {
        const result = act(data.bid(m.term, typed(input.value, 4)));
        if (result.ok) ((ui.paying = null), (ui.typed = ""), draw());
    });
    tell();
    return h(
        "div",
        { class: "panel" },
        h("label", { for: "pay-amount" }, `psi into the ${termLabel(m.term)} pool`),
        h("div", { class: "panel-line" }, input, button, h("button", { class: "quiet", onclick: () => ((ui.paying = null), draw()) }, "Close")),
        estimate,
        h("p", { class: "caution" }, "A payment cannot be taken back. ", h("a", { href: "#terms" }, "Paying in accepts the bond's terms"), "."),
    );
};

/** The btc pool's proceeds, a column a day: what was paid for each day's 70,000 psi. */
const proceedsChart = (days) => {
    const box = h("div", {});
    undo.push(
        columnChart(box, {
            label: `btc paid into the pool on each of the last ${days.length} days`,
            yFormat: axisBtc,
            columns: days.map((d, i) => ({
                value: d.btc,
                tick: i % 5 === 0 ? dayShort.format(new Date(d.day * 86400000)) : "",
                heading: dayOnly(d.day),
                rows: [
                    { name: "btc paid", value: paid("btc", d.btc) },
                    { name: "psi sold for it", value: amount(d.sold) },
                    { name: "btc a psi", value: btcPrice(d.price) },
                    { name: "new psi beside it, into the market", value: amount(d.matched) },
                ],
            })),
        }),
    );
    return box;
};

/** Today's btc pool: 70,000 psi for whoever pays btc before the day ends. Not tied to the moon. */
const btcPool = (u) => {
    const c = data.clock();
    const p = data.btcPool();
    const open = ui.paying === "btc";
    const fact = (label, value, note) => h("div", { class: "fact" }, h("p", { class: "tile-label" }, label), h("p", { class: "fact-value" }, value), note && h("p", { class: "muted small" }, note));
    const facts = h(
        "div",
        { class: "facts-row" },
        fact("Closes", h("span", { id: "btc-countdown" }, `in ${until(p.closes - c.now)}`), "00:00 UTC, every day"),
        fact("For sale", `${amount(p.sold)} psi`),
        fact("In the pool", `${paid("btc", p.pooled)} btc`, `${p.bidders} paying in`),
        fact("Price now", `${btcPrice(p.price)} btc`, `market ${btcPrice(p.spot)}`),
    );
    const press = h("button", { class: "primary", disabled: !u.account || !u.accepted, "aria-expanded": String(open), onclick: () => ((ui.paying = open ? null : "btc"), (ui.typed = ""), draw()) }, "Pay in btc");
    const yours = p.mine > 0 && h("span", { class: "yours" }, `Yours: ${paid("btc", p.mine)} btc ≈ ${amount(p.minePsi)} psi`);
    return h("div", { class: `card pool${open ? " open" : ""}` }, facts, h("div", { class: "pool-do" }, press, yours), open && btcPanel(p, u));
};

const btcPanel = (p, u) => {
    const held = u.btc;
    const estimate = h("p", { class: "estimate", "aria-live": "polite" });
    const input = h("input", { id: "pay-amount", type: "text", inputmode: "decimal", autocomplete: "off", placeholder: "0", value: ui.typed });
    const button = h("button", { class: "primary" }, "Pay in");
    const tell = () => {
        ui.typed = input.value;
        const atoms = typed(input.value, 8);
        const real = Number.isInteger(atoms) && atoms > 0;
        const fits = real && atoms <= held;
        button.disabled = !fits;
        button.textContent = fits ? `Pay ${paid("btc", atoms)} btc` : "Pay in";
        if (input.value.trim() === "") estimate.textContent = `You hold ${paid("btc", held)} btc.`;
        else if (!real) estimate.textContent = "An amount of btc, to 8 decimal places at most.";
        else if (atoms > held) estimate.textContent = `More than the ${paid("btc", held)} btc you hold.`;
        else {
            const q = data.btcQuote(atoms);
            estimate.textContent = `≈ ${amount(q.minePsi)} psi at ${btcPrice(q.price)} btc a psi, if the day ended now.`;
        }
    };
    input.addEventListener("input", tell);
    button.addEventListener("click", () => {
        const result = act(data.bidBtc(typed(input.value, 8)));
        if (result.ok) ((ui.paying = null), (ui.typed = ""), draw());
    });
    tell();
    return h(
        "div",
        { class: "panel" },
        h("label", { for: "pay-amount" }, "btc into today's pool"),
        h("div", { class: "panel-line" }, input, button, h("button", { class: "quiet", onclick: () => ((ui.paying = null), draw()) }, "Close")),
        estimate,
        h("p", { class: "caution" }, "A payment cannot be taken back."),
    );
};

// ------------------------------------------------------------------ My bonds
const bonds = () => {
    const c = data.clock();
    const u = data.user();
    const list = data.holdings();
    const mine = data.markets().filter((m) => m.mine > 0);
    const pool = data.btcPool();
    const out = [
        head("h1", "My bonds", "A bond is a token named for the day it matures. From that day, send it to psi and be paid one psi for it.", "bonds"),
        u.account ? h("p", { class: "muted" }, account(u.account), u.accepted ? ` holds ${amount(u.psi)} psi and ${paid("btc", u.btc)} btc.` : " has not accepted psi.") : h("p", { class: "muted" }, "Nobody is signed in."),
    ];
    if (!list.length) out.push(h("p", { class: "empty" }, "No bonds yet."));
    else
        out.push(
            h(
                "table",
                { class: "rtable" },
                heads(["Bond", "Matures", "You hold", ""], 2),
                h(
                    "tbody",
                    {},
                    list.map((b) =>
                        h(
                            "tr",
                            {},
                            h("th", { scope: "row", "data-label": "Bond" }, token(b.token)),
                            h(
                                "td",
                                { "data-label": "Matures" },
                                date(b.matures),
                                b.redeemable ? h("span", { class: "status good" }, h("span", { class: "tick-mark", "aria-hidden": "true" }, "✓"), " Matured") : h("span", { class: "sub" }, `in ${until(b.matures - c.now)}`),
                            ),
                            cell("You hold", amount(b.amount)),
                            h("td", { class: "do" }, b.redeemable ? h("button", { class: "primary", onclick: () => act(data.redeem(b.maturesIndex)) }, `Redeem for ${amount(b.amount)} psi`) : h("span", { class: "muted" }, "not yet")),
                        ),
                    ),
                ),
            ),
        );
    if (mine.length || pool.mine > 0)
        out.push(
            h("h2", {}, "In the pools"),
            h(
                "ul",
                { class: "plain" },
                mine.map((m) => h("li", {}, `${amount(m.mine)} psi · ${termLabel(m.term)} pool · ≈ ${amount(m.mineBonds)} `, token(m.token))),
                pool.mine > 0 && h("li", {}, `${paid("btc", pool.mine)} btc · today's btc pool · ≈ ${amount(pool.minePsi)} psi`),
            ),
        );
    return out;
};

// ------------------------------------------------------------------ History
const history = () => {
    const which = ui.hist;
    const filter = h(
        "div",
        { class: "filter", role: "radiogroup", "aria-label": "Which sales" },
        [
            ["bonds", "Bond auctions"],
            ["btc", "Daily btc pool"],
        ].map(([id, name]) => h("button", { role: "radio", "aria-checked": String(id === which), class: id === which ? "chip on" : "chip", onclick: () => ((ui.hist = id), draw()) }, name)),
    );
    return [h("h1", {}, "History"), filter, which === "btc" ? btcHistory() : bondHistory()];
};

const bondHistory = () => {
    const last = data.curve(0);
    const before = [1, 2, 3].map((back) => data.curve(back)).filter((c) => c.length);
    const moon = last[0];
    const curveBox = h("div", {});
    undo.push(
        lineChart(curveBox, {
            label: `Yield a year by term at the closing of moon ${moon.moon}`,
            height: 220,
            yFormat: (v) => `${(v * 100).toFixed(1)}%`,
            positions: TERMS.map((t) => ({ heading: termLabel(t), tick: `${t}` })),
            series: [{ name: `moon ${moon.moon}`, main: true, values: last.map((c) => c.yearly) }, ...before.map((c) => ({ name: `moon ${c[0].moon}`, values: c.map((x) => x.yearly) }))],
        }),
    );
    const columns = (first) => heads([first, "Bond", "Bonds sold", "psi paid", "Price", "Yield a year"], 2);
    const figures = (c) => [cell("Bonds sold", whole(c.sold)), cell("psi paid", whole(c.pooled)), cell("Price", price(c.price)), cell("Yield a year", percent(c.yearly))];
    const lastTable = h(
        "table",
        { class: "rtable" },
        columns("Term"),
        h(
            "tbody",
            {},
            last.map((c) => h("tr", {}, h("th", { scope: "row", "data-label": "Term" }, termLabel(c.term)), h("td", { "data-label": "Bond" }, token(c.token)), figures(c))),
        ),
    );

    // One term over time. The filter is one row above everything it scopes.
    const chosen = ui.market;
    const filter = h(
        "div",
        { class: "filter", role: "radiogroup", "aria-label": "Term" },
        TERMS.map((t) => h("button", { role: "radio", "aria-checked": String(t === chosen), class: t === chosen ? "chip on" : "chip", onclick: () => ((ui.market = t), draw()) }, termLabel(t))),
    );
    const own = data.closings(chosen);
    const others = TERMS.filter((t) => t !== chosen).map((t) => ({ term: t, list: data.closings(t) }));
    const positions = own.map((c, i) => ({ heading: `Moon ${c.moon}, ${date(c.closed)}`, tick: i % 6 === 0 || i === own.length - 1 ? monthYear.format(new Date(c.closed * 1000)) : "" }));
    const yieldBox = h("div", {});
    undo.push(
        lineChart(yieldBox, {
            label: `Yield a year at each closing of the ${termLabel(chosen)} term, with the other six terms for comparison`,
            yFormat: (v) => `${(v * 100).toFixed(1)}%`,
            positions,
            series: [{ name: termLabel(chosen), main: true, values: own.map((c) => c.yearly) }, ...others.map((o) => ({ name: termLabel(o.term), values: o.list.map((c) => c.yearly) }))],
        }),
    );
    const paidBox = h("div", {});
    undo.push(
        columnChart(paidBox, {
            label: `psi paid into the ${termLabel(chosen)} pool at each closing`,
            yFormat: axisAmount,
            reference: { value: data.FOR_SALE, name: "full at" },
            columns: own.map((c, i) => ({
                value: c.pooled,
                tick: positions[i].tick,
                heading: positions[i].heading,
                rows: [
                    { name: "psi paid", value: amount(c.pooled) },
                    { name: "bonds sold", value: amount(c.sold) },
                    { name: "psi a bond", value: price(c.price) },
                ],
            })),
        }),
    );
    const newest = [...own].reverse();
    const table = h(
        "table",
        { class: "rtable" },
        columns("Closed"),
        h(
            "tbody",
            {},
            (ui.allClosings ? newest : newest.slice(0, 8)).map((c) => h("tr", {}, h("th", { scope: "row", "data-label": "Closed" }, `Moon ${c.moon}`, h("span", { class: "sub" }, date(c.closed))), h("td", { "data-label": "Bond" }, token(c.token)), figures(c))),
        ),
    );
    return [
        head("h2", `Yield by term, moon ${moon.moon}`, "What each term closed at, as a yield a year. Along the bottom: moons to maturity.", "yield"),
        legend(["line-main", `moon ${moon.moon}, ${date(moon.closed)}`], ["line-context", "the three closings before"]),
        h("div", { class: "card" }, curveBox),
        lastTable,
        h("h2", {}, "One term, every closing"),
        filter,
        head("h3", "Yield a year", "A bond bought below one psi pays one psi at maturity; the gain is stated as a yield a year.", "yield"),
        legend(["line-main", termLabel(chosen)], ["line-context", "the other six terms"]),
        h("div", { class: "card" }, yieldBox),
        head("h3", "psi paid into the pool", "One column a closing. The dashed line is where the pool is full, at one psi a bond: the lower a column stands under it, the cheaper the bond.", "auctions"),
        h("div", { class: "card" }, paidBox),
        table,
        own.length > 8 && more(ui.allClosings, own.length, "closings", () => (ui.allClosings = !ui.allClosings)),
    ];
};

const btcHistory = () => {
    const days = data.btcDays(30);
    const positions = days.map((d, i) => ({ heading: `${dayOnly(d.day)}`, tick: i % 5 === 0 ? dayShort.format(new Date(d.day * 86400000)) : "" }));
    const priceBox = h("div", {});
    undo.push(
        lineChart(priceBox, {
            label: "What a psi cost in the btc pool at the end of each of the last 30 days, with the price in the psi/btc market for comparison",
            yFormat: sats,
            positions,
            series: [
                { name: "sats a psi, the pool", main: true, values: days.map((d) => d.price) },
                { name: "sats a psi, the market", values: days.map((d) => d.spot) },
            ],
        }),
    );
    const newest = [...days].reverse();
    const table = h(
        "table",
        { class: "rtable" },
        heads(["Day", "btc paid", "Price, btc a psi", "Market price", "New psi into the market", "Paid in"]),
        h(
            "tbody",
            {},
            (ui.allDays ? newest : newest.slice(0, 8)).map((d) =>
                h(
                    "tr",
                    {},
                    h("th", { scope: "row", "data-label": "Day" }, dayOnly(d.day)),
                    cell("btc paid", paid("btc", d.btc)),
                    cell("Price, btc a psi", btcPrice(d.price)),
                    cell("Market price", btcPrice(d.spot)),
                    cell("New psi into the market", whole(d.matched)),
                    cell("Paid in", `${d.bidders} accounts`),
                ),
            ),
        ),
    );
    return [
        head("h2", "btc paid in, last 30 days", "One column a day: the btc paid for that day's 70,000 psi. Each day's btc went into the psi/btc market with new psi beside it.", "btc"),
        h("div", { class: "card" }, proceedsChart(days)),
        head("h3", "Price of a psi, in sats", "What a psi cost in each day's pool, beside its price in the psi/btc market. A sat is 0.00000001 btc.", "btc"),
        legend(["line-main", "the pool"], ["line-context", "the psi/btc market"]),
        h("div", { class: "card" }, priceBox),
        table,
        newest.length > 8 && more(ui.allDays, newest.length, "days", () => (ui.allDays = !ui.allDays)),
    ];
};

// ------------------------------------------------------------------ Supply
/** How much of what is owed on bonds the reserves hold. It can be more than all of it. */
const coverTile = (r) => {
    const label = h("p", { class: "tile-label" }, "Covered by reserves");
    if (r.owed <= 0) return h("div", { class: "tile" }, label, h("p", { class: "tile-value" }, "Nothing owed"));
    const cover = r.held / r.owed;
    const figure = `${(cover * 100).toFixed(1)}%`;
    // The track is all that is owed. Where the reserves are more than that, the track is the reserves and a mark stands at what is owed.
    const scale = Math.max(1, cover);
    const over = r.held - r.owed;
    return h(
        "div",
        { class: "tile" },
        label,
        h("p", { class: "tile-value", id: "cover" }, figure),
        h(
            "div",
            { class: "meter", role: "meter", "aria-valuemin": "0", "aria-valuemax": (scale * 100).toFixed(1), "aria-valuenow": (cover * 100).toFixed(1), "aria-valuetext": `${figure} of what is owed`, "aria-label": "The reserves, as a share of what is owed on bonds" },
            h("div", { class: "meter-fill", width: `${((cover / scale) * 100).toFixed(1)}%` }),
            over > 0 && h("div", { class: "meter-mark", left: `${(100 / scale).toFixed(1)}%` }),
        ),
        over > 0 && h("p", { class: "muted small" }, `mark at 100% · ${whole(over)} psi over`),
    );
};

const supply = () => {
    const s = data.supply();
    const r = data.reserves();
    const mk = data.market();
    const pieBox = h("div", {});
    undo.push(
        pieChart(pieBox, {
            label: `Every psi issued or promised, ${whole(s.whole)} in all, by where it is now`,
            centre: { figure: `${short(s.whole)} psi`, caption: "issued or promised" },
            parts: s.parts.map((p) => ({
                name: p.name,
                label: p.short,
                cls: p.key,
                value: p.value,
                share: share(p.value, s.whole),
                rows: [
                    { name: "psi", value: whole(p.value) },
                    { name: "of all issued or promised", value: share(p.value, s.whole) },
                ],
            })),
        }),
    );
    const supplyTable = h(
        "table",
        { class: "rtable supply-table" },
        heads(["Where", "psi", "Share"]),
        h(
            "tbody",
            {},
            s.parts.map((p) => h("tr", {}, h("th", { scope: "row" }, h("span", { class: `swatch ${p.key}`, "aria-hidden": "true" }), p.name), cell("psi", whole(p.value)), cell("Share", share(p.value, s.whole)))),
            h("tr", { class: "total" }, h("th", { scope: "row" }, h("strong", {}, "Issued or promised")), cell("psi", whole(s.whole)), cell("Share", "100.0%")),
        ),
    );
    const issuedFacts = h(
        "dl",
        { class: "facts" },
        h("dt", {}, "At the boot"),
        h("dd", {}, `${whole(s.boot)} psi`),
        h("dt", {}, "For the budget"),
        h("dd", {}, `${whole(s.sinceBudget)} psi`),
        h("dt", {}, "To redeem bonds"),
        h("dd", {}, `${whole(s.sinceRedeem)} psi`),
        h("dt", {}, "Beside btc, into the market"),
        h("dd", {}, `${whole(s.sinceMarket)} psi`),
        h("dt", {}, "Ever issued"),
        h("dd", {}, h("strong", {}, `${whole(s.issued)} psi`)),
    );
    // psi's own account: what it holds and what it owes.
    const entry = (name, note, side, figure) => h("tr", {}, h("th", { scope: "row" }, h("strong", {}, name), note && h("span", { class: "sub" }, note)), h("td", { "data-label": "Holds or owes" }, side), cell("Amount", figure));
    const sheet = h(
        "table",
        { class: "rtable sheet", id: "sheet" },
        heads(["What", "Holds or owes", "Amount"], 2),
        h(
            "tbody",
            {},
            entry("Reserves", null, "Holds", `${whole(r.held)} psi`),
            entry("psi/btc market shares", [`${(mk.share * 100).toFixed(1)}% of the market on `, account(mk.account)], "Holds", `${paid("btc", mk.mine.btc)} btc and ${whole(mk.mine.psi)} psi`),
            entry("Bonds not yet redeemed", null, "Owes", `${whole(r.owed)} psi`),
        ),
    );
    const marketFacts = h(
        "dl",
        { class: "facts" },
        h("dt", {}, "Market price"),
        h("dd", {}, `${btcPrice(mk.price)} btc a psi`),
        h("dt", {}, "In the market"),
        h("dd", {}, `${paid("btc", mk.all.btc)} btc and ${whole(mk.all.psi)} psi`),
        h("dt", {}, "Put in by psi"),
        h("dd", {}, `${paid("btc", mk.put.btc)} btc and ${whole(mk.put.psi)} new psi, over ${group(mk.put.days)} days`),
    );
    const tiles = h(
        "div",
        { class: "tiles" },
        tile("In reserves", `${whole(r.held)} psi`),
        tile("Owed on bonds", `${whole(r.owed)} psi`, r.overdue > 0 ? `${whole(r.overdue)} matured` : null),
        coverTile(r),
        tile("Redeemed so far", `${whole(r.redeemed)} psi`, `${whole(r.issued)} newly issued`),
    );
    const box = h("div", {});
    const first = r.schedule.length ? r.schedule[0].index : 0;
    const lastIndex = r.schedule.length ? r.schedule[r.schedule.length - 1].index : 0;
    const byIndex = new Map(r.schedule.map((x) => [x.index, x]));
    const columns = [];
    for (let i = first; i <= lastIndex; i++) {
        const x = byIndex.get(i);
        const at = x ? x.matures : r.schedule[0].matures + (i - first) * data.clock().period;
        const year = new Date(at * 1000).getUTCFullYear();
        const prevYear = new Date((at - data.clock().period) * 1000).getUTCFullYear();
        columns.push({
            value: x ? x.owed : 0,
            tick: year !== prevYear ? String(year) : "",
            heading: `Full moon of ${date(at)}`,
            rows: x ? [{ name: "bonds maturing", value: amount(x.owed) }, { name: "the bond", value: `psi.${x.token}` }] : [{ name: "bonds maturing", value: "0" }],
        });
    }
    const firstTick = columns.findIndex((c) => c.tick);
    if (columns.length && (firstTick < 0 || firstTick > 4)) columns[0].tick = String(new Date(r.schedule[0].matures * 1000).getUTCFullYear());
    if (columns.length) undo.push(columnChart(box, { label: "Bonds maturing at each coming full moon", yFormat: axisAmount, columns, height: 240 }));
    const table = h(
        "table",
        { class: "rtable" },
        heads(["Matures", "Bond", "Bonds not yet redeemed"], 2),
        h(
            "tbody",
            {},
            r.schedule.slice(0, 12).map((x) => h("tr", {}, h("th", { scope: "row", "data-label": "Matures" }, date(x.matures)), h("td", { "data-label": "Bond" }, token(x.token)), cell("Bonds not yet redeemed", whole(x.owed)))),
        ),
    );
    return [
        head("h1", "Supply", "Every psi issued or promised, by where it is now. A bond counts as the one psi it will pay. What psi itself holds in reserves is in no part.", "supply"),
        h("div", { class: "supply" }, h("div", { class: "card" }, pieBox), supplyTable),
        head("h2", "Issued", "New psi is issued for three things only: the budget and redeemed bonds, where the reserves do not cover them, and to stand beside the btc that goes into the psi/btc market.", "supply"),
        issuedFacts,
        head("h2", "What psi holds and owes", "Each day's btc from the pool goes into the psi/btc market with newly issued psi beside it, as much as leaves the price unchanged. psi keeps the market's shares; what they stand for moves with the price.", "market", { id: "holds" }),
        sheet,
        marketFacts,
        head("h2", "Reserves", "What is paid for bonds is kept as reserves. Redeemed bonds and the budget are paid out of them first; only what they do not cover is newly issued.", "reserves", { id: "reserves-part" }),
        tiles,
        head("h2", "Bonds maturing", "One column a full moon, as far ahead as a bond has been sold.", "bonds"),
        h("div", { class: "card" }, box),
        table,
    ];
};

// ------------------------------------------------------------------ Budget
/** An address as the token service writes it: who holds it, for whom, on what terms. */
const address = (a) => h("span", { class: "token" }, `{${a[0]}, ${a[1]}, ${a[2]}}`);
const pokeWords = (b) => `Last poke ${until(b.waiting)} ago · ${amount(b.built)} psi built up: ${amount(b.next.fromReserves)} from reserves, ${amount(b.next.minted)} new`;
const minersToday = (m, c) => `${group(m.proofs)} ${m.proofs === 1 ? "proof" : "proofs"}${m.each ? ` · ${amount(m.each)} psi each` : ""} · ends in ${until(m.closes - c.now)}`;
const minersHour = (m, c) => `${m.hour.got} of 60 wanted last hour: ${m.hour.change >= 0 ? "raised" : "lowered"} ${Math.abs(m.hour.change * 100).toFixed(1)}% at ${clockTime.format(new Date(m.hour.at * 1000))} UTC · next in ${until(m.hour.next - c.now)}`;
const faucetNow = (f, c) => `${group(f.shares)} ${f.shares === 1 ? "share" : "shares"}${f.each ? ` · ${amount(f.each)} psi each` : ""} · ends in ${until(f.closes - c.now)}`;
/** The budget builds up by the second: its figures are said again, in place, with nothing else touched. */
const tickBudget = () => {
    const c = data.clock();
    const b = data.budget();
    const set = (id, text) => {
        const node = document.getElementById(id);
        if (node) node.textContent = text;
    };
    set("poke-words", pokeWords(b));
    for (const l of b.lines) set(`built-${l.key}`, amount(l.built));
    set("built-all", amount(b.built));
    set("producers-waiting", `${amount(b.lines.find((l) => l.key === "producers").built)} psi`);
    set("miners-today", minersToday(data.mining(), c));
    set("miners-hour", minersHour(data.mining(), c));
    set("faucet-now", faucetNow(data.faucet(), c));
};

const budget = () => {
    const c = data.clock();
    const b = data.budget();
    const m = data.mining();
    const f = data.faucet();
    const mk = data.market();
    const p = data.btcPool();
    const line = (key) => b.lines.find((l) => l.key === key);
    const lines = h(
        "table",
        { class: "rtable" },
        heads(["Line", "Pays", "A day", "Built up", "Paid so far"], 2),
        h(
            "tbody",
            {},
            b.lines.map((l) =>
                h("tr", {}, h("th", { scope: "row" }, h("strong", {}, l.name)), h("td", { "data-label": "Pays" }, l.address ? address(l.address) : "the day's btc pool"), cell("A day", whole(l.rate)), h("td", { class: "num", "data-label": "Built up", id: `built-${l.key}` }, amount(l.built)), cell("Paid so far", whole(l.paid))),
            ),
            h("tr", { class: "total" }, h("th", { scope: "row" }, h("strong", {}, "All of it")), h("td", {}, ""), cell("A day", whole(b.rate)), h("td", { class: "num", "data-label": "Built up", id: "built-all" }, amount(b.built)), cell("Paid so far", whole(b.paid))),
        ),
    );
    const receipt = (id, name, who, received, words, facts) =>
        h(
            "section",
            { class: "card receipt", id },
            h("h3", {}, name, " ", account(who), info(words, "budget")),
            h("p", { class: "tile-value" }, `${whole(received)} psi`),
            h("p", { class: "muted small" }, "received so far"),
            h("dl", { class: "facts" }, facts.map(([label, value, at]) => [h("dt", {}, label), h("dd", { id: at }, value)])),
        );
    const receipts = h(
        "div",
        { class: "receipts" },
        receipt("paid-producers", "Producers", "producers", line("producers").paid, "It streams into the account's balance and is paid when the producers poke. How the producers divide it is their own contract's decision.", [
            ["Rate", `${whole(line("producers").rate)} psi a day`],
            ["Unclaimed", `${amount(line("producers").built)} psi`, "producers-waiting"],
        ]),
        receipt("paid-miners", "Bitcoin miners", "minebtc", line("minebtc").paid, "The contract for merged mining with bitcoin. Each day's 70,000 psi is divided among that day's proofs of work. The work asked of a proof is set every 60 minutes, to bring one proof a minute.", [
            ["Rate", `${whole(line("minebtc").rate)} psi a day`],
            ["Today", minersToday(m, c), "miners-today"],
            ["Difficulty", minersHour(m, c), "miners-hour"],
        ]),
        receipt("paid-faucet", "New users' faucet", "minewasm", line("minewasm").paid, "Mining with the network's own wasm algorithm, which rewards faster WebAssembly engines, and a way for a new user to earn a first psi. Every 7 minutes that window's psi is divided among the shares submitted in it. The work asked brings one share every 15 seconds.", [
            ["Rate", `${whole(line("minewasm").rate)} psi a day: ${amount(f.pot)} every 7 minutes`],
            ["This window", faucetNow(f, c), "faucet-now"],
        ]),
    );
    const minersTable = h(
        "table",
        { class: "rtable" },
        h("caption", {}, "Bitcoin miners, last 7 days"),
        heads(["Day", "Proofs", "psi a proof", "Accounts paid"]),
        h(
            "tbody",
            {},
            m.days.map((d) => h("tr", {}, h("th", { scope: "row", "data-label": "Day" }, dayOnly(d.day)), cell("Proofs", group(d.proofs)), cell("psi a proof", amount(d.each)), cell("Accounts paid", String(d.accounts)))),
        ),
    );
    const pokes = h(
        "table",
        { class: "rtable" },
        h("caption", {}, "Last pokes"),
        heads(["When", "After", "Paid", "From reserves", "Newly issued"]),
        h(
            "tbody",
            {},
            b.pokes.slice(0, 6).map((k) => h("tr", {}, h("th", { scope: "row", "data-label": "When" }, stamp(k.at)), cell("After", until(k.seconds)), cell("Paid", amount(k.total)), cell("From reserves", amount(k.fromReserves)), cell("Newly issued", amount(k.minted)))),
        ),
    );

    // Moon by moon: what went out, what the auctions took in, and what had to be issued.
    const moons = b.moons.filter((x) => x.budget > 0 || x.proceeds > 0);
    const issued = (x) => x.minted + x.mintedRedeem + x.matched;
    const issuedBox = h("div", {});
    undo.push(
        columnChart(issuedBox, {
            label: "psi newly issued in each moon",
            yFormat: axisAmount,
            columns: moons.map((x, i) => ({
                value: issued(x),
                tick: i % 6 === 0 || i === moons.length - 1 ? monthYear.format(new Date(x.closes * 1000)) : "",
                heading: `Moon ${x.moon}${x.open ? ", so far" : ""}`,
                rows: [
                    { name: "newly issued", value: whole(issued(x)) },
                    { name: "the budget paid", value: whole(x.budget) },
                    { name: "bonds redeemed", value: whole(x.redeemed) },
                    { name: "the auctions took in", value: x.open ? "not closed" : whole(x.proceeds) },
                    { name: "issued beside btc, into the market", value: whole(x.matched) },
                ],
            })),
        }),
    );
    const newest = [...moons].reverse();
    const moonTable = h(
        "table",
        { class: "rtable" },
        heads(["Moon", "Budget paid", "Bonds redeemed", "Auctions took in", "Into the market", "Newly issued"]),
        h(
            "tbody",
            {},
            (ui.allMoons ? newest : newest.slice(0, 8)).map((x) =>
                h(
                    "tr",
                    {},
                    h("th", { scope: "row", "data-label": "Moon" }, `Moon ${x.moon}`, h("span", { class: "sub" }, x.open ? "so far" : date(x.closes))),
                    cell("Budget paid", whole(x.budget)),
                    cell("Bonds redeemed", whole(x.redeemed)),
                    cell("Auctions took in", x.open ? h("span", { class: "muted" }, "not closed") : whole(x.proceeds)),
                    cell("Into the market", whole(x.matched)),
                    cell("Newly issued", whole(issued(x))),
                ),
            ),
        ),
    );
    return [
        head("h1", "Budget", "What psi pays out each day. It is paid out of the reserves first and, where they do not cover it, in newly issued psi.", "budget"),
        h("div", { class: "tiles" }, tile("A day", `${whole(b.rate)} psi`), tile("Paid so far", `${whole(b.paid)} psi`, `since ${date(b.since)}`), tile("From reserves", `${whole(b.fromReserves)} psi`, share(b.fromReserves, b.paid)), tile("Newly issued", `${whole(b.minted)} psi`, share(b.minted, b.paid))),
        head("h2", "The lines", "A line pays one address so much a day. An address is written {who holds it, for whom, on what terms}.", "budget"),
        lines,
        h("p", { class: "poke" }, h("span", { id: "poke-words" }, pokeWords(b)), info("A poke pays every line what has built up since the poke before. The producers' contract pokes when it claims its psi; nobody else has to be asked.", "budget")),
        h("h2", {}, "Who was paid"),
        receipts,
        minersTable,
        pokes,
        head("h2", "Issued for btc", "70,000 psi a day is sold for btc. Each day's btc goes into the psi/btc market on the exchange, with as much newly issued psi beside it as leaves the price unchanged. psi keeps the market's shares.", "market", { id: "for-btc" }),
        h(
            "dl",
            { class: "facts", id: "btc-totals" },
            h("dt", {}, "btc taken in"),
            h("dd", {}, `${paid("btc", mk.put.btc)} btc`),
            h("dt", {}, "psi sold for it"),
            h("dd", {}, `${whole(line("btcpool").paid)} psi`),
            h("dt", {}, "New psi beside it"),
            h("dd", {}, `${whole(mk.put.psi)} psi${p.last ? ` · yesterday ${whole(p.last.matched)}` : ""}`),
        ),
        head("h2", "Newly issued, moon by moon", "One column a moon: what the budget and the redeemed bonds took beyond the reserves, and the psi issued beside the btc that went into the market.", "reserves"),
        h("div", { class: "card" }, issuedBox),
        moonTable,
        newest.length > 8 && more(ui.allMoons, newest.length, "moons", () => (ui.allMoons = !ui.allMoons)),
    ];
};

// ------------------------------------------------------------------ Terms
const terms = () => {
    const t = data.terms();
    const u = data.user();
    const s = data.supply();
    const part = (key) => s.parts.find((p) => p.key === key).value;
    const right = (r) => h("li", { class: r.held ? "held" : "given-up" }, h("span", { class: "mark" }, r.held ? "Held" : "Given up"), h("span", {}, r.words));
    const choice = !u.account
        ? h("div", { class: "choice" }, h("p", {}, "Sign in to accept psi."))
        : u.accepted
        ? h("div", { class: "choice done" }, h("p", {}, h("span", { class: "status good" }, h("span", { class: "tick-mark", "aria-hidden": "true" }, "✓"), " Accepted"), " ", account(u.account), " has accepted psi."))
        : h("div", { class: "choice" }, h("p", {}, "Accepting agrees to the terms above and opens a balance."), h("button", { class: "primary big", onclick: () => act(data.accept()) }, "Accept psi as ", account(u.account)));
    return [
        h("h1", {}, "psi: the terms"),
        h("p", { class: "notice" }, "About PSI is the issuer's own summary; the rest is proposed text, written for this mock. The terms on a chain today: ", h("a", { href: "/token/psi/terms", target: "_top" }, "/token/psi/terms"), "."),
        h("dl", { class: "facts" }, h("dt", {}, "Token"), h("dd", {}, h("span", { class: "token" }, t.token.name), ` (number ${t.token.number})`), h("dt", {}, "Issuer"), h("dd", {}, account(t.token.issuer)), h("dt", {}, "Decimal places"), h("dd", {}, String(t.token.precision))),
        h("h2", { id: "about" }, "About PSI"),
        h(
            "div",
            { class: "prose" },
            ABOUT.map((text) => h("p", {}, text)),
        ),
        h("h2", {}, "What the issuer can do"),
        h("ul", { class: "rights" }, t.rights.map(right)),
        head("h2", "Supply", "Where every psi is, and what new psi is issued for.", "supply"),
        h(
            "dl",
            { class: "facts" },
            h("dt", {}, "Ever issued"),
            h("dd", {}, `${whole(s.issued)} psi: ${whole(s.boot)} at the boot, ${whole(s.since)} since`),
            h("dt", {}, "Retired"),
            h("dd", {}, `${whole(part("retired"))} psi`),
            h("dt", {}, "In existence"),
            h("dd", {}, `${whole(s.existing)} psi. `, h("a", { href: "#supply" }, "Supply")),
            h("dt", {}, "The most that can ever be issued"),
            h("dd", {}, "No limit. ", h("a", { href: "#budget" }, "Budget")),
        ),
        h("h2", {}, "How psi is issued and redeemed"),
        h("div", { class: "prose" }, t.text.map((p) => h("p", {}, p))),
        h("h2", {}, "The bonds"),
        h("div", { class: "prose" }, t.bondText.map((p) => h("p", {}, p))),
        h("h2", {}, "Your choice"),
        choice,
    ];
};

// ------------------------------------------------------------------ How psi works: the write-up the "i"s link to
const block = (b) => (typeof b === "string" ? h("p", {}, b) : b.head ? h("h3", {}, b.head) : b.list ? h("ul", {}, b.list.map((x) => h("li", {}, x))) : b.formula ? h("p", { class: "formula" }, b.formula) : null);
const guide = () => [
    h("h1", {}, "How psi works"),
    h("p", { class: "notice" }, "About PSI is the issuer's own summary. The parts after it are proposed text, written for this mock: the mechanics behind every figure in the app, and the reasons for them."),
    h(
        "nav",
        { class: "guide-nav", "aria-label": "Parts" },
        GUIDE.map((g) => h("a", { href: `#how/${g.id}` }, g.title)),
    ),
    GUIDE.map((g) => h("section", { class: "prose guide", id: `how-${g.id}` }, h("h2", {}, g.title), g.issuer && h("p", { class: "muted small" }, "From the issuer."), g.body.map(block))),
];

// ------------------------------------------------------------------ the frame around the sections
/** A section's picture: drawn over its name in a phone's section bar. */
const TAB_ICON = {
    auctions: "M12 4a8 8 0 1 0 0 16a8 8 0 0 0 0-16zM12 4a4.5 8 0 0 0 0 16",
    bonds: "M4 7h16v10H4zM8 11h8M8 14h5",
    history: "M4 5v14h16M7 15l4-4 3 3 5-6",
    supply: "M11 5a8 8 0 1 0 8 8h-8zM14 3v7h7a7 7 0 0 0-7-7z",
    budget: "M4 6h16v12H4zM4 10h16M8 14h3M15 14h1",
    terms: "M7 3h7l4 4v14H7zM14 3v4h4M10 12h5M10 16h5",
};
const tabIcon = (id) => {
    const NS = "http://www.w3.org/2000/svg";
    const root = document.createElementNS(NS, "svg");
    root.setAttribute("viewBox", "0 0 24 24");
    root.setAttribute("class", "tab-icon");
    root.setAttribute("aria-hidden", "true");
    const path = document.createElementNS(NS, "path");
    path.setAttribute("d", TAB_ICON[id]);
    root.append(path);
    return root;
};

const SECTION = { auctions, bonds, history, supply, budget, terms, how: guide };
const draw = () => {
    undo.forEach((fn) => fn());
    undo = [];
    shown = null;
    const now = section();
    document.getElementById("tabs").replaceChildren(...SECTIONS.map(([id, name]) => h("a", { href: `#${id}`, class: id === now ? "tab on" : "tab", "aria-current": id === now ? "page" : null }, tabIcon(id), h("span", { class: "tab-label" }, name))));
    document.title = `${now === "how" ? "How psi works" : SECTIONS.find(([id]) => id === now)[1]} · psi`;
    const u = data.user();
    document.getElementById("who").replaceChildren(...(u.account ? [account(u.account), u.accepted ? h("span", { class: "muted" }, ` ${amount(u.psi)} psi`) : h("span", { class: "muted" }, " psi not accepted")] : [h("span", { class: "muted" }, "not signed in")]));
    view.replaceChildren(...SECTION[now]().flat(Infinity).filter(Boolean));
    if (ui.paying !== null && now === "auctions") document.getElementById("pay-amount")?.focus({ preventScroll: ui.paying !== "btc" });
};
/** A section starts at its top, wherever the one before was scrolled to; a part of the write-up starts at that part. */
const settle = () => {
    const { id, part } = place();
    const at = id === "how" && part ? document.getElementById(`how-${part}`) : null;
    if (at) at.scrollIntoView();
    else scrollTo(0, 0);
};

const foot = () => {
    const c = data.clock();
    const mock = (words, work) => h("button", { class: "quiet", onclick: () => (work(), foot()) }, words);
    document.getElementById("foot").replaceChildren(
        h("p", { class: "foot-links" }, h("a", { href: "#how" }, "How psi works")),
        h(
            "div",
            { class: "mock-controls" },
            h("span", { class: "muted small" }, c.ahead > 0 ? `Mock controls (clock ${until(c.ahead)} ahead):` : "Mock controls:"),
            mock("The producers claim (poke)", () => act(data.producersClaim())),
            mock("Skip to the end of the day", () => act(data.skipToDayEnd())),
            mock("Skip to the full moon", () => act(data.skipToFullMoon())),
            mock("Put 100,000,000 psi into the reserves", () => (data.addToReserves(100000000 * UNIT), say({ ok: true, words: "The mock put 100,000,000 psi into the reserves." }))),
            h("button", { class: "quiet", onclick: () => location.reload() }, "Start over"),
        ),
    );
};

// Opened at psi's own address: the tab goes to Home, with psi at this same place. Nothing is drawn here then.
if (!onlyInHome()) {
    data.subscribe(draw);
    addEventListener("hashchange", () => ((said.hidden = true), draw(), settle()));
    // Back, or a link from another app: the dock names a place of this page.
    dock.onRoute((path) => {
        const to = new URL(path, location.origin);
        if (to.hash !== location.hash) location.hash = to.hash;
    });
    // Who is signed in is the library's answer: in the dock, the dock's account.
    signedIn.on("change", (name) => data.setAccount(name ?? null));
    signedIn.ready.then((name) => data.setAccount(name ?? null));
    // What the clock moves is redrawn only while the page is shown to the person.
    dock.every(20000, () => {
        const c = data.clock();
        const moon = document.getElementById("countdown");
        if (moon) moon.textContent = until(Math.max(0, c.closes - c.now));
        const btc = document.getElementById("btc-countdown");
        if (btc) btc.textContent = `in ${until(Math.max(0, data.btcPool().closes - c.now))}`;
        if (section() === "budget") tickBudget();
    });
    draw();
    foot();
    if (place().part) settle();
}
