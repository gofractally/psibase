// THE LANDING PAGE: what the exchange opens at, for everyone, signed in or not. In order: what it promises and ONE
// way into trading; the top markets; who it is for; what is different; the doors into the docs; questions; and the
// limits, said as plainly as the promises, with what is on this network (from the page's own `features`). Loaded
// when the root is opened: nothing of it is in a market's page. Every claim is marked (`C`) and has its source in
// docs/sources.ts.
import { hooks } from "#hooks";
import type { ReactNode } from "react";

import { Coming, type Go, TopMarkets } from "../components/markets";
import { Link, Unlisted } from "../components/top";
import { DOCS, type DocName } from "../docs/contents";
import { C, Defs, DocLink, PARTS, type Part, here } from "../docs/kit";
import { Review } from "../docs/review";
import { timesText } from "../docs/say";
import { useArrive } from "../lib/arrive";
import { TESTED } from "../lib/example";
import { type Favs, home, rowsOf, top } from "../lib/markets";
import { useLive, useNarrow } from "../lib/use";
import { type Front, usePage } from "../view";
import "./landing.css";

const PROMISES: [string, string, string][] = [
    ["spot-withdraw", "Your balance stays yours", "It is an account in your name. You withdraw it yourself, and the exchange is not asked."],
    ["pool-book", "A pool and a book, one fill", "Each part of your order is filled by the pool or by the orders resting in the book, whichever has the better price at that moment."],
    ["pro-rata", "No race for the front", "Orders at one price are filled in proportion to their size. Being first at a price buys nothing."],
    ["maker-free", "A resting order pays no fee", "The taker pays the market's fee, and all of it goes to the pool."],
];

/** A point: the claim's key, what it says, and the part of the exchange it is about where that is not everywhere. */
type Point = [key: string, says: string, part?: Part];
const WHO: { id: string; title: string; who: string; part?: Part; points: Point[] }[] = [
    {
        id: "traders", title: "Traders", who: "You buy and sell.",
        points: [
            ["worst-price", "Never worse than your price. A market order states a worst price: it fills what fits inside it, and the rest is not traded."],
            ["all-or-nothing", "Or all of it, or nothing. An order told All or nothing trades whole inside its worst price, or not at all."],
            ["spot-not-collateral", "Your spot balance is never collateral. No forced sale, charge or interest can take from it."],
        ],
    },
    {
        id: "makers", title: "Market makers", who: "You enter the pool, or rest orders in the book.",
        points: [
            ["fee-to-pool", "The pool earns the fee of every trade in its market, also of the trades that resting orders filled."],
            ["enter-one", "Enter with one token. What is needed of the other is converted for you in the same step."],
            ["shares-token", "Pool shares are a token on your balance: you can withdraw them, send them, and trade them where there is a market in them."],
            ["cancel-free", "A resting order can be cancelled at any time, at no charge."],
        ],
    },
    {
        id: "lenders", title: "Lenders", who: "You want your funds to earn while they wait.",
        points: [
            ["interest-to-pool", "The lender is the pool. The interest borrowers pay raises what every pool share is worth, on top of the fees.", "margin"],
            ["lend-order", "By the exchange's rules a resting order can lend as well, by your choice, order by order.", "lending"],
        ],
    },
    {
        id: "borrowers", title: "Borrowers", who: "You trade on margin.", part: "margin",
        points: [
            ["no-picker", "No leverage to pick. Buy or sell more than your margin account holds, and it borrows the difference."],
            ["sale-part", "A forced sale sells a part: what brings the account back to safety, not the position."],
            ["sale-average", "The last trade does not bring it about. The average price over a short time does."],
            ["loss-stops", "Your loss stops at the margin account. Your spot balance is out of its reach."],
        ],
    },
    {
        id: "creators", title: "Market creators", who: "You bring a token to trade.",
        points: [
            ["create", "No listing desk. Anyone makes a market: two tokens, a fee, and the first reserves of the pool."],
            ["fee-set", "You set the market's fee when you make it."],
            ["names", "You give the two tokens their short names in your market."],
            ["first-shares", "The first pool shares are yours."],
        ],
    },
];

const DIFFERENT: { with: string; there: string; here: Point[] }[] = [
    {
        with: "An order-book exchange",
        there: "Orders at a price fill first come, first served, so speed wins. Your balance is a figure in the exchange's own books.",
        here: [["pro-rata", "Orders at a price are filled in proportion to their size."], ["pool-book", "A pool trades at every price between the book's prices."], ["spot-own", "Your balance is an account of its own, in your name."]],
    },
    {
        with: "A pool exchange",
        there: "The pool is the only liquidity, and it earns only on the trades it fills itself. Limit orders are missing or added on.",
        here: [["one-market", "The pool and the book are one market: one order walks both."], ["fee-to-pool", "The pool earns the fee of every trade, also of those the book filled."]],
    },
    {
        with: "A margin venue",
        there: "You pick a leverage. A liquidation often sells the whole position, and often at a discount to whoever takes it.",
        here: [["no-picker", "No leverage setting: an order that needs a loan takes it."], ["sale-part", "A forced sale is a part of the position."], ["sale-market", "What is sold is sold in the market as an order at the market is, and what it brings pays back the loan."]],
    },
];

const ASKED: { id: string; q: string; a: ReactNode }[] = [
    { id: "take", q: "Can the exchange take my money?", a: <><C k="fp-keeper">The token service lets the exchange, as keeper of your spot account, take from it; its code takes only what an order of yours spends. That is the exchange&rsquo;s own code, not a rule of the token service.</C> <DocLink to="money" part="fine">The fine print</DocLink></> },
    { id: "stops", q: "What if the exchange stops working?", a: <><C k="stop-spot">Your spot balance can still leave: you withdraw it with a transfer of your own, which does not ask the exchange.</C> <C k="stop-held">What stands in an open order, waits to be collected, is in the pool or in a margin account stays where it is until the exchange works again.</C></> },
    { id: "part", q: "Why was my order filled only in part?", a: <><C k="worst-price">A market order fills what fits inside your worst price; the rest is not traded and is not paid for.</C> <C k="steps-limit">One order also crosses only a set number of the book&rsquo;s prices, and what is left after them is not traded either.</C> <C k="band">Where margin is on, the pool stops selling or buying once its price is a set distance from its average price; what it leaves is not traded, and it trades on as the average follows.</C> <DocLink to="pool" /></> },
    { id: "collect", q: "Why do I have to collect what my order sold for?", a: <C k="proceeds">A fill is shared among all the orders at a price at once, so it is not paid to each of them at that moment. It waits in the market&rsquo;s account, and Collect brings yours to your spot balance.</C> },
    { id: "expiry", q: "Can an order expire at a time I choose?", a: <C k="expiry-page">Yes, and your own page keeps the time, not the exchange: the order is cancelled at that time while the exchange is open on one of your devices. With it open on none, the order rests on.</C> },
    { id: "called", q: "When is a margin account sold from?", a: <><C k="sale-average">When the average price over a short time, not the last trade, says that what the account holds no longer safely pays back what it owes.</C> <C k="sale-part">Then a part is sold, enough to bring it back to safety.</C> <DocLink to="margin" /></> },
    { id: "cost", q: "What does borrowing cost?", a: <><C k="interest-rate">Interest, at the market&rsquo;s rate, written as an APR: a rate a year. The rate is not fixed when you borrow: it moves, and you pay it for as long as you owe.</C> <DocLink to="interest" /></> },
    { id: "who", q: "Who runs the exchange?", a: <C k="no-operator">Nobody matches the orders by hand or by a private engine: the rules on these pages are the code of a service on the network, and every market follows the same ones.</C> },
];

const REFUSED: Point[] = [
    ["ref-small", "An order smaller than the market's smallest order."],
    ["ref-cross", "A Post only order that would trade at once."],
    ["all-or-nothing", "An All or nothing order that cannot trade whole inside its worst price: nothing of it trades."],
    ["ref-funds", "Anything that costs more than you have where it is paid from."],
    ["ref-margin", `A loan that would leave your margin account under a margin level of ${timesText(TESTED.open)}, and taking funds out of it under that.`],
    ["ref-token", "A market of a token whose issuer can still take it back, freeze it or cancel it."],
    ["ref-lent", "Where the pool lends: a trade or a leaving of the pool that the pool cannot pay out while its funds are lent.", "margin"],
];

/** A small drawing for a door: what the page behind it is about, in a few shapes. */
function Art({ name }: { name: DocName }) {
    const art: Record<DocName, ReactNode> = {
        money: <><rect className="a-you" x="6" y="6" width="60" height="10" rx="3" /><rect className="a-held" x="16" y="20" width="50" height="10" rx="3" /><rect className="a-pool" x="16" y="34" width="50" height="10" rx="3" /><path className="a-line" d="M10 16v23h6M10 25h6" /></>,
        moves: <><rect className="a-you" x="4" y="16" width="22" height="18" rx="4" /><rect className="a-pool" x="46" y="16" width="22" height="18" rx="4" /><path className="a-line" d="M28 21h14m-4-4 4 4-4 4M44 29H30m4-4-4 4 4 4" /></>,
        pool: <><path className="a-curve" d="M6 8c4 20 22 32 60 34" /><rect className="a-held" x="16" y="30" width="8" height="12" rx="2" /><rect className="a-held" x="32" y="22" width="8" height="20" rx="2" /><rect className="a-held" x="48" y="34" width="8" height="8" rx="2" /></>,
        margin: <><rect className="a-you" x="6" y="12" width="38" height="12" rx="3" /><rect className="a-owed" x="6" y="28" width="30" height="12" rx="3" /><path className="a-line" d="M52 6v38" /><path className="a-line" d="M48 10h8M48 40h8" /></>,
        interest: <path className="a-curve" d="M6 40h10v-4h10v-6h10v-8h10v-10h10v-6h10" />,
        lending: <><rect className="a-you" x="6" y="18" width="34" height="14" rx="4" /><path className="a-line" d="M44 25h18m-5-5 5 5-5 5" /><circle className="a-owed" cx="54" cy="12" r="5" /></>,
        shares: <><rect className="a-pool" x="6" y="8" width="60" height="14" rx="4" /><rect className="a-pool" x="6" y="28" width="16" height="14" rx="4" /><rect className="a-held" x="26" y="28" width="16" height="14" rx="4" /><rect className="a-held" x="46" y="28" width="20" height="14" rx="4" /></>,
        fees: <><rect className="a-held" x="4" y="16" width="20" height="18" rx="4" /><rect className="a-pool" x="48" y="16" width="20" height="18" rx="4" /><path className="a-line" d="M26 25h18m-5-5 5 5-5 5" /><circle className="a-you" cx="35" cy="12" r="4" /></>,
        stops: <><path className="a-curve" d="M6 12 18 18 28 14 40 26 52 22 66 38" /><path className="a-line" d="M6 30h60" /></>,
        issuer: <><rect className="a-held" x="20" y="22" width="32" height="20" rx="4" /><path className="a-curve" d="M28 22v-6a8 8 0 0 1 16 0v6" /></>,
        shown: <><path className="a-curve" d="M6 25c10-14 50-14 60 0-10 14-50 14-60 0Z" /><circle className="a-you" cx="36" cy="25" r="7" /></>,
    };
    return <svg className="art" viewBox="0 0 72 50" aria-hidden="true">{art[name]}</svg>;
}

/** WHAT IS ON THIS NETWORK: the one status box, drawn from the page's own flags (docs/kit.tsx `here`). */
export function Status() {
    const { features } = usePage();
    return (
        <section className="panel" id="status" aria-labelledby="status-h">
            <h3 id="status-h">What is on this network</h3>
            <ul>
                {PARTS.map((p) => {
                    const on = here(features, p.part);
                    return (
                        <li key={p.part} data-part={p.part} data-here={on ? "yes" : "no"}>
                            <svg viewBox="0 0 16 16" aria-hidden="true">{on ? <path d="M3 8.5l3.2 3.2L13 5" /> : <path d="M4 8h8" />}</svg>
                            <span><b>{p.name}</b> {p.what}</span>
                            <em>{on ? (p.part === "margin" ? "On this network, in the markets that have it open" : "On this network") : "Not on this network"}</em>
                        </li>
                    );
                })}
            </ul>
            <p>This box is drawn from what the exchange&rsquo;s page can do on the network it is opened on, when it is opened. Nothing in it is written by hand.</p>
        </section>
    ); // prettier-ignore
}

/** Beside what is said of a part of the exchange that is not on this network: the way to the status box. Nothing where it is. */
function Off({ part }: { part: Part }) {
    const { features } = usePage();
    return here(features, part) ? null : <Link className="off" data-off={part} to={{ at: "landing", part: "status" }}>Not on this network</Link>;
}
const Points = ({ points }: { points: Point[] }) => <ul>{points.map(([k, says, part]) => <li key={k}><C k={k}>{says}</C>{part && <> <Off part={part} /></>}</li>)}</ul>; // prettier-ignore

export default function Landing({ part, moves, favs, go, front }: { part: string | null; moves: number; favs: Favs; go: Go; front: Front }) {
    const page = usePage(), { markets } = page; // prettier-ignore
    useArrive(moves, "landing", part);
    // (A LIST THAT COULD NOT BE READ is said on the first screen, with its Refresh: on a narrow window that is the pitch.)
    const narrow = useNarrow(), unreadHere = front === "unread" && narrow; // prettier-ignore
    // THE ONE WAY INTO TRADING: the market traded the most (where nothing says which, the first one made).
    const stats = useLive("stats", home.market_stats ? () => home.market_stats!(100, null) : null);
    const first = top(rowsOf(markets, stats), false)[0]?.market.id;
    return (
        <div id="landing">
            <Defs />
            <section className="panel" id="pitch" aria-labelledby="pitch-h">
                <h1 id="pitch-h">An exchange that does not pool your funds</h1>
                <p className="lead">
                    <C k="spot-own">Your balance is an account of its own, in your name, that you can empty without asking anyone.</C>{" "}
                    <C k="fp-three">Only what you put to work, in an order, in the pool or on margin, is in the exchange&rsquo;s hands, until that work is done.</C>
                </p>
                <ul className="promises">
                    {PROMISES.map(([k, title, says]) => <li key={k}><b>{title}</b><C k={k}>{says}</C></li>)}
                </ul>
                <div className="acts">
                    {/* THE FIRST SCREEN'S ONE BUTTON, by what the page knows (`front`, app.tsx). Markets: into trading. Not known
                        yet: the way into trading stands in its place and cannot be pressed, so nothing moves when it can. A
                        network whose list was answered and is empty: its first market. Nobody signed in: the sign-in round,
                        which comes back here. The list could not be read: none; the markets' place says so, with Refresh,
                        and on a narrow window, where that place is under the first screen, it is said here instead. */}
                    {front === "trade" && first !== undefined ? <Link id="trade" className="primary" to={{ at: "market", market: first, side: null }}>Start trading</Link>
                        : front === "coming" ? <a id="trade" className="primary" role="link" aria-disabled="true" aria-busy="true">Start trading</a>
                        : front === "empty" ? <button id="firstmarket" className="primary" onClick={() => page.open({ kind: "new" })}>New market</button>
                        : front === "nobody" ? <button id="signin" className="primary" onClick={() => hooks.sign_in()}>Sign in</button>
                        : unreadHere && <Unlisted />}
                    <Link className="quiet" to={{ at: "landing", part: "how" }}>How it works</Link>
                    <Link className="quiet" to={{ at: "landing", part: "limits" }}>Limits and fine print</Link>
                </div>
            </section>

            {/* THE MARKETS: not drawn at all for a visitor (nothing of a market is, with nobody signed in). Otherwise their
                place is kept from the first picture: outlines until it is known, then the cards, or that the network has
                none yet (the one thing to do about it is the button above), or that the list could not be read. */}
            {front !== "nobody" && !unreadHere && (
                <section id="markets" className="mkts" aria-labelledby="markets-h">
                    <div className="shead">
                        <h2 id="markets-h">Top markets</h2>
                        {front === "trade" && <Link to={{ at: "markets" }} className="more">All markets</Link>}
                    </div>
                    {front === "coming" ? <Coming /> : front === "unread" ? <Unlisted /> : front === "trade" ? (
                        <TopMarkets favs={favs} go={go} />
                    ) : (
                        <div className="panel" id="nomarkets">
                            <div className="empty">
                                <svg viewBox="0 0 48 48" fill="none" stroke="currentColor" strokeWidth="2"><path d="M8 38h32M12 30l8-9 7 6 9-13" /></svg>
                                No markets
                            </div>
                        </div>
                    )}
                </section>
            )}

            <section id="who" aria-labelledby="who-h">
                <div className="shead"><h2 id="who-h">Who it is for</h2></div>
                <div className="cards5">
                    {WHO.map((w) => (
                        <article className="panel aud" key={w.id} data-for={w.id}>
                            <h3>{w.title}{w.part && <> <Off part={w.part} /></>}</h3>
                            <p className="who">{w.who}</p>
                            <Points points={w.points} />
                        </article>
                    ))}
                </div>
            </section>

            <section id="different" aria-labelledby="different-h">
                <div className="shead"><h2 id="different-h">What is different</h2></div>
                <div className="panel diff">
                    {DIFFERENT.map((d) => (
                        <div className="row" key={d.with}>
                            <h3>{d.with}</h3>
                            <div><small>There, usually</small><p><C k="usual">{d.there}</C></p></div>
                            <div><small>Here</small><Points points={d.here} /></div>
                        </div>
                    ))}
                </div>
            </section>

            <section id="how" aria-labelledby="how-h">
                <div className="shead">
                    <h2 id="how-h">How it works</h2>
                    <Link to={{ at: "docs", doc: null, part: null }} className="more">All pages</Link>
                </div>
                <div className="doors">
                    {DOCS.map((d) => (
                        <Link key={d.name} to={{ at: "docs", doc: d.name, part: null }} className="panel door" data-door={d.name}>
                            <Art name={d.name} />
                            <b>{d.title}</b>
                            <span>{d.line}</span>
                        </Link>
                    ))}
                </div>
            </section>

            <section id="questions" aria-labelledby="questions-h">
                <div className="shead"><h2 id="questions-h">Questions</h2></div>
                <div className="panel faq">
                    {ASKED.map((x) => <details key={x.id} data-q={x.id}><summary>{x.q}</summary><p>{x.a}</p></details>)}
                </div>
            </section>

            <section id="limits" aria-labelledby="limits-h">
                <div className="shead"><h2 id="limits-h">Limits and fine print</h2></div>
                <div className="limits">
                    <article className="panel">
                        <h3>In the exchange&rsquo;s hands while it lasts</h3>
                        <ul>
                            <li><C k="order-backing">What backs an open order, until the order is filled or you cancel it.</C></li>
                            <li><C k="proceeds">What an order sold for, until you collect it.</C></li>
                            <li><C k="margin-own">Everything in a margin account, also the part no loan needs: it leaves only through the exchange.</C></li>
                            <li><C k="pool-pooled">The pool&rsquo;s reserve. Your pool shares are yours; turning them back into the two tokens is done by the exchange.</C></li>
                        </ul>
                        <h3>What a trade can cost beside the fee</h3>
                        <ul>
                            <li><C k="pool-price-moves">The pool&rsquo;s price moves against you as you trade with it: the larger the order, the worse its average price. Your worst price bounds it.</C></li>
                            <li><C k="surcharge">Where margin is on, the pool charges a surcharge over the fee for its part of a trade that takes its price away from its average price, and for a trade back just after a forced sale. The form shows it before you send.</C> <Off part="margin" /></li>
                            <li><C k="sale-charge">A forced sale pays the fee and a small charge on top, both to the pool.</C> <Off part="margin" /></li>
                        </ul>
                    </article>
                    <article className="panel">
                        <h3>What can be refused</h3>
                        <Points points={REFUSED} />
                        <p className="after"><C k="ref-nothing">A refused order changes nothing and takes nothing.</C></p>
                    </article>
                    <Status />
                </div>
            </section>
            <Review at="landing" />
        </div>
    ); // prettier-ignore
}
