// THE MOCK'S HOOKS (vite.mock.config.mts, and the tests): the dummy, set up
// from the address.
//
//   ?show=empty | signedout | busy | expiring | unread | nowallet | waiting | norows
//                                                 states a press does not reach (unread: the history cannot be read;
//                                                 nowallet: the wallet has not let this app read yet; waiting: an
//                                                 account with nothing, whose history has not answered yet; norows:
//                                                 the wallet could not say the person's rows, until Refresh; with
//                                                 ?wallet=unread it cannot say its own list of the person's tokens
//                                                 either, as the plugin answers on a network)
//   ?index=behind | failed                        the person's own trades and payouts are not said until Refresh (the
//                                                 exchange has not said them; the read of them did not come)
//   ?markets=none                                 a network with no market yet
//   ?markets=alike                                one market more that reads as the first does (BTC/USD) and is another
//   ?markets=twin                                 one market more of the first market's two tokens, at another fee
//   ?markets=few                                  the six sample markets and no more (absent: those and 21 more, a
//                                                 network that looks live: the landing page's cards, the list of all)
//   ?markets=late                                 the list of markets does not answer: the page as it stands on a
//                                                 network until the list has come
//   ?markets=failed                               the list of markets could not be read (it is not an empty one);
//                                                 Refresh reads it
//   ?session=late                                 it is not known yet who is signed in (on a network: the plugin is
//                                                 being started, and no list comes before it is up)
//   (the place, after `#`: lib/place.ts)          #home the landing page (also: nothing), #markets the list of all,
//                                                 #market=1 a market, #docs and #doc=<name> the docs
//   ?stage2=on                                    margin, lending and stops (dummy data)
//   ?show=position | risk                         (with stage2) something borrowed; near its limit
//   ?margin=none | empty | small | long | edge | risk | short | waiting | stops | covered | both
//                                                 the margin form, the Positions tab and their sheets (turns stage2 on;
//                                                 the form opens on Margin), and the state of the person's margin
//                                                 account in BTC/USD (hooks-dummy.ts `MarginShow`). With it:
//                                                 ?side=buy|sell ?type=limit|market|stop ?price= ?amount=<n>|max fill
//                                                 the form; ?v=1: the other way a limit that cannot wait was drawn
//                                                 (the button offers the take profit; where nothing is said Max
//                                                 ends at the free part and a line names Take profit)
//                                                 ?guide=level: where the account owes, the guide to the margin
//                                                 level's bar is open as the page is drawn ("How to read this")
//   ?flags=network                                the flags a network has (margin where the market's is open, nothing
//                                                 of stage 2): the page as a network draws it, over the same figures.
//                                                 As on a network, nothing answers the cards' 24 hours or keeps a
//                                                 star (hooks.ts, part 5): the cards are drawn of the list alone
//   ?tokens=long                                  the margin market's two tokens go by names at their limit (a short
//                                                 name of 8 characters; a long label of the person's own, cut with
//                                                 "…"): for the layout check
//   ?scheme=dark | light                          the person's setting; absent: Auto (the device's)
//   ?tick=off | <milliseconds>                    the market stands still; or trades at that pace (once a second where
//                                                 nothing is said; never faster than five times a second)
//   ?candles=<n>                                  the sample markets are young: so many candles of history each
//   ?fail=<kind>                                  every press that sends something fails, in that way: a kind of the
//                                                 plugin library (declined, needs-user, host, unknown-outcome, lost,
//                                                 out-of-fuel, ...), or how the wallet's question ended with no answer
//                                                 (closed | busy | blocked | cannot-show)
//   ?unread=<kind>                                what an order would do cannot be read: what fails the read names that
//                                                 kind of the plugin library (lost, too-slow, ...; any other word, as
//                                                 "plain", is no kind)
//   ?answers=late                                 the order in which a node says its answers: every open query again
//                                                 as it stands at a press, and what the press changed after its receipt
//   ?answers=busy                                 another's transaction stands before every press in its block: under
//                                                 that block every open query is first said as it stood, and what the
//                                                 press changed after its receipt
//                                                 (always: a second after an applied press the chain's next block is
//                                                 played, nothing in it, and every open query is said again under it)
//   ?receipt=noblock                              the receipts name no block (a host that says none)
//   ?sheet=transfer                               with ?margin=: the Transfer dialog of the margin account, open, set
//                                                 as one of its entries sets it (app.tsx): ?dir=in|out (into the
//                                                 account, or out of it) ?place=wallet|spot ?token=<id>
//   ?market=1..  (a market's page; without it and with no place after `#`, the landing page)
//   ?tab=chart|book|trades|order|account  ?view=price|depth|pool|rate
import type { ExHooks, HomeHooks, Market, Scheme, Undecided, Unread } from "./hooks";
import { MARGIN_SHOWS, type MarginShow, type Show, makeDummy, pace } from "./hooks-dummy";

const query = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
const scheme = query.get("scheme");
const show = (query.get("show") ?? "") as Show;
const margin = MARGIN_SHOWS.find((m) => m === query.get("margin")) as MarginShow | undefined;
const which = query.get("markets");

// (texts as they come: what the wallet's question came back as on a node, and a made-up one for the other kinds)
const ASKED = "needs-user: tokens c8c6aa01f3: Wallet needs your OK: @ex wants to move 0.00197838 ex.#5.";
const HOW = ["closed", "busy", "blocked", "cannot-show"];
const failing = (kind: string | null): { refused: string; undecided?: Undecided } | undefined =>
    !kind ? undefined : HOW.includes(kind) ? { refused: ASKED, undecided: kind as Undecided } : kind === "needs-user" ? { refused: ASKED } : kind === "declined" ? { refused: "declined" } : { refused: `${kind}: request 41 of alice42 at node-7` };

export const hooks = makeDummy({
    show,
    ...(query.get("wallet") === "unread" ? { wallet: "unread" as const } : {}),
    stage2: query.get("stage2") === "on",
    network: query.get("flags") === "network",
    margin,
    tokens: query.get("tokens") === "long" ? "long" : undefined,
    markets: which === "none" || which === "alike" || which === "twin" ? which : which === "few" ? undefined : "many",
    scheme: scheme === "dark" || scheme === "light" ? (scheme as Scheme) : "auto",
    delay: 250,
    tick: pace(query.get("tick")),
    index: query.get("index") === "behind" ? "behind" : query.get("index") === "failed" ? "failed" : undefined,
    ...(/^\d+$/.test(query.get("candles") ?? "") ? { candles: Number(query.get("candles")) } : {}),
    fail: failing(query.get("fail")),
    ...(query.get("unread") ? { unread: `${query.get("unread")}: request 41 of alice42 at node-7` } : {}),
    ...(query.get("answers") === "late" ? { answers: "late" as const } : query.get("answers") === "busy" ? { answers: "busy" as const } : {}),
    next: 1000,
    ...(query.get("receipt") === "noblock" ? { receipt: "noblock" as const } : {}),
});
// (?flags=network: what the live hooks do not answer is not answered here)
if (query.get("flags") === "network") for (const k of ["market_stats", "favourites", "set_favourite"] as const) delete (hooks as Partial<HomeHooks>)[k];
// (?markets=late: the list is asked for and never answered; nor is it while nobody has said who is signed in)
if (which === "late" || query.get("session") === "late") hooks.markets = () => () => () => undefined;
// (?session=late: who is signed in is not said, only that it is not known yet)
if (query.get("session") === "late")
    hooks.session = (handler) => {
        handler({ user: null, starting: true });
        return () => undefined;
    };
// (?markets=failed: the read of the list failed, in words written for a log; a press of Refresh reads it)
if (which === "failed") {
    const list = hooks.markets.bind(hooks), refresh = hooks.refresh.bind(hooks); // prettier-ignore
    let failed = true;
    const waiting = new Set<() => void>();
    (hooks as ExHooks).markets = (first, after) => (handler: (value: Market[] | Unread) => void) => {
        let stop = () => {};
        const read = () => void (stop = list(first, after)(handler));
        if (failed) {
            waiting.add(read);
            handler({ unread: "lost: request 41 of alice42 at node-7" });
        } else read();
        return () => {
            waiting.delete(read);
            stop();
        };
    };
    hooks.refresh = () => {
        failed = false;
        for (const read of waiting) read();
        waiting.clear();
        refresh();
    };
}
// (For the walk: how often an older page of history was asked for.)
(globalThis as { exMock?: unknown }).exMock = hooks;
