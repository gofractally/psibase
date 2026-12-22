// FEES: the one fee of a trade, who pays it and who is paid, how much it is and in which token, who sets it, what the
// exchange charges nothing for, and what margin adds. Every figure is lib/example.ts's.
import { FEE_MOST_PPM, FEE_PPM, LONG, PAID, POOL, SHORT, TURN } from "../lib/example";
import { Arrow, C, DocLink, Fig, Fine, Next, Node, NotHere, Say } from "./kit";
import { btcText, rateText, usdText } from "./say";

const RATE = rateText(Number(FEE_PPM), 1);

/** Where the payment of the docs' order of 1 BTC went: the pool's reserve, the resting orders, the pool's fees. */
const Where = () => (
    <Fig id="fig-where" h={262} keys={["you", "pool", "other"]} title="Where an order's payment goes"
        alt={`You buy ${btcText(TURN.want)} at the market and pay ${usdText(PAID.all)} in all. It goes three ways in one step. ${usdText(PAID.toReserve)} goes into the pool's reserve: the price of the ${btcText(PAID.fromPool)} the pool sold. ${usdText(PAID.toOrders)} is for the resting orders: their whole price for the ${btcText(PAID.fromOrders)} they sold, with no fee taken from it. ${usdText(PAID.fee)} is the fee, ${RATE} of all you paid: it goes to the pool and is kept beside its reserve.`}
        caption={<>The order of 1 BTC of the page on the pool and the order book. The one who takes pays the fee on all of it, also on the part that resting orders filled; they are paid their whole price, and the fee goes to the pool.</>}>
        <Node x={8} y={8} w={344} who="you" title="You pay" right={usdText(PAID.all)} />
        <path className="trunk" d="M26 54V228" />
        {[92, 160, 228].map((y) => <Arrow key={y} from={[26, y]} to={[50, y]} />)}
        <Node x={50} y={66} w={302} h={52} who="pool" title="The pool's reserve" right={usdText(PAID.toReserve)} lines={[`The price of the ${btcText(PAID.fromPool)} the pool sold.`]} />
        <Node x={50} y={134} w={302} h={52} who="other" title="Resting orders" right={usdText(PAID.toOrders)} lines={[`Their whole price for ${btcText(PAID.fromOrders)}: no fee.`]} />
        <Node x={50} y={202} w={302} h={52} who="pool" title="The pool's fees" right={usdText(PAID.fee)} lines={[`${RATE} of all you paid, kept beside the reserve.`]} />
    </Fig>
); // prettier-ignore

/** A purchase and a sale of 0.1 BTC with the pool: the fee is in the token handed over. */
const Sides = () => {
    const column = (x: number, head: string, hand: string, reserve: string, fee: string, get: string) => (
        <>
            <Say x={x} y={14} strong>{head}</Say>
            <Node x={x} y={22} w={170} h={50} who="you" title="You hand over" lines={[hand]} />
            <Arrow from={[x + 30, 72]} to={[x + 30, 98]} who="you" />
            <Node x={x} y={98} w={170} h={64} who="pool" title="The pool" lines={[`To its reserve: ${reserve}`, `To its fees: ${fee}`]} />
            <Arrow from={[x + 30, 162]} to={[x + 30, 188]} who="pool" />
            <Node x={x} y={188} w={170} h={50} who="you" title="You receive" lines={[get]} />
        </>
    );
    return (
        <Fig id="fig-side" h={246} keys={["you", "pool"]} title="The fee is in the token you hand over"
            alt={`Two trades with the pool. Buying ${btcText(LONG.out)}: you hand over ${usdText(LONG.total)}; ${usdText(LONG.pays)} of it, the price, goes into the pool's reserve and ${usdText(LONG.fee)}, the fee, to the pool's fees; you receive ${btcText(LONG.out)}. Selling ${btcText(SHORT.sold)}: you hand over ${btcText(SHORT.total)}; ${btcText(SHORT.sold)} of it goes into the pool's reserve and ${btcText(SHORT.fee)}, the fee, to the pool's fees; you receive ${usdText(SHORT.gets)}.`}
            caption={<>Buying, the fee is USD on top of the price. Selling, it is BTC on top of what you sell. Either way it is {RATE} of all you handed over.</>}>
            {column(6, `Buying ${btcText(LONG.out)}`, usdText(LONG.total), usdText(LONG.pays), usdText(LONG.fee), btcText(LONG.out))}
            {column(184, `Selling ${btcText(SHORT.sold)}`, btcText(SHORT.total), btcText(SHORT.sold), btcText(SHORT.fee), usdText(SHORT.gets))}
        </Fig>
    ); // prettier-ignore
};

export function Fees() {
    return (
        <>
            <p className="lead">
                <C k="maker-free">A trade pays one fee: the market&rsquo;s. The order that takes pays it; an order that rested and was filled pays nothing.</C>{" "}
                <C k="fee-to-pool">All of it goes to the market&rsquo;s pool, also for the part that resting orders filled.</C>{" "}
                The figures on this page are of one market: BTC against USD, with a pool of {btcText(POOL.base)} and {usdText(POOL.quote, 0)} and a fee of {RATE}.
            </p>
            <Where />

            <h2 id="much">How much, and in which token</h2>
            <p>
                <C k="fee-of">The fee is the market&rsquo;s rate of all you hand over, the fee included, rounded up to the token&rsquo;s smallest unit.</C>{" "}
                <C k="fee-token">A purchase pays it in the token it pays with, on top of the price. A sale pays it in the token it sells, on top of what is sold.</C>
            </p>
            <Sides />
            <p>
                <C k="fee-form">The order form says the fee before you send, with the market&rsquo;s rate beside it.</C>
            </p>

            <h2 id="paid">Who is paid</h2>
            <p>
                <C k="fee-beside">The pool keeps the fees beside its reserve, so a fee does not move the price. They are for those who hold the pool&rsquo;s shares: a share&rsquo;s part of them is paid when it leaves the pool.</C>{" "}
                <DocLink to="shares" />
            </p>

            <h2 id="set">Who sets the fee</h2>
            <p>
                <C k="fee-set">Whoever makes a market sets its fee then.</C>{" "}
                <C k="fee-max">It can be anything from nothing to {rateText(Number(FEE_MOST_PPM), 0)}.</C>{" "}
                <C k="fee-fixed">As the exchange is built, nothing changes a market&rsquo;s fee after that.</C>{" "}
                <C k="fee-per-market">The same two tokens can have a market at each fee: each is a market of its own, with its own pool and its own orders.</C>
            </p>

            <h2 id="free">What the exchange charges nothing for</h2>
            <ul id="free-list">
                <li><C k="maker-free"><b>Resting an order.</b> Nothing when it is placed, nothing when it is filled.</C></li>
                <li><C k="cancel-free"><b>Cancelling an order.</b> What still backed it comes back whole.</C></li>
                <li><C k="collect-free"><b>Collecting what an order sold for.</b> Nothing is taken from it.</C></li>
                <li><C k="wallet-free"><b>Depositing and withdrawing.</b> Both are your wallet&rsquo;s own transfers.</C></li>
                <li><C k="enter-both"><b>Entering the pool with both tokens in its proportion.</b> Nothing is converted.</C> <C k="enter-fee">With one token, the part converted pays the market&rsquo;s fee.</C></li>
                <li><C k="exit-free"><b>Leaving the pool.</b> Your shares&rsquo; part is paid, rounded down, and nothing else is taken.</C></li>
                <li><C k="create-free"><b>Making a market.</b> Its first reserves become its pool and your shares.</C></li>
            </ul>
            <p>
                <C k="network-fuel">Every transaction you send also uses your account&rsquo;s fuel, which the network meters for the transaction&rsquo;s size, its computing and the storage it takes. That is the network&rsquo;s charge, not a fee of the exchange, and the exchange receives none of it.</C>
            </p>

            <h2 id="margin">What margin adds</h2>
            <NotHere part="margin">The next paragraph says what a margin trade can cost beside the fee, where margin is switched on.</NotHere>
            <p>
                <C k="interest-rate">What you borrow pays interest at the market&rsquo;s rate, written as an APR. The rate moves, and you pay it for as long as you owe.</C>{" "}
                <C k="sale-charge">A forced sale pays the market&rsquo;s fee and a small charge on top, both to the pool.</C>{" "}
                <C k="surcharge">The pool charges more than the market&rsquo;s fee for its part of a trade that takes its price away from its average price, and for a trade back just after a forced sale. The form shows that surcharge under the fee before you send. Resting orders&rsquo; fills carry none.</C>{" "}
                <C k="move-free">Moving funds between your spot balance and a margin account costs nothing.</C>{" "}
                <DocLink to="interest" />
            </p>

            <Fine>
                <li><C k="rounding">Every rounding is against the one who trades: what you pay is rounded up, what you receive is rounded down.</C></li>
                <li><C k="fee-least">In a market with a fee, a trade&rsquo;s fee is never less than the token&rsquo;s smallest unit, however small the trade.</C></li>
                <li><C k="fee-traded">What an order did not trade pays no fee.</C></li>
                <li><C k="fee-beside">Fees are not paid out as they come in: they stay beside the reserve until a share leaves.</C></li>
            </Fine>
            <Next after="fees" />
        </>
    ); // prettier-ignore
}
