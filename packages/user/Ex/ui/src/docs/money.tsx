// WHERE YOUR MONEY IS: the first page of the docs.
import { Arrow, C, DocLink, Fig, Fine, Next, Node, NotHere, Rows, Say } from "./kit";

/** The map: every place a person's money can be at this exchange, and who can take it out of each. */
export const MoneyMap = () => (
    <Fig id="fig-map" h={522} keys={["you", "held", "pool"]} title="Where your money is"
        alt="A map of six places. Your wallet is outside the exchange. Your spot balance is an account in your name that you can empty yourself. From it, money goes to four places the exchange alone pays out of: an open order, waiting at its price with the other orders at that price; what an order sold for, waiting to be collected; the pool, for which you hold pool shares; and a margin account in your name, which is one way."
        caption="Your wallet and your spot balance are yours to move. What you put to work is in the exchange's hands until the work is done: an order filled or cancelled, the proceeds collected, the pool left, the margin account emptied.">
        <Node x={8} y={8} w={344} h={50} who="you" title="Your wallet" lines={["Not at the exchange."]} mark="You" />
        <Arrow from={[150, 58]} to={[150, 96]} label="Deposit" at="left" />
        <Arrow from={[210, 96]} to={[210, 58]} label="Withdraw" at="right" />
        <Node x={8} y={96} w={344} h={64} who="you" title="Spot balance" lines={["An account in your name.", "You can empty it yourself."]} mark="You" />
        <path className="trunk" d="M26 160V485" />
        {[202, 285, 368, 451].map((y) => <Arrow key={y} from={[26, y]} to={[50, y]} />)}
        <Node x={50} y={170} w={302} h={64} who="held" title="In an open order" lines={["Waits at the order's price, with", "the other orders at that price."]} mark="Exchange" />
        <Node x={50} y={253} w={302} h={64} who="held" title="Waiting to collect" lines={["What your order sold for,", "until you press Collect."]} mark="Exchange" />
        <Node x={50} y={336} w={302} h={64} who="pool" title="In the pool" lines={["Pooled by your choice. You hold", "pool shares for it."]} mark="Exchange" />
        <Node x={50} y={419} w={302} h={64} who="you" title="Margin account" lines={["In your name, one way: you pay in,", "only the exchange pays out."]} mark="Exchange" />
        <Say x={8} y={508} small>The tag says who can take it out.</Say>
    </Fig>
); // prettier-ignore

/** One account for all, against an account for each. */
const Apart = () => (
    <Fig id="fig-apart" h={218} keys={["you", "other", "held"]} title="One account for all, or one for each"
        alt="Two pictures side by side. On the left, an ordinary exchange: one account holds everybody's money together, and the exchange's own books say how much of it is whose. On the right, this exchange: your balance, and every other person's, is an account of its own; the exchange holds only what stands in open orders, margin accounts and the pool."
        caption="On the left a mistake in anybody's figure, or an exchange that stops, reaches the one account everybody shares. On the right there is no shared account behind the balances.">
        <Say x={90} y={16} mid strong>An ordinary exchange</Say>
        <rect className="frame" x={8} y={26} width={164} height={166} rx="10" />
        <Say x={90} y={46} mid small>one account for everybody,</Say>
        <Say x={90} y={60} mid small>held by the exchange</Say>
        {[0, 1, 2, 3, 4, 5].map((i) => <rect key={i} className={"chip who-" + (i === 1 ? "you" : "other")} x={22 + (i % 3) * 46} y={72 + Math.floor(i / 3) * 34} width={40} height={26} rx="5" />)}
        <Say x={90} y={154} mid small>its books say whose is whose</Say>
        <path className="rulerow" d="M30 166h120M30 174h120M30 182h84" />
        <Say x={270} y={16} mid strong>Here</Say>
        <Node x={188} y={26} w={164} h={30} who="you" title="Your balance" />
        <Node x={188} y={62} w={164} h={30} who="other" title="Her balance" />
        <Node x={188} y={98} w={164} h={30} who="other" title="His balance" />
        <Node x={188} y={142} w={164} h={50} who="held" title="The exchange holds" lines={["orders, margin, the pool"]} />
        <Say x={270} y={210} mid small>an account each</Say>
    </Fig>
); // prettier-ignore

const Held = () => <C k="stop-held">Stays where it is until the exchange works again.</C>;

export function Money() {
    return (
        <>
            <p className="lead">
                On most exchanges your balance is a line in the exchange&rsquo;s own books, and the money sits in one account with everybody else&rsquo;s.{" "}
                <C k="spot-own">Here your balance is an account of its own, in your name, in the network&rsquo;s token service.</C>{" "}
                <C k="spot-withdraw">You can empty it yourself at any time, and the exchange is not asked.</C>{" "}
                Only what you put to work is in the exchange&rsquo;s hands, and only until that work is done.
            </p>
            <MoneyMap />

            <h2 id="wallet">Your wallet</h2>
            <p><C k="wallet">Tokens in your wallet are not at the exchange. A deposit is a transfer you approve in the wallet; nothing at the exchange can start one for you.</C></p>

            <h2 id="spot">Your spot balance</h2>
            <p>
                The spot balance is what you trade with. <C k="spot-pays">An order or a pool entry is paid from it inside the order you send, and what the exchange pays you comes back into it.</C>{" "}
                <C k="spot-not-collateral">Nothing in it is collateral: no forced sale, charge or interest of a margin account can take from it.</C>
            </p>
            <Apart />

            <h2 id="order">In an open order</h2>
            <p>
                <C k="order-backing">When an order of yours rests in the book, what backs it leaves your spot balance and waits at the order&rsquo;s price, together with the other orders at that price. Only the exchange moves it from there: to the buyer when the order trades, back to your spot balance when you cancel.</C>
            </p>
            <p><C k="proceeds">What the order sold for does not arrive by itself. It waits in the market&rsquo;s account until you press Collect, or until you cancel the order, which collects too.</C></p>

            <h2 id="pool">In the pool</h2>
            <p>
                <C k="pool-pooled">The pool is pooled, and that is its point: what you pay in joins the market&rsquo;s reserve of both tokens, and you hold pool shares for it, a token on your own balance.</C>{" "}
                <C k="shares-token">The shares can be withdrawn and sent like any other token. Turning them back into the two tokens is done by the exchange.</C>
            </p>

            <h2 id="margin">In a margin account</h2>
            <NotHere part="margin" />
            <p>
                <C k="margin-own">Each market has a margin account in your name, apart from your spot balance. It is one way: you pay in, and only the exchange pays out.</C>{" "}
                <C k="margin-out">It pays out to your spot balance or to your wallet when you ask, as long as what stays is still at least 1.25 times what you owe.</C>{" "}
                <C k="margin-not-pooled">What stands behind a loan stays in that account; it is never put together with other people&rsquo;s.</C>{" "}
                While you owe nothing, what is in it is simply your funds. Once you owe, it is your collateral.
            </p>

            <h2 id="who">Who can take it out</h2>
            <Rows id="who-table" head={["Where", "Who can take it out", "If the exchange stopped working"]} rows={[
                ["Wallet", "You.", "Nothing changes."],
                ["Spot balance", <C key="a" k="who-spot">You, by a transfer of your own. The exchange too, and its code takes only what an order of yours spends.</C>, <C key="b" k="stop-spot">You can still withdraw: the withdrawal does not ask the exchange.</C>],
                ["Open order", "The exchange only: to the buyer, or back to you when you cancel.", <Held key="b" />],
                ["Waiting to collect", "The exchange only: to you, when you collect.", <Held key="b" />],
                ["The pool", "The exchange only, for trades and for those who leave. Your pool shares: you.", <Held key="b" />],
                ["Margin account", "The exchange only: to you when you ask and the loan allows it.", <Held key="b" />],
            ]} />

            <Fine>
                <li><C k="fp-keeper">The token service lets the exchange, as keeper of your spot account, take from it at any time. That it takes only what your own order spends is the exchange&rsquo;s own code, not a rule of the token service. So the protection is against an exchange that stops and against mistakes in other people&rsquo;s balances. It is not protection against a fault in the exchange&rsquo;s own code.</C></li>
                <li><C k="fp-three">Three things are in the exchange&rsquo;s hands while they last: what backs an open order, what an order sold for until you collect it, and everything in a margin account, also the part no loan needs.</C></li>
                <li><C k="fp-issuer">A market is made only of tokens whose issuer has given up taking them back, freezing them and cancelling them.</C> <DocLink to="issuer" /></li>
                <li><C k="fp-margin-per-market">Margin accounts are per market: what is in one does not stand behind a loan in another.</C></li>
            </Fine>
            <Next after="money" />
        </>
    ); // prettier-ignore
}
