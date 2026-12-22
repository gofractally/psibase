// WHICH VIEW IS SHOWN IS SAID BY THE ADDRESS, and by nothing else (the rule for every app: the address selects the view,
// a move writes the address, Back is what it is in any tab).
//
//   ?market=<id>                                            the market shown (absent: the network's first)
//   ?tab=chart|book|trades|order|account                    the section shown where the page is narrow (absent: chart)
//   ?atab=orders|positions|balances|lending|history|pool    the account's tab (absent: orders)
//   ?view=price|depth|pool                                  what the chart shows (absent: price)
//   ?form=margin|spot                                       the order form (absent: Spot, or what the hooks open on)
//
// A PERSON'S MOVE (a market chosen, a tab, Spot or Margin; and where their press took them: the open orders after an
// order that rests, the market they have just made) writes the address AND ADDS AN ENTRY to the tab's history
// (`history.pushState`): Back returns to where they were. Back and Forward are heard (`popstate`) and the address is
// read again; the page is not loaded again. A CORRECTION OF THE SAME PLACE writes the address in place
// (`history.replaceState`) and adds none: the address named what is not there (a market the network has not, a tab it
// does not offer, Margin where margin is closed) and the page shows the nearest thing that is.
// WHAT IS TYPED IN A FORM IS NO PLACE, and writes nothing. NOR IS A DIALOG, open or not: it is a question a person
// answers or leaves, and Back into a transfer half filled in would be a trap. An address may ASK for one (`sheet=`,
// app.tsx): the ask is taken out of the address as the dialog opens, so that the address says the view again.
// Every other key of the address is left as it stands (the sample page's own switches).
//
// UNDER HOME'S DOCK the common library hears each of these calls and tells Home, whose address follows. All it asks of
// a page is what is done here, with the library as it is and as it will be when the dock makes the tab's entries
// itself: the browser's own history is used as in any tab; nothing is kept in an entry's `state` (a place is loaded by
// its address alone); and nothing is written while the page is being told a place (in the `popstate` listener).
// A BROWSER MAY REFUSE A WRITE (WebKit: the hundred-and-first in thirty seconds; a page opened from a file, in some):
// the view changes all the same, and the address is behind until the next write. One write a move; none while typing.
import { useCallback, useEffect, useRef, useState } from "react";
import type { AccountTab } from "../components/account";
import type { ChartMode } from "../components/market";
import type { MarketId, Mode } from "../hooks";

export type NarrowTab = "chart" | "book" | "trades" | "order" | "account";
/** `market` null: the network's first. `form` null: the address does not say. */
export type View = { market: MarketId | null; ntab: NarrowTab; atab: AccountTab; chart: ChartMode; form: Mode | null };

const NTABS: readonly NarrowTab[] = ["chart", "book", "trades", "order", "account"];
const ATABS: readonly AccountTab[] = ["orders", "positions", "balances", "lending", "history", "pool"];
const CHARTS: readonly ChartMode[] = ["price", "depth", "pool"];
const oneOf = <T extends string>(v: string | null, all: readonly T[], or: T): T => (all.includes(v as T) ? (v as T) : or);

/** The view an address's query names. What it does not name, or names as nothing that is, is the usual. */
export function viewOf(search: string): View {
    const q = new URLSearchParams(search), market = q.get("market") ?? "", form = q.get("form"); // prettier-ignore
    return {
        market: /^\d+$/.test(market) ? Number(market) : null,
        ntab: oneOf(q.get("tab"), NTABS, "chart"),
        atab: oneOf(q.get("atab"), ATABS, "orders"),
        chart: oneOf(q.get("view"), CHARTS, "price"),
        form: form === "margin" ? "MARGIN" : form === "spot" ? "SPOT" : null,
    };
}

/**
 * The query that names `view`: `search` with the view's five keys written anew (one at its usual value is left out)
 * and every other key as it stands, but for those named in `drop`.
 */
export function searchOf(search: string, view: View, drop: readonly string[] = []): string {
    const q = new URLSearchParams(search);
    const put = (key: string, value: string | null) => (value === null ? q.delete(key) : q.set(key, value));
    for (const key of drop) q.delete(key);
    put("market", view.market === null ? null : String(view.market));
    put("tab", view.ntab === "chart" ? null : view.ntab);
    put("atab", view.atab === "orders" ? null : view.atab);
    put("view", view.chart === "price" ? null : view.chart);
    put("form", view.form === null ? null : view.form === "MARGIN" ? "margin" : "spot");
    const text = q.toString();
    return text ? `?${text}` : "";
}

const same = (a: View, b: View) => a.market === b.market && a.ntab === b.ntab && a.atab === b.atab && a.chart === b.chart && a.form === b.form;

/**
 * THE VIEW THE ADDRESS NAMES, and the two ways it changes. `go`: a person's move, which adds an entry (a move to where
 * the page already is adds none). `correct`: the same place, said truly, which adds none; `drop`: keys taken out of
 * the address with it (an ask that was met). Both take the part of the view that changes.
 */
export function useView(): { view: View; go: (to: Partial<View>) => void; correct: (to: Partial<View>, drop?: readonly string[]) => void } {
    const [view, setView] = useState(() => viewOf(location.search));
    // (What the page shows now, for a move made before the page is drawn again; it is the address's, but where a write was refused.)
    const now = useRef(view);
    const show = useCallback((next: View) => {
        if (same(now.current, next)) return;
        now.current = next;
        setView(next);
    }, []);
    useEffect(() => {
        // Back or Forward: the address is the place, read again. Nothing is written here.
        const told = () => show(viewOf(location.search));
        window.addEventListener("popstate", told);
        return () => window.removeEventListener("popstate", told);
    }, [show]);
    const write = useCallback(
        (how: "pushState" | "replaceState", to: Partial<View>, drop: readonly string[] = []) => {
            const next = { ...now.current, ...to }, search = searchOf(location.search, next, drop); // prettier-ignore
            if (search !== location.search) {
                try {
                    history[how](null, "", `${location.pathname}${search}${location.hash}`);
                } catch {
                    // Refused by the browser: the view changes all the same (the header).
                }
            }
            show(next);
        },
        [show],
    );
    const go = useCallback((to: Partial<View>) => write("pushState", to), [write]);
    const correct = useCallback((to: Partial<View>, drop?: readonly string[]) => write("replaceState", to, drop), [write]);
    return { view, go, correct };
}
