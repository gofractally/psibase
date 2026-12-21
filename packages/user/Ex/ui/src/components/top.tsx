// THE EXCHANGE'S NAME, AND THE BAR OF ITS OWN PLACES. The name (its mark and the word) stands at the top left of every
// place of the app and leads to the landing page: in a market it is the first thing of the market's strip; on the
// landing page, the list of all markets and the docs it opens their bar. Nothing here is Home's: Home's own bar,
// above the app's frame, is not touched.
import type { AnchorHTMLAttributes, MouseEvent, ReactNode } from "react";

import { LANDING, type Place, placeText } from "../lib/place";
import { usePage } from "../view";

/**
 * A way to another place of the app: a link with that place's own address (it opens in another tab as any link does),
 * which a plain press follows on the page itself.
 */
export function Link({ to, children, ...rest }: { to: Place; children: ReactNode } & Omit<AnchorHTMLAttributes<HTMLAnchorElement>, "href">) {
    const page = usePage();
    const press = (e: MouseEvent<HTMLAnchorElement>) => {
        rest.onClick?.(e);
        if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
        e.preventDefault();
        page.to(to);
    };
    return <a {...rest} href={placeText(to)} onClick={press}>{children}</a>; // prettier-ignore
}

/** The exchange's mark: the app's own icon. */
export const Mark = () => (
    <svg className="mark" viewBox="0 0 32 32" aria-hidden="true">
        <rect width="32" height="32" rx="9" />
        <path d="M8 22l5-7 4 4 7-10" />
    </svg>
);
/** The exchange's name: from every place of the app it leads to the landing page. */
export const Brand = () => (
    <Link to={LANDING} id="brand" title="Exchange: the front page">
        <Mark />
        <b>Exchange</b>
    </Link>
);

/** The bar of the places that are not a market: the name, and the ways to the markets and to the docs. */
export function TopBar({ place }: { place: Place }) {
    return (
        <div className="panel" id="top">
            <Brand />
            <nav aria-label="Exchange">
                <Link to={{ at: "markets" }} aria-current={place.at === "markets" ? "page" : undefined}>Markets</Link>
                <Link to={{ at: "docs", doc: null, part: null }} aria-current={place.at === "docs" ? "page" : undefined}>How it works</Link>
            </nav>
        </div>
    ); // prettier-ignore
}
