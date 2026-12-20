// THE MOCK'S HOOKS (vite.mock.config.mts, and the tests): the dummy, set up
// from the address.
//
//   ?show=empty | signedout | busy | expiring | unread | nowallet | waiting
//                                                 states a press does not reach (unread: the history cannot be read;
//                                                 nowallet: the wallet has not let this app read yet; waiting: an
//                                                 account with nothing, whose history has not answered yet)
//   ?index=behind | failed                        the person's own trades and payouts are not said until Refresh (the
//                                                 exchange has not said them; the read of them did not come)
//   ?markets=none | few                           a network with no market yet; with the four markets and no more
//                                                 (absent: 25 markets, a network that looks live: the markets home)
//   ?home=a | b                                   the markets home's two layouts (components/markets.tsx)
//   ?menu=open                                    the market menu, open
//   ?stage2=on                                    margin, lending and stops (dummy data)
//   ?show=position | risk                         (with stage2) something borrowed; near its limit
//   ?scheme=dark | light                          the person's setting; absent: Auto (the device's)
//   ?tick=off                                     the market stands still
//   ?market=1..  ?tab=chart|book|trades|order|account  ?view=price|depth|pool|rate
import type { Scheme } from "./hooks";
import { type Show, makeDummy } from "./hooks-dummy";

const query = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
const scheme = query.get("scheme");
const show = (query.get("show") ?? "") as Show;

export const hooks = makeDummy({
    show,
    stage2: query.get("stage2") === "on",
    markets: query.get("markets") === "none" ? "none" : query.get("markets") === "few" ? undefined : "many",
    scheme: scheme === "dark" || scheme === "light" ? (scheme as Scheme) : "auto",
    delay: 250,
    tick: query.get("tick") === "off" ? 0 : 3000,
    index: query.get("index") === "behind" ? "behind" : query.get("index") === "failed" ? "failed" : undefined,
});
// (For the walk: how often an older page of history was asked for.)
(globalThis as { exMock?: unknown }).exMock = hooks;
