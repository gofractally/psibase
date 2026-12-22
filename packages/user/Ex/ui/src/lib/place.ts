// WHERE THE PAGE IS, as its address says it. The exchange opens at its LANDING PAGE; a market, the list of all
// markets and every page of the docs have an address of their own.
//
//   (nothing)  #home                 the landing page
//   #home&at=<section>               the landing page, at one of its sections (markets, who, different, how, questions, limits)
//   #markets                         all markets, as cards
//   #markets&list                    all markets, as a list
//   #markets&tab=fav | all | pools | <token id>     its tab (a number: the markets priced in that token)
//   #market=3                        a market
//   #market=3&side=buy | sell        a market, with the order form on that side
//   #docs                            the docs' contents
//   #doc=<name>                      one page of the docs (the names: docs/contents.ts)
//   #doc=<name>&at=<part>            that page, at one of its parts
//
// The place is what follows `#`: it is written as the person moves (every move from one place to another is a step
// Back returns from; a tab of the list of markets is not), and Home keeps it when it takes a tab over (src/main.tsx).
// The QUERY's `?market=3` starts the page at a market where nothing follows `#`.
import type { MarketId, Side } from "../hooks";

/** `market`: its id. `side`: the side the order form opens on (null: as it is). `doc`: a page's name (null: the contents). `at`: a part of the page to bring into view. */
export type Place =
    | { at: "landing"; part: string | null }
    | { at: "markets" }
    | { at: "market"; market: MarketId; side: Side | null }
    | { at: "docs"; doc: string | null; part: string | null };
/** How the list of all markets is shown: as a list or as cards, and its tab. */
export type HomeView = { list: boolean; tab: string };

export const LANDING: Place = { at: "landing", part: null };
/** A place that is somebody's: a market, and the list of them. (The landing page and the docs are everyone's.) */
export const forSomebody = (place: Place): boolean => place.at === "market" || place.at === "markets";
const part = (text: string) => new URLSearchParams(text.replace(/^[#?]/, ""));
const here = () => (typeof location === "undefined" ? { hash: "", search: "" } : location);
const NAME = /^[a-z0-9-]{1,40}$/;
const named = (text: string | null): string | null => (text !== null && NAME.test(text) ? text : null);

export function readPlace(): Place {
    const hash = part(here().hash), query = part(here().search), bare = here().hash.length <= 1; // prettier-ignore
    if (hash.has("docs")) return { at: "docs", doc: null, part: null };
    if (hash.has("doc")) return { at: "docs", doc: named(hash.get("doc")), part: named(hash.get("at")) };
    if (hash.has("markets")) return { at: "markets" };
    // (An address with nothing after `#` is the landing page, unless its query names a market.)
    const id = hash.get("market") ?? (bare ? query.get("market") : null);
    if (id !== null && /^\d+$/.test(id)) {
        const side = hash.get("side");
        return { at: "market", market: Number(id), side: side === "sell" ? "SELL" : side === "buy" ? "BUY" : null };
    }
    return { at: "landing", part: named(hash.get("at")) };
}
export function readHome(): HomeView {
    const hash = part(here().hash);
    return { list: hash.has("list"), tab: hash.get("tab") ?? "all" };
}

const homeText = (view: HomeView) => "#markets" + (view.list ? "&list" : "") + (view.tab !== "all" ? "&tab=" + encodeURIComponent(view.tab) : "");
/** The list of all markets as it was last shown: where "All markets" returns to. */
let last: HomeView = { list: false, tab: "all" };

/** A place as its address says it: what follows `#`, the `#` with it. */
export function placeText(place: Place): string {
    if (place.at === "market") return `#market=${place.market}` + (place.side ? "&side=" + place.side.toLowerCase() : "");
    if (place.at === "markets") return homeText(last);
    if (place.at === "docs") return place.doc === null ? "#docs" : `#doc=${place.doc}` + (place.part ? "&at=" + place.part : "");
    return "#home" + (place.part ? "&at=" + place.part : "");
}
/** Whether two places are the same place (the side a market's form opens on, and a part of a page, are not places of their own). */
export const samePlace = (a: Place, b: Place): boolean =>
    a.at === b.at && (a.at !== "market" || a.market === (b as typeof a).market) && (a.at !== "docs" || a.doc === (b as typeof a).doc);

function write(text: string, step: boolean) {
    if (typeof history === "undefined" || here().hash === text) return;
    try {
        if (step) history.pushState(null, "", text);
        else history.replaceState(null, "", text);
    } catch {
        // (a page that may not write its address is where it is all the same)
    }
}
/** The person moved from one place to another: a step Back returns from. */
export const writePlace = (place: Place): void => write(placeText(place), true);
/** The list of all markets is shown another way. */
export function writeHome(view: HomeView): void {
    last = view;
    write(homeText(view), false);
}
