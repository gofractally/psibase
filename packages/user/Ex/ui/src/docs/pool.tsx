// THE POOL AND THE ORDER BOOK: who fills an order and at what price, the prices orders rest at, a market order and a
// limit order. Every figure is lib/example.ts's.
import type { ReactNode } from "react";

import { BOOK, FEE_PPM, POOL, TURN, btc, nextBit, price, priceOf } from "../lib/example";
import { Arrow, C, DocLink, Fig, Fine, Next, Node, Plot, Say } from "./kit";
import { btcText, priceText, rateText, stepText, usdText } from "./say";

const [FIRST, ORDERS] = TURN.parts;
/** How much is bought when the turn passes to the resting orders, and when it passes back to the pool. */
const TO_ORDERS = FIRST.base, TO_POOL = FIRST.base + ORDERS.base; // prettier-ignore
/** The resting orders' price, as it is written. */
const ASKED = stepText(priceOf(TURN.rests.at));
/** The amounts bought at which the chart is read: every twentieth of the order, and the two at which the turn passes. */
const STOPS = [...new Set([...Array.from({ length: 21 }, (_, i) => (TURN.want * BigInt(i)) / 20n), TO_ORDERS, TO_POOL])].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
const WHO = { pool: "the pool", orders: "resting orders" };

/** What the chart's slider says after `bought` of the order. */
function said(bought: bigint): ReactNode {
    const next = nextBit(bought);
    if (bought === 0n) return <><b>Before the order.</b> The pool&rsquo;s price is {priceText(next.price)}, under the {ASKED} the resting orders ask: the pool sells first.</>; // prettier-ignore
    if (bought === TURN.want) return <><b>{btcText(bought)} bought.</b> The order is filled. The pool&rsquo;s price is now {priceText(next.price)}.</>; // prettier-ignore
    if (bought === TO_ORDERS) return <><b>{btcText(bought)} bought,</b> all of it from the pool. Its price has reached {ASKED}, the resting orders&rsquo; price: they sell next.</>; // prettier-ignore
    if (bought === TO_POOL) return <><b>{btcText(bought)} bought.</b> The orders at {ASKED} are sold. The pool sells again, and its price climbs on.</>; // prettier-ignore
    if (next.by === "orders") return <><b>{btcText(bought)} bought.</b> The resting orders are selling, at {ASKED}. The pool&rsquo;s price stands still.</>; // prettier-ignore
    return <><b>{btcText(bought)} bought.</b> The pool is selling. Its price has reached {priceText(next.price)}.</>; // prettier-ignore
}

/** One purchase at the market as it fills: the price of each next bit, and who sells it. */
const Turn = () => (
    <Plot id="fig-turn" h={236} title="One order, filled by the pool and by resting orders in turn"
        alt={`A purchase of ${btcText(TURN.want)} at the market, as it fills. The pool sells the first ${btcText(FIRST.base)}, and its price climbs from ${priceText(price(POOL))} to ${ASKED}. At that price ${btcText(TURN.rests.base)} of resting orders is for sale, and the orders sell all of it. The pool sells the last ${btcText(TURN.parts[2].base)}, and its price ends at ${priceText(price(TURN.after))}.`}
        caption={<>The line is the price of each next bit of the order. All of it cost {usdText(TURN.pays)} and a fee of {usdText(TURN.fee)}; bought from the pool alone it would have cost {usdText(TURN.dearer)} more. Move the slider through the order.</>}
        xs={STOPS.map(btc)} ys={STOPS.map((s) => nextBit(s).price)} yFrom={53_990} yTo={54_110} yTicks={[54_000, 54_050, 54_100]} xTicks={[0, 0.25, 0.5, 0.75, 1]}
        fx={(v) => (v === 1 ? btcText(TURN.want) : String(v))} fy={(v) => v.toLocaleString("en-US")}
        rules={[{ y: priceOf(TURN.rests.at), label: `${btcText(TURN.rests.base)} rests at ${ASKED}`, left: true }]}
        spans={[{ from: 0, to: btc(TO_ORDERS), label: WHO.pool }, { from: btc(TO_ORDERS), to: btc(TO_POOL), label: "orders" }, { from: btc(TO_POOL), to: btc(TURN.want), label: WHO.pool }]}
        marks={[TO_ORDERS, TO_POOL].map((s) => ({ x: btc(s), y: nextBit(s).price }))}
        read={(i) => said(STOPS[i])}
        head={["Part", "Sold by", "Amount", "Paid", "Fee"]}
        rows={[...TURN.parts.map((p, i) => [String(i + 1), WHO[p.by], btcText(p.base), usdText(p.quote), usdText(p.fee)]), ["All", "the pool and the orders", btcText(TURN.want), usdText(TURN.pays), usdText(TURN.fee)]]}
    />
); // prettier-ignore

/** The book's prices round the pool's price, and two orders typed between them: where each rests. */
const Steps = () => {
    const prices = [BOOK.sell.rests, BOOK.over, BOOK.under, BOOK.buy.rests].map(priceOf), pool = price(POOL); // prettier-ignore
    const Y = (p: number) => 40 + ((prices[0] - p) / BOOK.step) * 60;
    const typed = (o: typeof BOOK.buy, word: string) => (
        <>
            <g className="at"><circle cx={132} cy={Y(o.typed)} r="3.5" /></g>
            <Arrow from={[132, Y(o.typed)]} to={[132, Y(priceOf(o.rests))]} who="you" label={`${word} typed at ${priceText(o.typed)}`} sub={`rests at ${stepText(priceOf(o.rests))}`} />
        </>
    );
    return (
        <Fig id="fig-steps" h={240} keys={["pool", "you"]} title="The prices orders rest at"
            alt={`A scale of prices with the pool along all of it: the pool trades at every price, and its price is ${priceText(pool)}. Four of the book's prices are marked on it, ${stepText(BOOK.step)} USD apart: ${prices.map(stepText).reverse().join(", ")}. A buy typed at ${priceText(BOOK.buy.typed)} rests at ${stepText(priceOf(BOOK.buy.rests))}, the book's next price down. A sell typed at ${priceText(BOOK.sell.typed)} rests at ${stepText(priceOf(BOOK.sell.rests))}, the next price up. At ${stepText(priceOf(BOOK.over))} ${btcText(TURN.rests.base)} is for sale.`}
            caption={<>An order rests back from the price you typed, never past it: you do not buy above it or sell below it. Between two of the book&rsquo;s prices the pool trades.</>}>
            <Say x={98} y={14} small>the pool trades at every price</Say>
            <g className="who-pool"><rect className="box" x={98} y={22} width={10} height={212} rx="5" /></g>
            {prices.map((p) => <g key={p}><path className="mk" d={`M90 ${Y(p)}H140`} /><Say x={84} y={Y(p) + 4} end>{stepText(p)}</Say></g>)}
            <Say x={148} y={Y(priceOf(BOOK.over)) + 4} small>{btcText(TURN.rests.base)} for sale rests here</Say>
            <g className="mark"><circle cx={103} cy={Y(pool)} r="4.5" /></g>
            <Say x={114} y={Y(pool) + 4} small>the pool&rsquo;s price: {priceText(pool)}</Say>
            {typed(BOOK.sell, "Sell")}
            {typed(BOOK.buy, "Buy")}
        </Fig>
    ); // prettier-ignore
};

/** What the order of the first drawing moved: to and from the pool, to and from the resting orders. */
const Paid = () => (
    <Fig id="fig-paid" h={302} keys={["you", "pool", "held"]} title="What that order moved"
        alt={`Your spot balance is in the middle, the pool above it, the orders resting at ${ASKED} below it. Four movements in one step. You pay the pool ${usdText(TURN.moved.toPool)}: the price of what it sold you, and the fee of the whole order. ${btcText(TURN.moved.fromPool)} comes to you from the pool. You pay ${usdText(TURN.moved.toOrders)} for what the resting orders sold you; it waits in the market's account for them to collect. ${btcText(TURN.moved.fromOrders)} comes to you from the resting orders. The pool held ${btcText(POOL.base)} and ${usdText(POOL.quote, 0)} before, and ${btcText(TURN.after.base)} and ${usdText(TURN.after.quote)} after.`}
        caption={<>The whole fee goes to the pool, the fee on what the resting orders sold as well. What you paid those orders waits in the market&rsquo;s account until each collects its part.</>}>
        <Node x={8} y={8} w={344} h={64} who="pool" title="The pool" lines={[`Before: ${btcText(POOL.base)} and ${usdText(POOL.quote, 0)}`, `After: ${btcText(TURN.after.base)} and ${usdText(TURN.after.quote)}`]} />
        <Arrow from={[120, 126]} to={[120, 72]} n={1} label={usdText(TURN.moved.toPool)} sub="with the whole fee" at="left" who="you" />
        <Arrow from={[216, 72]} to={[216, 126]} n={2} label={btcText(TURN.moved.fromPool)} at="right" who="pool" />
        <Node x={8} y={126} w={344} h={50} who="you" title="Your spot balance" lines={[`You buy ${btcText(TURN.want)} at the market.`]} />
        <Arrow from={[120, 176]} to={[120, 230]} n={3} label={usdText(TURN.moved.toOrders)} sub="their price" at="left" who="you" />
        <Arrow from={[216, 230]} to={[216, 176]} n={4} label={btcText(TURN.moved.fromOrders)} at="right" />
        <Node x={8} y={230} w={344} h={64} who="held" title={`Resting at ${ASKED}`} lines={[`${btcText(TURN.rests.base)} was for sale, and is sold.`, "What you paid waits to be collected."]} mark="Exchange" />
    </Fig>
); // prettier-ignore

export function PoolAndBook() {
    return (
        <>
            <p className="lead">
                <C k="one-market">A market here is one pool and one book of resting orders, and one order trades with both.</C>{" "}
                <C k="pool-book">For each next bit of an order the better price sells: the pool while its price is the better one, the resting orders once the pool&rsquo;s price has reached theirs.</C>{" "}
                The figures on this page are of one market: BTC against USD, with a pool of {btcText(POOL.base)} and {usdText(POOL.quote, 0)} and a fee of {rateText(Number(FEE_PPM), 1)}.
            </p>
            <Turn />

            <h2 id="reserve">The pool</h2>
            <p>
                <C k="pool-pooled">The pool is the market&rsquo;s reserve of both tokens, paid in by those who hold its shares.</C>{" "}
                <C k="pool-price-moves">Its price is the one reserve over the other: {usdText(POOL.quote, 0)} over {btcText(POOL.base)} is {priceText(price(POOL))}. It trades at every price, not at set ones, and its rule is short: after a trade its two amounts, multiplied, are what they were before, rounded in the pool&rsquo;s favour. So the more of its BTC you buy, the dearer the rest.</C>{" "}
                <C k="fee-beside">The fee is not part of that sum: it is kept beside the reserve, for those who hold the pool&rsquo;s shares.</C>{" "}
                <DocLink to="shares" />
            </p>

            <h2 id="prices">Resting orders, and the prices they rest at</h2>
            <p>
                <C k="order-backing">A limit order that does not trade at once rests in the book at its price, with what backs it.</C>{" "}
                <C k="price-steps">The book offers prices in steps, each about 0.1% to 0.2% above the one before. Near {priceText(price(POOL))} the steps are {stepText(BOOK.step)} USD.</C>{" "}
                <C k="rests-back">You may type any price. An order rests at the book&rsquo;s price back from it and never past it: a buy at the next price down, a sell at the next price up. The form says where before you send.</C>
            </p>
            <Steps />
            <p>
                <C k="pro-rata">Orders at one price share every fill by their size, so there is no place in a queue to win or lose at a price. To be filled before the orders at a price, an order has to rest at a better one.</C>{" "}
                <DocLink to="moves" part="rest">How a fill is shared</DocLink>
            </p>
            <p>
                <C k="smallest-rest">The smallest order that may rest is worth one step of the price: at {ASKED} that is {btcText(BOOK.least)}, about {usdText(BOOK.leastWorth)}.</C>{" "}
                <C k="rests-until">A resting order stays at its price until it is filled or you cancel it. Nothing moves it when the market moves away, and nobody but you cancels it.</C>
            </p>

            <h2 id="atmarket">A market order</h2>
            <p>
                <C k="worst-price">A market order trades at once, at your worst price or better. It fills what the pool and the resting orders offer inside that price; what does not fit is not traded and is not paid for.</C>{" "}
                <C k="all-or-nothing">With All or nothing, an order that cannot trade whole inside its worst price is refused, and nothing of it trades.</C>
            </p>
            <p>
                <C k="maker-free">You pay the market&rsquo;s fee on top of the price of every part, whoever sold it. The resting orders that filled you pay none.</C>{" "}
                <C k="fee-to-pool">The whole fee goes to the pool, also for the parts resting orders filled.</C>
            </p>
            <Paid />

            <h2 id="atlimit">A limit order</h2>
            <p>
                <C k="one-market">A limit order trades what it can at your price or better, with the pool and the book in turn as a market order does, and the rest of it rests.</C>{" "}
                <C k="ref-cross">With Post only it is refused if any of it would trade at once.</C>{" "}
                <C k="cancel-free">The exchange charges nothing for a cancel, and it gives back whole what still backed the order.</C>{" "}
                <C k="expiry-page">An order can be given a time at which it is cancelled. Your own page keeps that time, not the exchange, so it works while the exchange is open on one of your devices.</C>
            </p>

            <Fine>
                <li><C k="steps-limit">One order goes through a set number of the book&rsquo;s prices and no further: 32 as the exchange is built, and the exchange can set another. What is left after them is not traded. Where that would stop an order short, the order form says how far one order reaches.</C> <C k="rest-not-after">A limit order stopped that way does not rest what is left of it either: it stays with you.</C></li>
                <li><C k="price-steps">Exactly, a price of the book is a whole number from 512 to 1,023, multiplied or divided by two as often as needed, counted in the two tokens&rsquo; smallest units. That is why the steps double each time the price doubles.</C></li>
                <li><C k="ref-small">An order under the smallest is refused: a resting order worth less than one step of its price, and a market order that hands over less than the exchange&rsquo;s least.</C></li>
                <li><C k="take-transfers">One order is several transfers: what you bought arrives once from each of the book&rsquo;s prices that sold to you and once from the pool; what you pay leaves once for the resting orders and once for the pool, the whole fee with it.</C></li>
                <li><C k="rounding">Each part of an order is rounded to the token&rsquo;s smallest unit, and never in your favour as the one who takes.</C></li>
                <li><C k="prices-far">Where margin is on, the book offers fewer prices far from the market&rsquo;s average price: all of them within 1% of it, then every second one, every fourth and so on each time the distance doubles. A resting order at a price in between is refused.</C></li>
                <li><C k="band">Where margin is on, the pool stops selling or buying once its price is a set distance from its average price. Resting orders fill on, and the pool trades on as the average follows.</C></li>
            </Fine>
            <Next after="pool" />
        </>
    ); // prettier-ignore
}
