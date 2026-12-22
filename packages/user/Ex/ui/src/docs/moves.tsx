// HOW MONEY MOVES: in and out, a trade with the pool, orders that rest and are filled, an order on a loan.
// Every figure is lib/example.ts's.
import { FALL, FEE_PPM, LEVEL, LONG, POOL, TESTED, price } from "../lib/example";
import { Arrow, C, DocLink, Fig, Fine, Next, Node, NotHere } from "./kit";
import { btcText, priceText, rateText, usdText } from "./say";

/** Wallet, spot balance, margin account: the four movements between them. */
const InOut = () => (
    <Fig id="fig-inout" h={246} keys={["you"]} title="In and out"
        alt={`Three boxes one under the other: your wallet, your spot balance, your margin account. Deposit goes from the wallet to the spot balance and Withdraw back. To margin goes from the spot balance to the margin account. Take out goes back; while the account owes, only as long as it keeps a margin level of ${TESTED.open}x.`}
        caption="Deposit and Withdraw are transfers of your own. Into a margin account is a movement you send; out of it the exchange pays, and while you owe only what the loan does not need.">
        <Node x={8} y={8} w={344} h={50} who="you" title="Your wallet" lines={["Not at the exchange."]} mark="You" />
        <Arrow from={[120, 58]} to={[120, 98]} label="Deposit" at="left" />
        <Arrow from={[216, 98]} to={[216, 58]} label="Withdraw" at="right" />
        <Node x={8} y={98} w={344} h={50} who="you" title="Spot balance" lines={["Yours to trade with and to withdraw."]} mark="You" />
        <Arrow from={[120, 148]} to={[120, 188]} label="To margin" at="left" />
        <Arrow from={[216, 188]} to={[216, 148]} label="Take out" sub={`on a loan: ${TESTED.open}x stays`} at="right" />
        <Node x={8} y={188} w={344} h={50} who="you" title="Margin account" lines={["One for each market. Paid out by the exchange."]} mark="Exchange" />
    </Fig>
); // prettier-ignore

/** A purchase the pool fills: the price and the fee go to the pool, the token comes back. */
const Take = () => (
    <Fig id="fig-take" h={226} keys={["you", "pool"]} title="A market order filled by the pool"
        alt={`You buy ${btcText(LONG.out)} at the market. Three movements in one step: ${usdText(LONG.pays)}, the price, goes from your spot balance to the pool; ${usdText(LONG.fee)}, the fee, goes to the pool as well; ${btcText(LONG.out)} comes from the pool to your spot balance. The pool held ${btcText(POOL.base)} and ${usdText(POOL.quote, 0)} before, and ${btcText(LONG.after.base)} and ${usdText(LONG.after.quote)} after.`}
        caption={<>The price and the fee leave together and the BTC arrives, in one step. The pool&rsquo;s price was {priceText(price(POOL))} before and {priceText(FALL[0])} after, so on average you paid {priceText(LONG.entry)} for 1 BTC.</>}>
        <Node x={8} y={8} w={344} h={50} who="you" title="Your spot balance" lines={[`You buy ${btcText(LONG.out)} at the market.`]} />
        <Arrow from={[58, 58]} to={[58, 150]} n={1} label={usdText(LONG.pays)} sub="the price" who="you" />
        <Arrow from={[180, 58]} to={[180, 150]} n={2} label={usdText(LONG.fee)} sub="the fee" who="you" />
        <Arrow from={[288, 150]} to={[288, 58]} n={3} label={btcText(LONG.out)} who="pool" />
        <Node x={8} y={150} w={344} h={64} who="pool" title="The pool" lines={[`Before: ${btcText(POOL.base)} and ${usdText(POOL.quote, 0)}`, `After: ${btcText(LONG.after.base)} and ${usdText(LONG.after.quote)}`]} />
    </Fig>
); // prettier-ignore

/** Two orders at one price, a buyer who takes half of what they offer, and what each collects. */
const Level = () => {
    const left = (all: bigint, sold: bigint) => btcText(all - sold);
    // (the two orders' sizes as parts of ten)
    const parts = (mine: bigint) => String((mine * 10n) / (LEVEL.bea + LEVEL.dan)), mine = parts(LEVEL.bea), dans = parts(LEVEL.dan); // prettier-ignore
    return (
        <Fig id="fig-share" h={452} keys={["you", "other", "held", "pool"]} title="Orders at one price share a fill"
            alt={`Your order sells ${btcText(LEVEL.bea)} and Dan's sells ${btcText(LEVEL.dan)}, both at ${priceText(LEVEL.price)}. The exchange holds them together at that price. A buyer takes ${btcText(LEVEL.taken)} of them: the BTC goes to the buyer, the buyer pays ${usdText(LEVEL.pays)} into the market's account, where it waits to be collected, and a fee of ${usdText(LEVEL.fee)} to the pool. You collect ${usdText(LEVEL.toBea)} and Dan collects ${usdText(LEVEL.toDan)}: ${mine} parts and ${dans} parts of 10. ${left(LEVEL.bea, LEVEL.soldBea)} of yours and ${left(LEVEL.dan, LEVEL.soldDan)} of Dan's still rest.`}
            caption={`The fill is shared by size, not by who came first: you offered ${mine} parts of 10 and are paid ${mine} parts of 10. The buyer paid the fee; you and Dan paid none.`}>
            <Node x={8} y={8} w={166} h={50} who="you" title="Your order" lines={[`sells ${btcText(LEVEL.bea)}`]} />
            <Node x={186} y={8} w={166} h={50} who="other" title="Dan's order" lines={[`sells ${btcText(LEVEL.dan)}`]} />
            <Arrow from={[91, 58]} to={[91, 94]} />
            <Arrow from={[269, 58]} to={[269, 94]} />
            <Node x={8} y={94} w={344} h={64} who="held" title={`Resting at ${priceText(LEVEL.price)}`} lines={[`${btcText(LEVEL.bea + LEVEL.dan)} together: ${mine} parts of 10 yours,`, `${dans} parts Dan's.`]} mark="Exchange" />
            <Arrow from={[269, 158]} to={[269, 202]} n={1} label={btcText(LEVEL.taken)} />
            <Node x={8} y={202} w={150} h={50} who="pool" title="The pool" lines={[`the fee: ${usdText(LEVEL.fee)}`]} />
            <Node x={186} y={202} w={166} h={50} who="other" title="A buyer" lines={[`takes ${btcText(LEVEL.taken)}`]} />
            <Arrow from={[186, 227]} to={[158, 227]} n={3} />
            <Arrow from={[230, 252]} to={[230, 300]} n={2} label={usdText(LEVEL.pays)} />
            <Node x={8} y={300} w={344} h={50} who="held" title="Waiting to collect" lines={["in the market's account, until you press Collect"]} mark="Exchange" />
            <Arrow from={[70, 350]} to={[70, 396]} n={4} label={usdText(LEVEL.toBea)} who="you" />
            <Arrow from={[236, 350]} to={[236, 396]} n={4} label={usdText(LEVEL.toDan)} />
            <Node x={8} y={396} w={166} h={50} who="you" title="You collect" lines={[`${left(LEVEL.bea, LEVEL.soldBea)} still rests`]} />
            <Node x={186} y={396} w={166} h={50} who="other" title="Dan collects" lines={[`${left(LEVEL.dan, LEVEL.soldDan)} still rests`]} />
        </Fig>
    ); // prettier-ignore
};

/** A purchase on a loan: the pool lends into the margin account, the account pays, what is bought stays in it. */
export const Loan = () => (
    <Fig id="fig-loan" h={242} keys={["you", "owed", "pool"]} title="An order on a loan"
        alt={`Your margin account holds ${usdText(LONG.own)} of your own. You buy ${btcText(LONG.out)}, which costs ${usdText(LONG.total)} with the fee. Three movements in one step: the pool lends ${usdText(LONG.loan)} into your margin account; the account pays the pool ${usdText(LONG.total)}; ${btcText(LONG.out)} comes from the pool into the margin account and stays there. After it the account holds ${btcText(LONG.out)} and owes ${usdText(LONG.loan)}.`}
        caption={<>The loan is made, spent and backed in one step. What you bought does not go to your spot balance: it stays in the margin account, behind the loan.</>}>
        <Node x={8} y={8} w={344} h={64} who="you" title="Your margin account" lines={[`Before: ${usdText(LONG.own)} of your own.`, `After: ${btcText(LONG.out)}, and you owe ${usdText(LONG.loan)}.`]} mark="Exchange" />
        <Arrow from={[48, 170]} to={[48, 72]} n={1} label={usdText(LONG.loan)} sub="borrowed" who="owed" />
        <Arrow from={[172, 72]} to={[172, 170]} n={2} label={usdText(LONG.total)} sub="price and fee" who="you" />
        <Arrow from={[292, 170]} to={[292, 72]} n={3} label={btcText(LONG.out)} who="pool" />
        <Node x={8} y={170} w={344} h={50} who="pool" title="The pool" lines={["lends, and sells you the BTC"]} />
    </Fig>
); // prettier-ignore

export function Moves() {
    return (
        <>
            <p className="lead">
                Money at the exchange moves in a handful of ways. <C k="moves-transfers">Each of them is a transfer between accounts in the network&rsquo;s token service</C>, so each can be drawn as what leaves one place and arrives in another. The figures on this page are of one market: BTC against USD, with a pool of {btcText(POOL.base)} and {usdText(POOL.quote, 0)} and a fee of {rateText(Number(FEE_PPM), 1)}.
            </p>
            <InOut />

            <h2 id="inout">In and out</h2>
            <p>
                <C k="wallet">A deposit is a transfer you approve in your wallet.</C> <C k="spot-withdraw">A withdrawal from your spot balance is a transfer of your own as well, and the exchange is not asked.</C>
            </p>
            <p>
                <C k="to-margin">A margin account is paid from your spot balance, or straight from the wallet.</C>{" "}
                <C k="margin-out">It pays out to either when you ask. While it owes, it pays out only as long as it keeps a margin level of {TESTED.open}x.</C>
            </p>

            <h2 id="trade">A trade with the pool</h2>
            <p>
                <C k="take-pool">A market order that the pool fills pays the pool and is handed what it bought in the same step.</C>{" "}
                <C k="pool-price-moves">The pool&rsquo;s price moves as it trades: each further bit you buy costs a little more than the one before.</C>{" "}
                <C k="maker-free">You pay the market&rsquo;s fee on top of the price.</C>{" "}
                <C k="fee-beside">The fee goes to the pool and is kept beside its reserve, for those who hold the pool&rsquo;s shares; it does not move the price.</C>
            </p>
            <Take />

            <h2 id="rest">An order that rests, and is filled</h2>
            <p>
                <C k="order-backing">An order that does not trade at once rests in the book: what backs it leaves your spot balance and waits at the order&rsquo;s price, with the other orders at that price.</C>{" "}
                <C k="pro-rata">When somebody trades at that price, the fill is shared among all the orders there by their size.</C>{" "}
                <C k="proceeds">What the taker paid waits in the market&rsquo;s account, and Collect brings your part of it to your spot balance.</C>
            </p>
            <Level />
            <p><C k="one-market">An order large enough is filled by the pool and by resting orders in turn, whichever offers the better price for the next bit.</C> <DocLink to="pool" /></p>

            <h2 id="loan">An order on a loan</h2>
            <NotHere part="margin" />
            <p>
                <C k="margin-borrow">An order sent from a margin account that costs more than the account holds borrows the rest from the pool, in the same step.</C>{" "}
                <C k="bought-stays">What it buys lands in the margin account and stays there as collateral.</C>{" "}
                <C k="no-bare-borrow">There is no way to borrow by itself: a loan is always part of an order.</C>
            </p>
            <Loan />
            <p>
                <C k="borrow-at-posting">A limit order from a margin account borrows when it is placed, not when it is filled: you owe, and interest runs, from that moment.</C>{" "}
                <C k="repay-by-trade">A loan is paid back by the opposite trade, or by paying what is owed into the margin account: what comes in pays the loan first.</C>{" "}
                <DocLink to="margin" />
            </p>

            <h2 id="lender">An order that lends</h2>
            <NotHere part="lending" />
            <p><C k="lend-order">By the exchange&rsquo;s rules a resting order can lend as well, by your choice, order by order.</C> <DocLink to="lending" /></p>

            <Fine>
                <li><C k="rounding">Amounts are rounded to the token&rsquo;s smallest unit, and never in favour of the one who acts: what you pay is rounded up, what you are paid is rounded down. A resting order&rsquo;s part of a fill is rounded down as well, and the last order at that price to collect is paid what the rounding left.</C></li>
                <li><C k="proceeds">Nothing collects for you. What an order sold for waits until you press Collect or cancel the order.</C></li>
                <li><C k="borrow-at-posting">A resting order from a margin account costs interest while it waits, filled or not.</C></li>
                <li><C k="surcharge">Where margin is on, the pool charges more than the market&rsquo;s fee for its part of a trade that takes its price away from its average price, and for a trade back just after a forced sale. The form shows that surcharge under the fee before you send. Resting orders&rsquo; fills carry none.</C></li>
                <li><C k="ref-small">An order smaller than the market&rsquo;s smallest order is refused.</C> <C k="ref-nothing">A refused order moves nothing.</C></li>
            </Fine>
            <Next after="moves" />
        </>
    ); // prettier-ignore
}
