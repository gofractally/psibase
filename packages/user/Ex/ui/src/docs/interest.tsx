// HOW INTEREST IS CALCULATED: the rate a year, what moves it, what a loan costs by the hour and the day, who is paid.
// Every figure is lib/example.ts's (the settings the exchange is tested at, and its plays).
import { BEFORE_SALES, DEAR, LONG, SALES, TESTED, YEAR, interest, ratePath, usd } from "../lib/example";
import { C, DocLink, Fig, Fine, Next, NotHere, Plot, Rows, Say } from "./kit";
import { btcText, num, rateText, usdText } from "./say";

const R = TESTED.rate;
/** The rate, hour by hour, while far more than the target share is lent (the interest play's four days). */
const CLIMB = ratePath(DEAR.lentPpm, 96);
/** An amount owed that the pages' examples of a day's interest are said of. */
const OWED = 1_000;
const dayOn = (ratePpm: number) => num(interest(OWED, ratePpm, 86_400), 2) + " USD";

const Climb = () => (
    <Plot id="fig-rate" who="owed" step h={230} title="The rate climbs while much is lent"
        alt={`The interest rate over four days, a step an hour. It begins at ${rateText(R.start)} a year and each step raises it by ${rateText(R.most, 0)} of itself: ${rateText(CLIMB[24])} after a day, ${rateText(CLIMB[48])} after two, ${rateText(CLIMB[72])} after three, and ${rateText(CLIMB[96], 0)}, its ceiling, after four.`}
        caption={<>Here {rateText(DEAR.lentPpm, 0)} of the pool&rsquo;s USD is lent, far more than the share the rate steers toward ({rateText(R.target, 1)} at these settings). Move the slider through the hours.</>}
        xs={CLIMB.map((_, i) => i)} ys={CLIMB.map((r) => r / 1e4)} yFrom={0} yTo={520} yTicks={[0, 100, 200, 300, 400, 500]} xTicks={[0, 24, 48, 72, 96]}
        fx={(h) => (h === 0 ? "start" : `day ${h / 24}`)} fy={(v) => `${v}%`}
        rules={[{ y: R.ceiling / 1e4, label: `ceiling ${rateText(R.ceiling, 0)}` }]}
        marks={[24, 48, 72, 96].map((h) => ({ x: h, y: CLIMB[h] / 1e4 }))}
        read={(i) => <><b>After {i} {i === 1 ? "hour" : "hours"}.</b> The rate is {rateText(CLIMB[i])} a year. At that rate {num(OWED, 0)} USD owed costs {dayOn(CLIMB[i])} a day.</>}
        head={["After", "Rate a year", `A day on ${num(OWED, 0)} USD`]}
        rows={[0, 24, 48, 72, 96].map((h) => [h === 0 ? "start" : `${h / 24} ${h === 24 ? "day" : "days"}`, rateText(CLIMB[h]), dayOn(CLIMB[h])])}
    />
); // prettier-ignore

/** What moves the rate: the share of the pool's reserve that is lent, against the share the rate steers toward. */
const Steer = () => {
    // (the bar is of 0 to 40% lent)
    const at = 8 + (344 * R.target) / 400_000;
    return (
        <Fig id="fig-steer" h={112} title="What moves the rate"
            alt={`A bar of how much of the pool's reserve of a token is lent. A mark stands at the share the rate steers toward, ${rateText(R.target, 1)} at the tested settings. With less than that lent the rate steps down each period; with more lent it steps up.`}
            caption={<>The rate is a price for the pool&rsquo;s money that finds its own level: dearer while many borrow, cheaper while few do. A step is at most {rateText(R.most, 0)} of the rate, once every {R.period / 3600 === 1 ? "hour" : `${R.period / 3600} hours`}.</>}>
            <Say x={8} y={14} small>How much of the pool&rsquo;s reserve is lent</Say>
            <rect className="zone-lock" x={8} y={24} width={at - 9} height={24} rx="4" />
            <g className="who-owed"><rect className="box" x={at + 1} y={24} width={352 - at - 1} height={24} rx="4" /><rect className="hatch" x={at + 1} y={24} width={352 - at - 1} height={24} rx="4" /></g>
            <path className="mk" d={`M${at} 18v36`} />
            <Say x={at} y={68} mid strong>{rateText(R.target, 1)} lent</Say>
            <Say x={8} y={88} small>less is lent:</Say>
            <Say x={8} y={103} strong>the rate steps down</Say>
            <Say x={352} y={88} small end>more is lent:</Say>
            <Say x={352} y={103} strong end>the rate steps up</Say>
        </Fig>
    ); // prettier-ignore
};

export function Interest() {
    const first = DEAR.firstSale, days = Math.floor(first.after / 86_400), hours = (first.after % 86_400) / 3600; // prettier-ignore
    const loan = usd(LONG.loan), dear = usd(DEAR.loan); // prettier-ignore
    return (
        <>
            <p className="lead">
                <C k="interest-rate">A loan costs interest at the market&rsquo;s rate for the token you owe. The rate is written as an APR: a rate a year. It is not fixed when you borrow: it moves, and you pay what it is at each moment for as long as you owe.</C>
            </p>
            <Climb />
            <NotHere part="margin" />

            <h2 id="sum">The sum</h2>
            <p>
                <C k="interest-formula">Interest is what you owe, times the rate, times the part of a year that has passed. It is counted to the second and added to what you owe, so it is owed on in turn.</C>{" "}
                <C k="interest-now">Your position shows the rate you are paying now, beside what you borrowed. It shows no money a day: the sum below is how to work that out.</C>
            </p>
            <div className="worked">
                <p>Ann owes <b className="n">{usdText(LONG.loan)}</b> at <b className="n">{rateText(R.start)}</b> a year.</p>
                <p>One hour: {num(loan, 2)} × {rateText(R.start)} ÷ {num(YEAR / 3600, 0)} hours = <b className="n">{num(interest(loan, R.start, 3600), 4)} USD</b>. One day at that rate: <b className="n">{num(interest(loan, R.start, 86_400), 2)} USD</b>.</p>
                <p>In her market almost nothing else was lent, so the rate stepped down each hour. After {SALES[0].hour - 1} hours it stood at {rateText(ratePath(0, SALES[0].hour - 1)[SALES[0].hour - 1])} and she owed <b className="n">{usdText(BEFORE_SALES.owes)}</b>: {usdText(BEFORE_SALES.owes - LONG.loan)} of interest.</p>
            </div>

            <h2 id="moves">What moves the rate</h2>
            <p>
                <C k="rate-steers">The rate follows how much of the pool&rsquo;s reserve of that token is lent. Each period it takes one step: up while more than a set share is lent, down while less.</C>{" "}
                <C k="rate-step-size">A step is never more than a set part of the rate itself, and the rate stays between a floor and a ceiling.</C>{" "}
                <C k="rate-limit-up">While as much is lent as the market allows at all, the rate steps up every period.</C>
            </p>
            <Steer />
            <Rows id="rate-settings" head={["Setting", "At the tested settings"]} rows={[
                ["Where the rate begins", rateText(R.start) + " a year"],
                ["Floor and ceiling", `${rateText(R.floor, 1)} and ${rateText(R.ceiling, 0)} a year`],
                ["A step", `once every ${R.period / 3600 === 1 ? "hour" : R.period / 3600 + " hours"}, at most ${rateText(R.most, 0)} of the rate`],
                ["The share lent it steers toward", rateText(R.target, 1) + " of the pool's reserve"],
            ]} />

            <h2 id="dear">When the rate is high</h2>
            <p>
                <C k="rate-fast">Nothing holds the rate where it was when you borrowed. With {rateText(DEAR.lentPpm, 0)} of the pool lent it went from {rateText(R.start)} to {rateText(R.ceiling, 0)} a year in {Math.ceil(CLIMB.indexOf(R.ceiling) / 24)} days.</C>{" "}
                <C k="interest-alone">At {rateText(R.ceiling, 0)} a year a loan grows by {num(interest(100, R.ceiling, 86_400), 2)}% a day, and interest alone can bring a forced sale with the price standing still.</C>
            </p>
            <div className="worked">
                <p>Ann buys {btcText(LONG.out)} with {usdText(DEAR.own)} of her own and a loan of <b className="n">{usdText(DEAR.loan)}</b>, at {rateText(R.ceiling, 0)} a year.</p>
                <p>The first day costs her <b className="n">{num(interest(dear, R.ceiling, 86_400), 2)} USD</b>. The price does not move.</p>
                <p>After <b className="n">{days} days and {hours} hours</b> the first part is sold: {btcText(first.sold)}, paying back {usdText(first.repaid)}.</p>
            </div>

            <h2 id="paid">Who is paid</h2>
            <p>
                <C k="interest-to-pool">The pool is the lender, and the interest is the pool&rsquo;s: it raises what every pool share is worth, beside the fees.</C>{" "}
                <DocLink to="shares" />
            </p>
            <NotHere part="lending" />
            <p><C k="interest-quarter">Where resting orders lend as well, the exchange&rsquo;s rules give a quarter of the interest to the pool and the rest to the orders that lend.</C> <DocLink to="lending" /></p>

            <Fine>
                <li><C k="fp-settings">Where the rate begins, its floor and ceiling, its step and the share it steers toward are settings of a market. The figures on this page are from a market at the settings the exchange is tested at.</C></li>
                <li><C k="rate-fast">No rate is promised. What you pay tomorrow is not what you pay today.</C></li>
                <li><C k="liq-price">Interest moves your Liq. price toward the market every second you owe.</C></li>
                <li><C k="borrow-at-posting">A resting order from a margin account pays interest from the moment it is placed.</C></li>
            </Fine>
            <Next after="interest" />
        </>
    ); // prettier-ignore
}
