// MARGIN, AND WHEN IT IS CALLED: what a margin trader owes, holds and watches, the 1.25x rule, when a part is sold
// and how much. Every figure is lib/example.ts's (the long play of the exchange's own tests).
import { AFTER_SALES, BEFORE_SALES, FALL, LEAST, LONG, POOL, SALES, TESTED, price, standing } from "../lib/example";
import { C, DocLink, Fig, Fine, Next, NotHere, Plot, Say } from "./kit";
import { Loan } from "./moves";
import { btcText, priceText, timesText, usdText } from "./say";

/** The margin level, as the rule reads it: what each stretch of it allows. */
const LevelAxis = () => {
    const open = timesText(TESTED.open);
    return (
        <Fig id="fig-level" h={196} title="The margin level, and what each stretch of it allows"
            alt={`A bar of the margin level in three stretches. Under 1.00x: a part of the collateral is sold to pay the loan down. From 1.00x to ${open}: no new loan and nothing taken out; an order at the market that pays the loan down still passes. At ${open} and over: you may borrow more, or take funds out down to ${open}.`}
            caption={<>The margin level is the exchange&rsquo;s own measure of how well your collateral carries what you owe. Your position shows it, with the price at which it would reach 1.00x: the Liq. price.</>}>
            <rect className="zone-sale" x={8} y={30} width={70} height={26} rx="4" />
            <rect className="hatched" x={8} y={30} width={70} height={26} rx="4" />
            <rect className="zone-lock" x={80} y={30} width={118} height={26} rx="4" />
            <rect className="zone-free" x={200} y={30} width={152} height={26} rx="4" />
            <path className="mk" d="M79 24v38M199 24v38" />
            <Say x={79} y={18} mid strong>1.00x</Say>
            <Say x={199} y={18} mid strong>{open}</Say>
            <rect className="zone-sale" x={8} y={78} width={14} height={14} rx="3" /><rect className="hatched" x={8} y={78} width={14} height={14} rx="3" />
            <Say x={30} y={89} strong>Under 1.00x</Say>
            <Say x={30} y={104} small>A part of the collateral is sold, to pay the loan down.</Say>
            <rect className="zone-lock" x={8} y={118} width={14} height={14} rx="3" />
            <Say x={30} y={129} strong>1.00x to {open}</Say>
            <Say x={30} y={144} small>No new loan, nothing out. Paying the loan down still passes.</Say>
            <rect className="zone-free" x={8} y={158} width={14} height={14} rx="3" />
            <Say x={30} y={169} strong>{open} and over</Say>
            <Say x={30} y={184} small>Borrow more, or take funds out, down to {open}.</Say>
        </Fig>
    ); // prettier-ignore
};

/** What she owes after `n` of the sales: the play's own figure where the example has it, else the loan less what was paid back. */
const owes = (n: number): bigint => (n === 0 ? BEFORE_SALES.owes : n === SALES.length ? AFTER_SALES.owes : standing(n).owes);
const HOURS = FALL.map((_, i) => i);

/** The fall, hour by hour, and the six forced sales at its end. */
const Fall = () => {
    const salesBy = (hour: number) => SALES.filter((s) => s.hour <= hour).length;
    return (
        <Plot id="fig-fall" who="other" title="A falling price, and when a part is sold"
            alt={`The pool's price over ${HOURS.length - 1} hours, falling from ${priceText(FALL[0])} to ${priceText(FALL[FALL.length - 1])}. Nothing is sold for ${SALES[0].hour - 1} hours. In hour ${SALES[0].hour} the average price reaches ${priceText(SALES[0].average)} and a first part is sold; a part is sold in each of the ${SALES.length - 1} hours after it.`}
            caption={<>Ann bought {btcText(LONG.out)} at {priceText(LONG.entry)} on a loan of {usdText(LONG.loan)}. Then the price falls, about 1% an hour. Move the slider through the hours.</>}
            xs={HOURS} ys={FALL} yFrom={38_000} yTo={56_000} yTicks={[40_000, 45_000, 50_000, 55_000]} xTicks={[0, 8, 16, 24, 32]}
            fx={(h) => `${h} h`} fy={(v) => priceText(v).slice(0, -3)}
            rules={[{ y: LONG.entry, label: `bought at ${priceText(LONG.entry)}` }]}
            zone={{ from: 38_000, to: SALES[0].average, label: `a part is sold: average price ${priceText(SALES[0].average)} and under` }}
            marks={SALES.map((s, i) => ({ x: s.hour, y: FALL[s.hour], label: i === 0 ? "first sale" : undefined }))}
            read={(i) => {
                const sale = SALES.find((s) => s.hour === i), n = salesBy(i), now = standing(n); // prettier-ignore
                return (
                    <>
                        <b>Hour {i}.</b> The pool&rsquo;s price is {priceText(FALL[i])}.{" "}
                        {sale ? <>The average price has reached {priceText(sale.average)}: {btcText(sale.sold)} is sold and {usdText(sale.repaid)} of the loan is paid back. </> : n === 0 ? "Nothing is sold. " : null}
                        She holds {btcText(now.holds)} and owes {n === 0 ? `${usdText(LONG.loan)} and the interest so far` : `about ${usdText(owes(n), 0)}`}.
                    </>
                );
            }}
            head={["Hour", "Pool's price", "Sold", "Paid back", "She holds", "She owes"]}
            rows={[0, 8, 16, 24, 26, ...SALES.map((s) => s.hour)].map((h) => {
                const sale = SALES.find((s) => s.hour === h), n = salesBy(h); // prettier-ignore
                return [h, priceText(FALL[h]), sale ? btcText(sale.sold) : "nothing", sale ? usdText(sale.repaid) : "nothing", btcText(standing(n).holds), n === 0 ? usdText(LONG.loan) + " and interest" : "about " + usdText(owes(n), 0)];
            })}
        />
    ); // prettier-ignore
};

/** After the six sales: what of her collateral was sold and what stays, what of the loan was paid back and what is still owed. */
const Part = () => {
    const sold = LONG.out - AFTER_SALES.holds, repaid = SALES.reduce((s, x) => s + x.repaid, 0n), W = 344; // prettier-ignore
    const stays = Math.round((W * Number(AFTER_SALES.holds)) / Number(LONG.out)), owed = Math.round((W * Number(AFTER_SALES.owes)) / Number(BEFORE_SALES.owes)); // prettier-ignore
    return (
        <Fig id="fig-part" h={150} title="What is sold and what stays"
            alt={`Two bars. Of the ${btcText(LONG.out)} she held, ${btcText(sold)} was sold in ${SALES.length} forced sales and ${btcText(AFTER_SALES.holds)} is still hers. Of the ${usdText(BEFORE_SALES.owes)} she owed before them, ${usdText(repaid)} was paid back and ${usdText(AFTER_SALES.owes)} is still owed.`}
            caption={<>After {SALES.length} forced sales, with the price at {priceText(AFTER_SALES.price)}. Each sale took only what brought the account back to 1.00x; the position is still open, and smaller.</>}>
            <Say x={8} y={16} strong>Her {btcText(LONG.out)}</Say>
            <g className="who-you"><rect className="box" x={8} y={24} width={stays - 1} height={24} rx="4" /><rect className="side" x={8} y={24} width={5} height={24} rx="2.5" /></g>
            <g className="who-other"><rect className="box" x={8 + stays + 1} y={24} width={W - stays - 1} height={24} rx="4" /></g>
            <Say x={8} y={64} small>{btcText(AFTER_SALES.holds)} still hers</Say>
            <Say x={352} y={64} small end>{btcText(sold)} sold</Say>
            <Say x={8} y={92} strong>The {usdText(BEFORE_SALES.owes)} she owed</Say>
            <g className="who-owed"><rect className="box" x={8} y={100} width={owed - 1} height={24} rx="4" /><rect className="hatch" x={8} y={100} width={owed - 1} height={24} rx="4" /><rect className="side" x={8} y={100} width={5} height={24} rx="2.5" /></g>
            <g className="who-other"><rect className="box" x={8 + owed + 1} y={100} width={W - owed - 1} height={24} rx="4" /></g>
            <Say x={8} y={140} small>{usdText(AFTER_SALES.owes)} still owed</Say>
            <Say x={352} y={140} small end>{usdText(repaid)} paid back</Say>
        </Fig>
    ); // prettier-ignore
};

export function Margin() {
    const open = timesText(TESTED.open);
    return (
        <>
            <p className="lead">
                <C k="watch">On margin there are four things to know: what you owe, what you hold as collateral, what interest you are paying now, and the price at which some of the collateral would be sold to pay the loan down.</C>{" "}
                Everything the exchange does to a margin account follows from them.
            </p>
            <LevelAxis />
            <NotHere part="margin" />

            <h2 id="open">Opening: an order that borrows</h2>
            <p>
                <C k="no-picker">There is no leverage to pick and no Borrow button.</C>{" "}
                <C k="margin-borrow">You send an order from the margin account; if it costs more than the account holds, it borrows the rest from the pool in the same step.</C>{" "}
                <C k="bought-stays">What it buys stays in the margin account, as collateral.</C>
            </p>
            <Loan />
            <p>
                <C k="open-125">A new loan must leave the account at a margin level of {open} or more, measured against the pool as your order finds it, before its own trade.</C>{" "}
                <C k="least-own">In this market, with the pool at {priceText(price(POOL))}, buying {btcText(LONG.out)} costs {usdText(LONG.total)}; the least of your own that opens it is {usdText(LEAST.own)}, so at most {usdText(LEAST.loan)} of it is lent.</C>{" "}
                Ann puts in {usdText(LONG.own)} and borrows {usdText(LONG.loan)}.
            </p>

            <h2 id="level">The margin level</h2>
            <p>
                <C k="level-means">The margin level compares what your collateral is worth with what you owe, and it is the exchange&rsquo;s own test, not a plain division: it counts what selling the collateral would cost (the market&rsquo;s fee, a charge and a margin of safety) and what the pool would really pay for it.</C>{" "}
                <C k="level-page">Your position shows the level as a figure, and the page never works it out for itself.</C>
            </p>
            <p>
                <C k="lock-125">Under {open} nothing leaves the margin account and no new loan is made. One thing still passes: an order at the market that pays the loan down.</C>{" "}
                <C k="margin-out">At {open} and over you may take funds out, down to {open}.</C>
            </p>

            <h2 id="called">When margin is called</h2>
            <p>
                <C k="no-call">There is no call that waits for you to answer: no notice is sent and no time is given.</C>{" "}
                <C k="sale-when">When the margin level, measured at the average price, reaches 1.00x, a part of the collateral is sold with the next trade or movement anyone makes in that market.</C>{" "}
                <C k="sale-average">The average is the price over a short time, so one trade that moves the price for a moment does not bring a sale about.</C>
            </p>
            <Fall />
            <p>
                <C k="sale-example">In hour {SALES[0].hour} the average price reached {priceText(SALES[0].average)} and {btcText(SALES[0].sold)} of Ann&rsquo;s {btcText(LONG.out)} was sold, paying back {usdText(SALES[0].repaid)}. The price went on falling, and a part was sold in each of the next {SALES.length - 1} hours.</C>{" "}
                <C k="liq-price">The Liq. price on your position is the price at which this would begin for you. It moves toward the market as interest adds to what you owe, so the position also shows where it will be a day on.</C>
            </p>

            <h2 id="sold">What is sold, and what stays</h2>
            <p>
                <C k="sale-part">A forced sale sells the least that brings the account back to 1.00x, not the position.</C>{" "}
                <C k="sale-market">What is sold is sold in the market as an order at the market is: to the pool, and to resting orders where their price is the better one. What it brings pays the loan down.</C>{" "}
                <C k="sale-charge">The sale pays the market&rsquo;s fee and a small charge on top, and both go to the pool. The charge is there so that being sold from is never better than closing yourself.</C>
            </p>
            <Part />

            <h2 id="before">What you can do before it comes to that</h2>
            <p>
                <C k="before-sale">Add collateral, which raises the margin level and moves the Liq. price away. Or sell some of what you hold at the market, which pays the loan down; that passes under {open} too. Close position sells what you hold, pays the loan back and leaves you the rest.</C>{" "}
                <DocLink to="interest" />
            </p>

            <Fine>
                <li><C k="fp-settings">The {open}, the charge and the margin of safety are settings of a market. The figures on this page are from a market at the settings the exchange is tested at.</C> <C k="settings-change">Only the exchange&rsquo;s own account changes a market&rsquo;s settings, and a change applies to the loans that stand.</C></li>
                <li><C k="no-call">A forced sale is not announced. It is made inside the next trade or movement in the market, by whoever sends it.</C></li>
                <li><C k="sale-whole">Where no part brings the account back, or the loan is very small, the whole loan is paid back by a sale. What is left of the collateral stays yours.</C> <C k="sale-together">Accounts at about the same margin level are sold from together, each by the same part of what it owes.</C></li>
                <li><C k="loan-refused">A loan can be refused: &ldquo;More collateral needed&rdquo; (it would leave the account under {open}), &ldquo;The pool lends no more of this now&rdquo;, &ldquo;This loan cannot be taken at this collateral now&rdquo; (too much is borrowed at about that margin level already), &ldquo;The least loan is &hellip;&rdquo;, and &ldquo;You owe &hellip; in this market: repay it first&rdquo; (an account owes one of a market&rsquo;s two tokens at a time).</C></li>
                <li><C k="interest-alone">Interest alone can bring a forced sale, with the price standing still: what you owe grows every second.</C></li>
                <li><C k="borrow-at-posting">A limit order from the margin account borrows when it is placed: you owe, and the margin level is lower, while it waits.</C></li>
                <li><C k="fp-margin-per-market">Each market&rsquo;s margin account stands alone.</C> <C k="spot-not-collateral">Your spot balance is never collateral: no forced sale reaches it.</C></li>
            </Fine>
            <Next after="margin" />
        </>
    ); // prettier-ignore
}
