// A MARKET'S STAR: the mark of a favourite, on a card, in a row of the list of all markets and in the menu of
// favourites under a market's name. The person's favourites are the markets they starred and, by themselves, the
// markets in which they have something (lib/markets.ts `Favs`).
import type { MarketId } from "../hooks";
import { type Favs, home } from "../lib/markets";
import "../star.css";

export const STAR = "M12 3.4l2.65 5.45 6 .82-4.37 4.2 1.07 5.93L12 16.98 6.65 19.8l1.07-5.93-4.37-4.2 6-.82z";

/**
 * A market's star. One that is a favourite by itself (the person has orders, shares or a position there) keeps it:
 * the reason is beside it. Drawn only where the build keeps favourites (`home.favourites`): a star that could not be
 * kept is not offered.
 */
export function Star({ market, favs }: { market: MarketId; favs: Favs }) {
    const why = favs.auto.get(market), on = !!why || favs.stars.includes(market); // prettier-ignore
    if (!home.favourites) return null;
    return (
        <button className="star" aria-pressed={on} aria-label={on ? "Favourite" : "Add to favourites"} disabled={!!why} title={why} onClick={(e) => { e.stopPropagation(); favs.toggle(market); }}>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d={STAR} /></svg>
            {why && <svg className="lock" viewBox="0 0 12 12" aria-hidden="true"><path className="bow" d="M3.9 5.6V4.1a2.1 2.1 0 014.2 0v1.5" /><rect x="2.4" y="5.4" width="7.2" height="5.2" rx="1.3" /></svg>}
        </button>
    ); // prettier-ignore
}
