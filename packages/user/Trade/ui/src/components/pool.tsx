// OPENING A MARKET AND FUNDING ITS POOL (the owner, 2026-12-12: "the trade
// app needs the ability for users to create and fund / bootstrap new
// markets"), and adding to or taking out of any market's pool.
//
// A person who has tokens only in their wallet picks the two tokens,
// types the two amounts and presses ONCE: one transaction moves what
// their balance here does not cover from the wallet (the wallet's own
// plugin adds its own transfers, after asking the person where it must),
// deposits it, and opens the market. If any part fails nothing is moved.
// Adding to a pool is funded the same way. Taking out leaves the tokens
// in the balance here: Withdraw moves them to the wallet.
//
// The arithmetic is lib/pool.ts (exact integers). What is ASKED: the
// wallet's tokens when a form opens (`holdings`: the wallet's plugin
// answers, under the person's grant), nothing else.
import { useCallback, useEffect, useRef, useState } from "react";

import type { Trade } from "@/hooks/use-trade";
import { useStorePart } from "@/hooks/use-trade";
import { amountTyped, amountWords, atomsOf, priceWords } from "@/lib/num";
import type { Holdings, TokenInfo } from "@/lib/plugin";
import { SMALLEST_POOL, createProblem, fromWallet, joinBy, joinWithin, leaveBy, leaveGets, leaveProblem, marketsOfPair, poolOf, shareWords } from "@/lib/pool";
import { needsUser, refusalWords } from "@/lib/words";

import { marketName } from "./strip";
import { useCommand } from "./tickets";

/** Where the wallet leads back to after its question about a new market's or a pool's transfers. */
const BACK_NEW = "/?new=back&view=markets";
const backPool = (market: number) => `/?pool=${market}&view=markets`;

const NEW_DRAFT = "trade:new-market-draft";
type NewDraft = { base: number; quote: number; x0: string; y0: string };
const readNew = (): NewDraft | null => {
    try {
        const kept = JSON.parse(sessionStorage.getItem(NEW_DRAFT) ?? "null");
        return kept && typeof kept.x0 === "string" && typeof kept.y0 === "string" ? kept : null;
    } catch {
        return null;
    }
};
const keepNew = (draft: NewDraft | null) => {
    try {
        if (draft) sessionStorage.setItem(NEW_DRAFT, JSON.stringify(draft));
        else sessionStorage.removeItem(NEW_DRAFT);
    } catch {
        // (Where a tab keeps nothing the form is simply empty after the wallet's question.)
    }
};

const POOL_DRAFT = "trade:pool-draft";
type PoolDraft = { market: number; of: "base" | "quote"; text: string; part: number };
/** What was typed in the pool dialog when the wallet asked, if the page was just entered from there (`/?pool=N`). */
const readPool = (): PoolDraft | null => {
    try {
        const market = Number(new URLSearchParams(location.search).get("pool")) || 0;
        const kept = JSON.parse(sessionStorage.getItem(POOL_DRAFT) ?? "null");
        return market && kept && kept.market === market && typeof kept.text === "string" ? kept : null;
    } catch {
        return null;
    }
};
const keepPool = (draft: PoolDraft | null) => {
    try {
        if (draft) sessionStorage.setItem(POOL_DRAFT, JSON.stringify(draft));
        else sessionStorage.removeItem(POOL_DRAFT);
    } catch {
        // (Where a tab keeps nothing the dialog is simply empty after the wallet's question.)
    }
};

/**
 * The tokens in the person's wallet (read when a form opens), and for any token: how it is written, what the
 * person has of it here (the one balance, as far as this build of the exchange lets it be spent as shown) and in
 * the wallet (null: the wallet has not said).
 */
const useHoldings = (trade: Trade, active = true) => {
    const { store, plugin } = trade;
    const [holdings, setHoldings] = useState<Holdings | null>(null);
    const read = useCallback(async () => {
        try {
            const got = await plugin.call("holdings", {});
            for (const row of got.rows) if (!store.tokens.get(row.token)?.known) store.tokens.set(row.token, { id: row.token, precision: row.precision, label: row.label, known: true });
            setHoldings(got);
        } catch {
            setHoldings({ state: "off", rows: [], more: false });
        }
    }, [plugin, store]);
    // (Asked when the form or the dialog that needs it is opened: never at the page's load.)
    useEffect(() => {
        if (trade.user && active) void read();
    }, [trade.user, active, read]);
    const info = (id: number): TokenInfo => store.tokens.get(id) ?? { id, precision: 0, label: id ? `Token ${id}` : "", known: false };
    // (A build that settles orders by itself lets all of the one balance be spent by any action; under an older
    // build what the orders earned is not counted for these steps: the wallet covers the rest.)
    const here = (id: number): bigint => (store.build.collects ? store.usable(id).total : store.usable(id).stored);
    const wallet = (id: number): bigint | null => (holdings?.state === "granted" ? BigInt(holdings.rows.find((r) => r.token === id)?.wallet ?? "0") : null);
    return { holdings, read, info, here, wallet };
};

/** "12 to trade with · 500 in your wallet". */
const holdWords = (here: bigint, wallet: bigint | null, precision: number): string => `${amountWords(`${here}`, precision)} to trade with · ${wallet === null ? "wallet not shown" : `${amountWords(`${wallet}`, precision)} in your wallet`}`;

const TokenField = ({ id, label, value, onChange, unit, disabled }: { id: string; label: string; value: string; onChange: (v: string) => void; unit?: string; disabled?: boolean }) => (
    <label className="trade-field" htmlFor={id}>
        <span>{label}</span>
        <span className="trade-input">
            <input id={id} inputMode="decimal" autoComplete="off" value={value} placeholder="0" disabled={disabled} onChange={(e) => onChange(e.target.value)} />
            {unit && <em>{unit}</em>}
        </span>
    </label>
);

/**
 * NEW MARKET: two tokens of the person's, two amounts, one press. `onCreated`: the new market's number, once its
 * `marketCreated` event has come. `onPool`: "Add to this market" of a market of the pair that exists already.
 */
export const NewMarketForm = ({ trade, onCreated, onPool }: { trade: Trade; onCreated: (market: number, put: string) => void; onPool: (market: number) => void }) => {
    useStorePart(trade.store, (d) => d.funds || d.markets || d.ordersMoved);
    const { store, plugin } = trade;
    const { holdings, read, info, here, wallet } = useHoldings(trade);
    const kept = useRef(new URLSearchParams(location.search).has("new") ? readNew() : null);
    const [base, setBase] = useState(kept.current?.base ?? 0);
    const [quote, setQuote] = useState(kept.current?.quote ?? 0);
    const [x0, setX0] = useState(kept.current?.x0 ?? "");
    const [y0, setY0] = useState(kept.current?.y0 ?? "");
    const [back, setBack] = useState(!!kept.current);
    const [byNumber, setByNumber] = useState("");
    const [, setLearned] = useState(0);
    const { busy, run, said } = useCommand(trade);
    const grant = useCommand(trade);

    // The tokens to choose from: what the wallet holds and what is here to trade with; and one named by its number.
    const ids = [...new Set([...(holdings?.rows.map((r) => r.token) ?? []), ...[...store.balances.keys()].filter((id) => store.usable(id).total > 0n), ...[base, quote].filter(Boolean)])].sort((a, b) => a - b);
    const optionWords = (id: number) => {
        const name = holdings?.rows.find((r) => r.token === id)?.issuer_name ?? "";
        const t = info(id);
        return name && name.toLowerCase() !== t.label.toLowerCase() ? `${t.label} · ${name}` : t.label;
    };
    // (A token the page has not been told of yet, typed by its number: the wallet says how it is written.)
    const learn = useCallback(
        async (id: number) => {
            if (!id || store.tokens.get(id)?.known) return;
            try {
                store.tokens.set(id, await plugin.call("token", { id }));
                setLearned((n) => n + 1);
            } catch {
                // (Shown by its number.)
            }
        },
        [plugin, store],
    );
    useEffect(() => void learn(base), [learn, base]);
    useEffect(() => void learn(quote), [learn, quote]);
    // Until the person chooses: the first two tokens they hold.
    const [b, q] = [base || (ids.find((id) => id !== quote) ?? 0), quote || (ids.find((id) => id !== (base || ids[0])) ?? 0)];
    const [tb, tq] = [info(b), info(q)];
    const rx = x0.trim() ? atomsOf(x0, tb.precision) : null;
    const ry = y0.trim() ? atomsOf(y0, tq.precision) : null;
    const [ax, ay] = [rx && "atoms" in rx ? BigInt(rx.atoms) : 0n, ry && "atoms" in ry ? BigInt(ry.atoms) : 0n];
    const names = { base: tb.label, quote: tq.label };
    const smallest = { base: amountWords(`${SMALLEST_POOL}`, tb.precision), quote: amountWords(`${SMALLEST_POOL}`, tq.precision) };
    const holds = { base: { here: here(b), wallet: wallet(b) }, quote: { here: here(q), wallet: wallet(q) } };
    const typed = (rx && "problem" in rx && rx.problem) || (ry && "problem" in ry && ry.problem) || "";
    const both = !!b && !!q && !!rx && !!ry;
    const problem = typed || (b && q && b === q ? "A market needs two different tokens." : both ? createProblem(b, q, ax, ay, names, smallest, holds) : "");
    const moves = { base: fromWallet(ax, holds.base.here), quote: fromWallet(ay, holds.quote.here) };
    const price = ax > 0n && ay > 0n ? (Number(ay) / Number(ax)) * 10 ** (tb.precision - tq.precision) : 0;
    const existing = marketsOfPair(store.markets.values(), b, q);
    const ready = both && !problem && !!trade.user && !busy && tb.known && tq.known;

    const send = async () => {
        setBack(false);
        keepNew({ base: b, quote: q, x0, y0 });
        const before = Math.max(0, ...store.markets.keys());
        const ok = await run(async () => {
            try {
                return await plugin.call("create", { base: b, quote: q, x0: `${ax}`, y0: `${ay}`, deposit_base: `${moves.base}`, deposit_quote: `${moves.quote}`, back: BACK_NEW });
            } catch (e) {
                // (The wallet's question is no failure: it is passed on as it is.)
                if (needsUser(e)) throw e;
                throw new Error(`The market was not opened and nothing was moved: ${refusalWords(e).replace(/^[A-Z]/, (c) => c.toLowerCase())}`);
            }
        }, "The market is open.");
        if (!ok) return;
        keepNew(null);
        // Its number: the market of this pair that was not there before (its `marketCreated` event brings it).
        const find = () => [...store.markets.values()].find((m) => m.id > before && m.base === b && m.quote === q)?.id ?? 0;
        // (What the person put in, as typed: said over the new market's view. Later additions by others change the share, not this.)
        const put = `${amountWords(`${ax}`, tb.precision)} ${tb.label} and ${amountWords(`${ay}`, tq.precision)} ${tq.label}`;
        const found = find();
        if (found) return onCreated(found, put);
        let frames = 0;
        const off = store.onFlush(() => {
            const id = find();
            if (id || ++frames > 120) {
                off();
                if (id) onCreated(id, put);
            }
        });
    };
    const swap = () => {
        setBase(q);
        setQuote(b);
        setX0(y0);
        setY0(x0);
    };
    const numbered = Number(byNumber);
    return (
        <div className="trade-split" id="new-market">
            <section className="trade-card">
                {holdings?.state === "ask" && (
                    <p className="trade-line" id="new-grant">
                        To choose from the tokens in your wallet, let Trade see your wallet’s balances.{" "}
                        <button type="button" className="trade-link" id="new-grant-button" disabled={grant.busy} onClick={() => void grant.run(() => plugin.call("grant_wallet", {}), "").then(read)}>
                            Show my wallet’s tokens
                        </button>
                    </p>
                )}
                {grant.said}
                {holdings?.state === "granted" && ids.length < 2 && (
                    <p className="trade-line" id="new-few">
                        A market needs two tokens, and you hold {ids.length === 0 ? "none" : "one"}. A token that was sent to you is listed once you have accepted it in your wallet.
                    </p>
                )}
                <div className="trade-two">
                    <label className="trade-field" htmlFor="new-base">
                        <span>Token traded</span>
                        <select id="new-base" value={b} onChange={(e) => setBase(Number(e.target.value))}>
                            {!b && <option value={0}>Choose a token</option>}
                            {ids.map((id) => (
                                <option key={id} value={id}>
                                    {optionWords(id)}
                                </option>
                            ))}
                        </select>
                    </label>
                    <label className="trade-field" htmlFor="new-quote">
                        <span>Priced in</span>
                        <select id="new-quote" value={q} onChange={(e) => setQuote(Number(e.target.value))}>
                            {!q && <option value={0}>Choose a token</option>}
                            {ids.map((id) => (
                                <option key={id} value={id}>
                                    {optionWords(id)}
                                </option>
                            ))}
                        </select>
                    </label>
                </div>
                {b !== 0 && q !== 0 && b !== q && (
                    <p className="trade-line" id="new-orientation">
                        Price is shown in {tq.label} per {tb.label}.{" "}
                        <button type="button" className="trade-link" id="new-swap" onClick={swap}>
                            Swap the two
                        </button>
                    </p>
                )}
                <div className="trade-two">
                    <TokenField id="new-x0" label="You put in" value={x0} onChange={setX0} unit={tb.label} disabled={!b} />
                    <TokenField id="new-y0" label="You put in" value={y0} onChange={setY0} unit={tq.label} disabled={!q} />
                </div>
                {b !== 0 && q !== 0 && b !== q && (
                    <dl className="trade-estimate" id="new-figures" data-deposit-base={`${moves.base}`} data-deposit-quote={`${moves.quote}`}>
                        <div data-row="price">
                            <dt>Starting price</dt>
                            <dd>{price > 0 ? `${priceWords(price)} ${tq.label} per ${tb.label}` : "—"}</dd>
                        </div>
                        <div data-row="smallest">
                            <dt>Smallest pool</dt>
                            <dd>
                                {smallest.base} {tb.label} and {smallest.quote} {tq.label}
                            </dd>
                        </div>
                        <div data-row="have-base">
                            <dt>{tb.label}: you have</dt>
                            <dd>{holdWords(holds.base.here, holds.base.wallet, tb.precision)}</dd>
                        </div>
                        <div data-row="have-quote">
                            <dt>{tq.label}: you have</dt>
                            <dd>{holdWords(holds.quote.here, holds.quote.wallet, tq.precision)}</dd>
                        </div>
                        {both && (
                            <div data-row="moved">
                                <dt>Moved from your wallet in this step</dt>
                                <dd>
                                    {moves.base === 0n && moves.quote === 0n
                                        ? "Nothing: your balance here covers it"
                                        : [moves.base > 0n ? `${amountWords(`${moves.base}`, tb.precision)} ${tb.label}` : "", moves.quote > 0n ? `${amountWords(`${moves.quote}`, tq.precision)} ${tq.label}` : ""].filter(Boolean).join(" and ")}
                                </dd>
                            </div>
                        )}
                        <div data-row="share">
                            <dt>Your share of the pool</dt>
                            <dd>100%</dd>
                        </div>
                    </dl>
                )}
                <p className={problem ? "trade-line trade-warn" : "trade-line"} id="new-line">
                    {problem ||
                        (back
                            ? "Back from your wallet. Press the button again to finish."
                            : !b || !q
                              ? "Choose the two tokens. You need some of both."
                              : "One step: your wallet asks you about the transfers where it must, then the market opens. If any part fails, nothing is moved.")}
                </p>
                <button type="button" id="new-create" className="trade-button" disabled={!ready} onClick={() => void send()}>
                    {busy ? "Opening…" : b && q && b !== q ? `Open the ${tb.label} / ${tq.label} market` : "Open the market"}
                </button>
                {said}
                <details className="trade-more" id="new-other">
                    <summary>A token that is not in the list</summary>
                    <p className="trade-line">Listed are the tokens in your wallet and those you have here. A token that was sent to you and still waits in your wallet is listed once you have accepted it there.</p>
                    <div className="trade-inline">
                        <TokenField id="new-number" label="Its number" value={byNumber} onChange={(v) => setByNumber(v.replace(/\D/g, ""))} />
                        <button type="button" className="trade-link" id="new-number-base" disabled={!(numbered > 0)} onClick={() => setBase(numbered)}>
                            Use as the token traded
                        </button>
                        <button type="button" className="trade-link" id="new-number-quote" disabled={!(numbered > 0)} onClick={() => setQuote(numbered)}>
                            Use as the token it is priced in
                        </button>
                    </div>
                </details>
            </section>
            <div className="trade-stack">
                {existing.map((m) => {
                    const [eb, eq] = [info(m.base), info(m.quote)];
                    const at = Number(m.pool_base) > 0 ? (Number(m.pool_quote) / Number(m.pool_base)) * 10 ** (eb.precision - eq.precision) : 0;
                    return (
                        <section className="trade-card" key={m.id} id="new-existing" data-market={m.id}>
                            <div className="trade-card-head">
                                <h3>
                                    There is a {eb.label} / {eq.label} market already
                                </h3>
                            </div>
                            <p className="trade-line">
                                Market #{m.id} trades this pair at <b>{priceWords(at)}</b> {eq.label} per {eb.label}, with {amountWords(m.pool_base, eb.precision)} {eb.label} and {amountWords(m.pool_quote, eq.precision)} {eq.label} in its pool. Adding to it gives buyers and
                                sellers one deeper market instead of two thin ones.
                            </p>
                            <button type="button" className="trade-button" data-what="add-existing" onClick={() => onPool(m.id)}>
                                Add to this market
                            </button>
                            <p className="trade-line trade-small">You can still open a second market of the same pair with the form.</p>
                        </section>
                    );
                })}
            </div>
        </div>
    );
};

/**
 * THE POOL OF A MARKET: the person's share and what it is worth now; Add to the pool (an amount of ONE token or a
 * part of what they hold; the other token and what is moved from the wallet are worked out) and Take out (an
 * amount of one token or a part of their share).
 */
export const PoolDialog = ({ trade, market, tab, onClose, onFunds }: { trade: Trade; market: number; tab: "add" | "out"; onClose: () => void; onFunds: (token?: number) => void }) => {
    useStorePart(trade.store, (d) => d.funds || d.pool || d.markets || d.ordersMoved);
    const { store, plugin } = trade;
    const ref = useRef<HTMLDialogElement>(null);
    const { holdings, info, here, wallet, read } = useHoldings(trade, market !== 0);
    const grant = useCommand(trade);
    // (What was typed is kept across the visit to the wallet, which asks on a page of its own.)
    const kept = useRef(readPool());
    const [which, setWhich] = useState<"add" | "out">(tab);
    const [of, setOf] = useState<"base" | "quote">(kept.current?.of ?? "base");
    const [text, setText] = useState(kept.current?.text ?? "");
    const [part, setPart] = useState(kept.current?.part ?? 0);
    const [back, setBack] = useState(!!kept.current);
    const { busy, run, said, clear } = useCommand(trade);
    const [taken, setTaken] = useState(false);
    const open = market !== 0;
    useEffect(() => {
        const el = ref.current;
        if (!el) return;
        if (open && !el.open) el.showModal?.();
        if (!open && el.open) el.close();
    }, [open]);
    useEffect(() => {
        setWhich(tab);
        // (Opened on the way back from the wallet: what was typed is there. Opened otherwise: empty.)
        const draft = kept.current && kept.current.market === market ? kept.current : null;
        kept.current = null;
        setText(draft?.text ?? "");
        setPart(draft?.part ?? 0);
        if (draft) setOf(draft.of);
        setBack(!!draft);
        setTaken(false);
        clear();
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [market, tab]);

    const m = store.markets.get(market);
    const body = () => {
        if (!m) return null;
        const p = poolOf(m);
        const [tb, tq] = [info(m.base), info(m.quote)];
        const names = { base: tb.label, quote: tq.label };
        const smallest = { base: amountWords(`${SMALLEST_POOL}`, tb.precision), quote: amountWords(`${SMALLEST_POOL}`, tq.precision) };
        const mine = BigInt(store.shares.get(m.id) ?? "0");
        const worth = leaveGets(p, mine);
        const have = { base: { here: here(m.base), wallet: wallet(m.base) }, quote: { here: here(m.quote), wallet: wallet(m.quote) } };
        const both = (v: { base: bigint; quote: bigint }) => `${amountWords(`${v.base}`, tb.precision)} ${tb.label} and ${amountWords(`${v.quote}`, tq.precision)} ${tq.label}`;
        const read1 = text.trim() ? atomsOf(text, (of === "base" ? tb : tq).precision) : null;
        const typed = read1 && "atoms" in read1 ? BigInt(read1.atoms) : 0n;
        let problem = read1 && "problem" in read1 ? read1.problem : "";

        // ---- adding ----
        const all = { base: have.base.here + (have.base.wallet ?? 0n), quote: have.quote.here + (have.quote.wallet ?? 0n) };
        const adding = part > 0 ? joinWithin(p, { base: (all.base * BigInt(part)) / 100n, quote: (all.quote * BigInt(part)) / 100n }) : joinBy(p, of, typed);
        const moves = { base: fromWallet(adding.base, have.base.here), quote: fromWallet(adding.quote, have.quote.here) };
        if (which === "add" && !problem && (typed > 0n || part > 0)) {
            if (adding.shares === 0n) problem = "That is too little to add to this pool.";
            else
                for (const side of ["base", "quote"] as const) {
                    const w = have[side].wallet;
                    if (w !== null && adding[side] > have[side].here + w) problem = `You do not hold that much ${names[side]}: this needs ${amountWords(`${adding[side]}`, (side === "base" ? tb : tq).precision)} ${names[side]}.`;
                }
        }
        // ---- taking out ----
        const leaving = part > 0 ? { shares: part === 100 ? mine : (mine * BigInt(part)) / 100n, over: false } : leaveBy(p, mine, of, typed);
        const gets = leaveGets(p, leaving.shares);
        if (which === "out" && !problem && (typed > 0n || part > 0)) problem = leaveProblem(p, mine, leaving.shares, leaving.over, names, smallest) || (leaving.shares === 0n ? "That is too little to take out." : "");

        const shares = which === "add" ? adding.shares : leaving.shares;
        const ready = shares > 0n && !problem && !busy && !!trade.user;
        const send = async () => {
            setTaken(false);
            setBack(false);
            if (which === "add") keepPool({ market: m.id, of, text, part });
            const ok =
                which === "add"
                    ? await run(async () => {
                          try {
                              return await plugin.call("join", { market: m.id, shares: `${adding.shares}`, deposit_base: `${moves.base}`, deposit_quote: `${moves.quote}`, back: backPool(m.id) });
                          } catch (e) {
                              if (needsUser(e)) throw e;
                              throw new Error(`Nothing was added and nothing was moved: ${refusalWords(e).replace(/^[A-Z]/, (c) => c.toLowerCase())}`);
                          }
                      }, `Added to the pool: ${both(adding)}.`)
                    : await run(() => plugin.call("leave", { market: m.id, shares: `${leaving.shares}` }), `Taken out of the pool: ${both(gets)}. It is in your trade balance; Withdraw moves it to your wallet.`);
            if (!ok) return;
            keepPool(null);
            setText("");
            setPart(0);
            setTaken(which === "out");
            void read();
        };
        // (The field that is worked out shows what the typed one comes to.)
        const shown = which === "add" ? adding : { ...gets, shares: leaving.shares };
        const field = (side: "base" | "quote") => (part > 0 || of !== side ? (shares > 0n ? amountTyped(`${shown[side]}`, (side === "base" ? tb : tq).precision) : "") : text);
        const type = (side: "base" | "quote") => (v: string) => {
            setPart(0);
            setOf(side);
            setText(v);
            clear();
        };
        const after = which === "add" ? { mine: mine + adding.shares, all: p.t + adding.shares } : { mine: mine - leaving.shares, all: p.t - leaving.shares };
        return (
            <>
                <div className="trade-dialog-head">
                    <h2>The pool of {marketName(store, m.id)}</h2>
                    <button type="button" className="trade-close" id="pool-close" aria-label="Close" onClick={onClose}>
                        ×
                    </button>
                </div>
                <p className="trade-line" id="pool-mine" data-share={shareWords(mine, p.t)}>
                    {mine > 0n ? (
                        <>
                            Your share: <b>{shareWords(mine, p.t)}</b> of the pool, worth {both(worth)} now, fees earned included.
                        </>
                    ) : (
                        "You have no share of this pool yet. Put in both tokens and earn the 0.1% fee of every trade."
                    )}{" "}
                    In the pool: {both({ base: p.x, quote: p.y })}.
                </p>
                <div className="trade-tabs trade-tabs-small" role="tablist">
                    <button type="button" role="tab" id="pool-tab-add" aria-selected={which === "add"} className={which === "add" ? "on" : ""} onClick={() => (setWhich("add"), setText(""), setPart(0), clear())}>
                        Add to the pool
                    </button>
                    <button type="button" role="tab" id="pool-tab-out" aria-selected={which === "out"} className={which === "out" ? "on" : ""} disabled={mine === 0n} onClick={() => (setWhich("out"), setText(""), setPart(0), clear())}>
                        Take out of the pool
                    </button>
                </div>
                <div className="trade-two">
                    <TokenField id="pool-base" label={which === "add" ? "Add" : "Take out"} value={field("base")} onChange={type("base")} unit={tb.label} />
                    <TokenField id="pool-quote" label={`and, at the pool’s price`} value={field("quote")} onChange={type("quote")} unit={tq.label} />
                </div>
                <span className="trade-pills trade-parts" role="group" aria-label={which === "add" ? "Part of what you hold" : "Part of your share"} id="pool-parts">
                    {[25, 50, 75, 100].map((n) => (
                        <button key={n} type="button" className={`trade-pill${part === n ? " on" : ""}`} data-part={n} onClick={() => (setPart(n), setText(""), clear())}>
                            {n}%
                        </button>
                    ))}
                </span>
                <p className="trade-line trade-small">
                    {which === "add"
                        ? `Type an amount of one token, or a part of what you hold; the other follows from the pool’s price. You hold ${holdWords(have.base.here, have.base.wallet, tb.precision)} of ${tb.label}; ${holdWords(have.quote.here, have.quote.wallet, tq.precision)} of ${tq.label}.`
                        : `Type an amount of one token, or a part of your share; you get both tokens at the pool’s price.`}
                </p>
                {which === "add" && holdings?.state === "ask" && (
                    <p className="trade-line trade-small" id="pool-grant">
                        Your wallet’s balances are not shown to Trade yet.{" "}
                        <button type="button" className="trade-link" id="pool-grant-button" disabled={grant.busy} onClick={() => void grant.run(() => plugin.call("grant_wallet", {}), "").then(read)}>
                            Show my wallet’s tokens
                        </button>
                    </p>
                )}
                {which === "add" && grant.said}
                {shares > 0n && !problem && (
                    <dl className="trade-estimate" id="pool-figures" data-shares={`${shares}`} data-base={`${shown.base}`} data-quote={`${shown.quote}`} data-deposit-base={which === "add" ? `${moves.base}` : "0"} data-deposit-quote={which === "add" ? `${moves.quote}` : "0"}>
                        <div data-row="amounts">
                            <dt>{which === "add" ? "You put in" : "You get"}</dt>
                            <dd>{both(shown)}</dd>
                        </div>
                        {which === "add" && (
                            <div data-row="moved">
                                <dt>Moved from your wallet in this step</dt>
                                <dd>
                                    {moves.base === 0n && moves.quote === 0n
                                        ? "Nothing: your balance here covers it"
                                        : [moves.base > 0n ? `${amountWords(`${moves.base}`, tb.precision)} ${tb.label}` : "", moves.quote > 0n ? `${amountWords(`${moves.quote}`, tq.precision)} ${tq.label}` : ""].filter(Boolean).join(" and ")}
                                </dd>
                            </div>
                        )}
                        <div data-row="after">
                            <dt>Your share after</dt>
                            <dd>{shareWords(after.mine, after.all)} of the pool</dd>
                        </div>
                    </dl>
                )}
                {problem && (
                    <p className="trade-line trade-warn" id="pool-problem">
                        {problem}
                    </p>
                )}
                {back && !problem && (
                    <p className="trade-line" id="pool-back">
                        Back from your wallet. Press the button again to finish.
                    </p>
                )}
                <button type="button" id="pool-send" className={`trade-button${which === "out" ? " trade-button-quiet" : ""}`} disabled={!ready} onClick={() => void send()}>
                    {busy ? "Sending…" : which === "add" ? "Add to the pool" : "Take out of the pool"}
                </button>
                {said}
                {which === "out" && (
                    <p className="trade-line trade-small" id="pool-where">
                        What you take out arrives in your trade balance. Withdraw moves it to your wallet.{" "}
                        {taken && (
                            <button type="button" className="trade-link" id="pool-withdraw" onClick={() => onFunds(m.base)}>
                                Withdraw
                            </button>
                        )}
                    </p>
                )}
            </>
        );
    };
    return (
        <dialog ref={ref} className="trade-dialog" id="pool-dialog" aria-label="The pool" onClose={onClose} onClick={(e) => e.target === ref.current && onClose()}>
            {open && body()}
        </dialog>
    );
};
