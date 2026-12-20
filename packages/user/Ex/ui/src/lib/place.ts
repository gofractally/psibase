// WHERE THE PAGE IS, as its address says it: the markets home, or a market.
//
//   (nothing)  #markets              the home, as cards
//   #markets&list                    the home, as a list
//   #markets&tab=fav | all | pools | <token id>     its tab (a number: the markets priced in that token)
//   #market=3                        a market
//   #market=3&side=buy | sell        a market, with the order form on that side
//
// The place is what follows `#`: it is written as the person moves (a move between the home and a market is a step
// Back returns from; a tab of the home is not), and Home keeps it when it takes a tab over (src/main.tsx). The
// QUERY's `?market=3` still starts the page at a market, as it did before there was a home.
import type { MarketId, Side } from "../hooks";

/** `market` null: the home. `side`: the side the order form opens on (null: as it is). */
export type Place = { market: MarketId | null; side: Side | null };
/** How the home is shown: as a list or as cards, and its tab. */
export type HomeView = { list: boolean; tab: string };

const part = (text: string) => new URLSearchParams(text.replace(/^[#?]/, ""));
const here = () => (typeof location === "undefined" ? { hash: "", search: "" } : location);

export function readPlace(): Place {
    const hash = part(here().hash), query = part(here().search); // prettier-ignore
    // (An address with nothing after `#` is the home, unless its query names a market.)
    const named = hash.get("market") ?? (here().hash.length > 1 ? null : query.get("market"));
    const market = named !== null && /^\d+$/.test(named) ? Number(named) : null;
    const side = hash.get("side");
    return { market, side: market === null ? null : side === "sell" ? "SELL" : side === "buy" ? "BUY" : null };
}
export function readHome(): HomeView {
    const hash = part(here().hash);
    return { list: hash.has("list"), tab: hash.get("tab") ?? "all" };
}

const homeText = (view: HomeView) => "#markets" + (view.list ? "&list" : "") + (view.tab !== "all" ? "&tab=" + encodeURIComponent(view.tab) : "");
/** The home as it was last shown: where "All markets" returns to. */
let last: HomeView = { list: false, tab: "all" };

function write(text: string, step: boolean) {
    if (typeof history === "undefined" || here().hash === text) return;
    try {
        if (step) history.pushState(null, "", text);
        else history.replaceState(null, "", text);
    } catch {
        // (a page that may not write its address is where it is all the same)
    }
}
/** The person moved between the home and a market, or from one market to another. */
export const writePlace = (place: Place): void =>
    write(place.market === null ? homeText(last) : `#market=${place.market}` + (place.side ? "&side=" + place.side.toLowerCase() : ""), true);
/** The home is shown another way. */
export function writeHome(view: HomeView): void {
    last = view;
    write(homeText(view), false);
}
/** The home as "All markets" returns to it. */
export const lastHome = (): HomeView => last;
