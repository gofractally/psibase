// THE MOCK'S HOOKS (vite.mock.config.mts, and the tests): the dummy, set up
// from the address.
//
//   ?show=empty | signedout | busy | expiring     states a press does not reach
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
    scheme: scheme === "dark" || scheme === "light" ? (scheme as Scheme) : "auto",
    delay: 250,
    // ?auto=off: no permission in advance; an order's time and a stop ask when they come
    auto: query.get("auto") !== "off",
    // ?state=needs-user: the wallet must ask before a token's first deposit
    needsUser: query.get("state") === "needs-user",
    tick: query.get("tick") === "off" ? 0 : 3000,
});
// (For the walk: how often an older page of history was asked for.)
(globalThis as { exMock?: unknown }).exMock = hooks;
