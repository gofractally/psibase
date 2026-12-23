// POOL SHARES: what a share is, entering with one token or both, what shares earn, what they risk against simply
// holding, leaving. Every figure is lib/example.ts's.
import { FEE_PPM, POOL, SHARES, type Shared, TURN, USD, btc, price, sharesAt } from "../lib/example";
import { usePage } from "../view";
import { Arrow, C, DocLink, Fig, Fine, Next, Node, NotHere, Plot, Say } from "./kit";
import { btcText, num, priceText, rateText, usdText } from "./say";

/** A count of shares (they have the places of the market's first token). */
const sharesText = (atoms: bigint): string => btc(atoms).toLocaleString("en-US", { maximumFractionDigits: 8 });
/** An amount of USD: without its cents where it has none. */
const usdOf = (atoms: bigint): string => usdText(atoms, atoms % USD === 0n ? 0 : 2);
const MINE = sharesText(SHARES.mine), ALL = sharesText(SHARES.made.shares); // prettier-ignore
/** How many of the pool's ten parts those shares are. */
const TENTHS = Number((SHARES.mine * 10n) / SHARES.made.shares);

/** 100 of the pool's 1,000 shares, before and after the order of the page before. */
const Tenth = () => {
    const column = (x: number, head: string, pool: Shared, mine: typeof SHARES.before) => (
        <>
            <Say x={x} y={14} strong>{head}</Say>
            <Node x={x} y={22} w={170} h={78} who="pool" title="The pool" right={`${sharesText(pool.shares)} shares`} lines={[btcText(pool.base), usdOf(pool.quote), pool.feeQuote > 0n ? `Fees beside it: ${usdText(pool.feeQuote)}` : "Fees beside it: none yet"]} />
            <g className="tenths">
                {Array.from({ length: 10 }, (_, i) => <g key={i} className={i < TENTHS ? "who-you" : "who-pool"}><rect className={i < TENTHS ? "side" : "box"} x={x + i * 17} y={106} width={15} height={12} rx="3" /></g>)}
                <path className="trunk" d={`M${x + 7.5} 121V142`} />
                <text className="s" x={x + 16} y={135}>a tenth is yours</text>
            </g>
            <Node x={x} y={142} w={170} h={78} who="you" title="Yours" right={`${MINE} shares`} lines={[btcText(mine.base), usdOf(mine.quote - mine.fees.quote), mine.fees.quote > 0n ? `Of the fees: ${usdText(mine.fees.quote)}` : "Of the fees: nothing yet"]} />
        </>
    );
    return (
        <Fig id="fig-tenth" h={228} keys={["pool", "you"]} title="What a share is"
            alt={`You hold ${MINE} of the pool's ${ALL} shares: a tenth. Before the order the pool holds ${btcText(SHARES.made.base)} and ${usdOf(SHARES.made.quote)}, with no fees beside it yet, and your shares are ${btcText(SHARES.before.base)} and ${usdOf(SHARES.before.quote)} of it. After an order that bought ${btcText(TURN.want)} in this market the pool holds ${btcText(SHARES.traded.base)} and ${usdOf(SHARES.traded.quote)}, with ${usdText(SHARES.traded.feeQuote)} of fees beside it, and your shares are ${btcText(SHARES.after.base)}, ${usdOf(SHARES.after.quote - SHARES.after.fees.quote)} and ${usdText(SHARES.after.fees.quote)} of the fees.`}
            caption={<>A share is a part of all the pool holds. The order of the page before bought {btcText(TURN.want)} here: the pool has less BTC and more USD for it, and the order&rsquo;s fee lies beside the reserve. Your tenth of each is what Exit pool pays.</>}>
            {column(6, "Before the order", SHARES.made, SHARES.before)}
            {column(184, "After the order", SHARES.traded, SHARES.after)}
        </Fig>
    ); // prettier-ignore
};

/** An entry with USD alone: what is converted, what is paid in, the shares that come back. */
const Enter = () => {
    const e = SHARES.entry;
    return (
        <Fig id="fig-enter" h={226} keys={["you", "pool"]} title="Entering with one token"
            alt={`You enter with ${usdOf(e.brings)} and no BTC. Two movements in one step: the USD goes from your spot balance to the pool, and ${sharesText(e.shares)} shares come to your spot balance. In the pool ${usdText(e.converted)} of it buys ${btcText(e.bought)} from the pool itself, at a fee of ${usdText(e.fee)} that stays with the pool; then that BTC and the other ${usdText(e.paidIn.quote)} are paid in for the shares.`}
            caption={<>With one token the exchange converts what is needed of the other for you, in the same step. The conversion is a trade with the pool: it pays the fee, and it moves the pool&rsquo;s price, here from {priceText(price(SHARES.made))} to {priceText(price(e.after))}.</>}>
            <Node x={8} y={8} w={344} who="you" title="Your spot balance" />
            <Arrow from={[140, 54]} to={[140, 122]} n={1} label={usdText(e.brings - e.back.quote)} at="left" who="you" />
            <Arrow from={[216, 122]} to={[216, 54]} n={2} label={`${sharesText(e.shares)} shares`} at="right" who="pool" />
            <Node x={8} y={122} w={344} h={96} who="pool" title="The pool" lines={[`${usdText(e.converted)} of it buys ${btcText(e.bought)} from the pool,`, `at a fee of ${usdText(e.fee)} that stays with the pool.`, `That BTC and the other ${usdText(e.paidIn.quote)} are paid in`, "for the shares."]} />
        </Fig>
    ); // prettier-ignore
};

/** The prices the chart is read at: from half the pool's price to twice it. */
const PRICES = Array.from({ length: 16 }, (_, i) => (price(POOL) * (5 + i)) / 10);
const BEGAN = `${btcText(SHARES.before.base)} and ${usdOf(SHARES.before.quote)}`;
/** The shares against simply holding, as the price moves. */
const Hold = () => (
    <Plot id="fig-hold" who="pool" h={220} title="Shares against simply holding"
        alt={`How much less ${MINE} shares are worth than the ${BEGAN} they began as, at BTC prices from ${priceText(PRICES[0])} to ${priceText(PRICES[15])}, with nothing but trades moving the pool and the fees not counted. At ${priceText(price(POOL))}, the price they were entered at, nothing less. At half that price and at twice that price, ${num(sharesAt(PRICES[15]).less * 100)}% less.`}
        caption={<>The pool sells the token that rises and buys the one that falls, so away from the price you entered at your shares hold more of the token that fell. Back at that price the difference is gone. The fees the shares earned on the way are not counted here: they are what you are paid for this, and they may be more or less than it.</>}
        xs={PRICES} ys={PRICES.map((p) => -sharesAt(p).less * 100)} yFrom={-7} yTo={1} yTicks={[0, -2, -4, -6]} xTicks={[PRICES[0], PRICES[5], PRICES[10], PRICES[15]]}
        fx={(v) => (v === PRICES[15] ? `${num(v, 0)} USD` : num(v, 0))} fy={(v) => (v === 0 ? "0%" : `−${-v}%`)}
        rules={[{ y: 0, label: "the same as holding" }]}
        marks={[{ x: PRICES[5], y: 0 }]}
        read={(i) => {
            const s = sharesAt(PRICES[i]);
            return <><b>BTC at {priceText(PRICES[i])}.</b> Your {MINE} shares are {btcText(s.base)} and {usdText(s.quote)}, worth {num(s.worth)} USD: {s.less > 0 ? `${num(s.less * 100)}% less than the ${num(s.held)} USD that the ${BEGAN} they began as would be worth` : `the same as the ${BEGAN} they began as`}.</>;
        }}
        head={["BTC price", "The shares are", "Worth", "Simply held", "Less by"]}
        rows={[0, 3, 5, 7, 10, 15].map((i) => { const s = sharesAt(PRICES[i]); return [priceText(PRICES[i]), `${btcText(s.base)} and ${usdText(s.quote)}`, `${num(s.worth)} USD`, `${num(s.held)} USD`, `${num(s.less * 100)}%`]; })}
    />
); // prettier-ignore

export function Shares() {
    const e = SHARES.entry, { settings } = usePage(); // prettier-ignore
    return (
        <>
            <p className="lead">
                <C k="pool-pooled">A pool share is a part of a market&rsquo;s pool: of its two reserves, and of the fees kept beside them.</C>{" "}
                <C k="shares-token">The shares are a token on your own balance: you can withdraw them and send them like any other.</C>{" "}
                The figures on this page are of one market: BTC against USD, with a pool of {btcText(POOL.base)} and {usdOf(POOL.quote)}, a fee of {rateText(Number(FEE_PPM), 1)}, and {ALL} shares.
            </p>
            <Tenth />

            <h2 id="part">What a share is</h2>
            <p>
                <C k="first-shares">Whoever makes a market pays in its first reserves and receives its first shares: as many as the first token paid in. Here that is {ALL} shares, so a share began as {btcText(SHARES.one.base)} and {usdOf(SHARES.one.quote)}.</C>{" "}
                <C k="share-part">From then on a share is the same part of whatever the pool holds: its part of each reserve and of the fees, rounded down, is what leaving pays.</C>
            </p>

            <h2 id="enter">Entering</h2>
            <p>
                <C k="enter-one">You enter with one token or with both, in any proportion. What is not in the pool&rsquo;s proportion is converted on the way in, in the same step.</C>{" "}
                <C k="enter-fee">The conversion is a trade: it pays the market&rsquo;s fee, which stays with the pool, and it moves the pool&rsquo;s price as a trade of its size does.</C>{" "}
                <C k="enter-both">Both tokens in the pool&rsquo;s proportion convert nothing and pay no fee.</C>
            </p>
            <Enter />
            <p>
                <C k="enter-least">Before you send, the form says what is converted, the fee, and the shares you receive, with the least you accept: an entry that would give fewer is refused.</C>{" "}
                <C k="enter-back">Here {usdOf(e.brings)} became {sharesText(e.shares)} shares; {usdText(e.back.quote, 4)} of it made no whole unit of a share and stayed in your balance.</C>
            </p>

            <h2 id="earn">What shares earn</h2>
            <p>
                <C k="fee-to-pool">Every trade in the market pays its fee to the pool, also the trades that resting orders filled.</C>{" "}
                <C k="fee-beside">The fees are kept beside the reserve, so they do not move the price, and a share&rsquo;s part of them is paid when it leaves.</C>
            </p>
            <NotHere part="margin">The next paragraph says what margin pays the pool where it is switched on.</NotHere>
            <p>
                <C k="interest-to-pool">Where margin is on, the pool is the lender, and the interest on what it lent is the pool&rsquo;s.</C>{" "}
                <C k="sale-charge">A forced sale pays the market&rsquo;s fee and a small charge on top, both to the pool.</C>{" "}
                <C k="surcharge-to-pool">So does the surcharge the pool takes for its part of a trade that takes its price away from its average price.</C>{" "}
                <DocLink to="interest" />
            </p>

            <h2 id="risk">What shares risk</h2>
            <p>
                <C k="shares-risk">The pool sells the token that rises and buys the one that falls: that is what its rule comes to. So when the price has moved, your shares hold more of the token that fell, and are worth less than the two tokens would be had you simply kept them.</C>
            </p>
            <Hold />
            <p>
                <C k="ref-lent">Where margin is on, a part of the reserve can be out on loan. What the pool cannot pay out then is refused; the page says &ldquo;The pool cannot pay this out now&rdquo;.</C>
            </p>

            <h2 id="leave">Leaving</h2>
            <p>
                <C k="exit-now">Exit pool pays both tokens at once: your shares&rsquo; part of each reserve and of the fees. The form says what you receive, and the page sends your exit with the least you accept of each token, {rateText(settings.tolerance, 1)} under that: an exit that would pay less is refused.</C>
            </p>
            <p>
                <C k="shares-market">Shares can also be sold. Anyone can make a market for a pool&rsquo;s shares against another token; it follows the same rules as every market, and where there is one the Pool tab offers &ldquo;Sell shares now&rdquo;.</C>
            </p>
            <NotHere part="exit" />
            <p>
                <C k="exit-slow">By the exchange&rsquo;s rules, where a pool lends, what leaves it is paid out a little at a time: at most 5% of the pool&rsquo;s shares in 24 hours, shared among those who wait in proportion to what each is waiting for.</C>
            </p>

            <Fine>
                <li><C k="enter-book">The conversion on the way in trades like any order: with the pool and with resting orders, and through no more of the book&rsquo;s prices than one order may. What it could not convert is not taken from you.</C></li>
                <li><C k="enter-fee">Entering with one token and leaving at once is no cheaper than trading: the conversion paid the same fee.</C></li>
                <li><C k="exit-last">A pool is never emptied: its last share cannot leave.</C></li>
                <li><C k="create">Making a market takes both tokens: there is no price yet to convert at.</C></li>
                <li><C k="share-part">Shares are whole in their smallest unit and every rounding is in the pool&rsquo;s favour: what you pay in is rounded up, what you are paid is rounded down.</C></li>
            </Fine>
            <Next after="shares" />
        </>
    ); // prettier-ignore
}
