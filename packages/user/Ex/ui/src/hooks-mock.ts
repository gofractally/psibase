// THE MOCK'S HOOKS (vite.mock.config.mts, and the tests): the dummy, set up
// from the address.
//
//   ?show=empty | signedout | busy | expiring | unread | nowallet   states a press does not reach (unread: the history
//                                                 cannot be read; nowallet: the wallet has not let this app read yet)
//   ?markets=none                                 a network with no market yet
//   ?stage2=on                                    the Stop order type, and every built part of stage 2 open in every market
//   ?open=margin,exit_queue,borrow,lend           the parts of stage 2 open in every market (none: stage 1's page)
//   ?open.2=margin                                the parts open in market 2, in place of `open`
//   ?scheme=dark | light                          the person's setting; absent: Auto (the device's)
//   ?tick=off                                     the market stands still
//   ?clock=still                                  the clock stands still too: time passes only when a test moves it
//   ?market=1..  ?tab=chart|book|trades|order|account  ?view=price|depth|pool|rate
import type { Scheme } from "./hooks";
import { type OpenPart, type Show, makeDummy } from "./hooks-dummy";

const query = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
const scheme = query.get("scheme");
const show = (query.get("show") ?? "") as Show;

const parts = (text: string): OpenPart[] => text.split(",").filter((p): p is OpenPart => ["margin", "borrow", "lend", "exit_queue"].includes(p));
const openIn: Record<number, OpenPart[]> = {};
for (const [name, value] of query) if (/^open\.\d+$/.test(name)) openIn[Number(name.slice(5))] = parts(value);

export const hooks = makeDummy({
    show,
    stage2: query.get("stage2") === "on",
    markets: query.get("markets") === "none" ? "none" : undefined,
    open: query.has("open") ? parts(query.get("open") ?? "") : undefined,
    openIn,
    scheme: scheme === "dark" || scheme === "light" ? (scheme as Scheme) : "auto",
    delay: 250,
    tick: query.get("tick") === "off" ? 0 : 3000,
    frozen: query.get("clock") === "still",
});
// (For the walk: how often an older page of history was asked for.)
(globalThis as { exMock?: unknown }).exMock = hooks;
