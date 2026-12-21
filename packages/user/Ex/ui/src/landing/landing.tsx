// THE LANDING PAGE: what the exchange opens at, for everyone, signed in or not. Loaded when the root is opened:
// nothing of it is in a market's page.
import { hooks } from "#hooks";

import { type Go, TopMarkets } from "../components/markets";
import { Link } from "../components/top";
import { DOCS } from "../docs/contents";
import { useArrive } from "../lib/arrive";
import { type Favs, home, rowsOf, top } from "../lib/markets";
import { useLive } from "../lib/use";
import { usePage } from "../view";
import "./landing.css";

export default function Landing({ part, moves, favs, go, listed }: { part: string | null; moves: number; favs: Favs; go: Go; listed: boolean }) {
    const page = usePage(), { markets, user } = page; // prettier-ignore
    useArrive(moves, "landing", part);
    // THE ONE WAY INTO TRADING: the market traded the most (where nothing says which, the first one made).
    const stats = useLive("stats", home.market_stats ? () => home.market_stats!(100, null) : null);
    const first = top(rowsOf(markets, stats), false)[0]?.market.id;
    return (
        <div id="landing">
            <section className="panel" id="pitch">
                <h1>An exchange that does not pool your funds</h1>
                {first !== undefined && <Link id="trade" className="primary" to={{ at: "market", market: first, side: null }}>Start trading</Link>}
            </section>
            <section id="markets" className="mkts" aria-labelledby="markets-h">
                <div className="shead">
                    <h2 id="markets-h">Top markets</h2>
                    {markets.length > 0 && <Link to={{ at: "markets" }} className="more">All markets</Link>}
                </div>
                {!listed ? null : markets.length ? (
                    <TopMarkets favs={favs} go={go} />
                ) : (
                    <div className="panel" id="nomarkets">
                        <div className="empty">
                            <svg viewBox="0 0 48 48" fill="none" stroke="currentColor" strokeWidth="2"><path d="M8 38h32M12 30l8-9 7 6 9-13" /></svg>
                            No markets
                            <button className="first" id="firstmarket" onClick={() => (user ? page.open({ kind: "new" }) : hooks.sign_in())}>{user ? "New market" : "Sign in"}</button>
                        </div>
                    </div>
                )}
            </section>
            <section id="how" aria-labelledby="how-h">
                <div className="shead"><h2 id="how-h">How it works</h2></div>
                <div className="doors">
                    {DOCS.map((d) => (
                        <Link key={d.name} to={{ at: "docs", doc: d.name, part: null }} className="panel door" data-door={d.name}>
                            <b>{d.title}</b>
                            <span>{d.line}</span>
                        </Link>
                    ))}
                </div>
            </section>
        </div>
    ); // prettier-ignore
}
