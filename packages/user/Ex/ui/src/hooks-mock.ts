// THE MOCK'S HOOKS (vite.mock.config.mts, and the tests): the dummy, set up
// from the address.
//
//   ?show=empty | signedout | busy | held | expiring | unread | nowallet | waiting | norows
//                                                 states a press does not reach (busy: the node sends no events;
//                                                 held: the host holds this app's updates until the next action,
//                                                 and says so; unread: the history cannot be read; nowallet: the
//                                                 wallet has not let this app read yet; waiting: an account with
//                                                 nothing, whose history has not answered yet; norows: the wallet
//                                                 could not say the person's rows, until Refresh; with
//                                                 ?wallet=unread it cannot say its own list of the person's tokens
//                                                 either, as the plugin answers on a network)
//   ?index=behind | failed                        the person's own trades and payouts are not said until Refresh (the
//                                                 exchange has not said them; the read of them did not come)
//   ?markets=none                                 a network with no market yet
//   ?markets=alike                                one market more that reads as the first does (BTC/USD) and is another
//   ?markets=twin                                 one market more of the first market's two tokens, at another fee
//   ?stage2=on                                    lending, stops and the pool's exit over 24 h (dummy data); no margin
//   ?stops=on                                     the Stop order type of Spot and the person's stops, by their own flag
//                                                 (with ?flags=network: a network's flags and this one)
//   ?background=off | no                          the person's switch for what the exchange sends by itself is off as
//                                                 the page is drawn: an order's time and a stop ask. off: at "Send
//                                                 without asking" the played person allows; no: they say no
//   ?elsewhere=on                                 one stop more among the person's stops, that waits on another device
//                                                 of theirs (where stops are on)
//   ?tight=on                                     one open order more, in the market of the short names "BTCS" and
//                                                 "USD27": the wide list of open orders has no room for both whole
//   ?margin=none | empty | small | long | edge | risk | short | waiting | stops | covered | both | wide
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
//                                                 of stage 2): the page as a network draws it, over the same figures
//   ?tokens=long                                  the margin market's two tokens go by names at their limit (a short
//                                                 name of 8 characters; a long label of the person's own, cut with
//                                                 "…"): for the layout check
//   ?tokens=longest                               both of them by labels of the person's own, each longer than names
//                                                 are shown
//   ?scheme=dark | light                          the person's setting; absent: Auto (the device's)
//   ?tick=off | <milliseconds>                    the market stands still; or trades at that pace (once a second where
//                                                 nothing is said; never faster than five times a second)
//   ?slow=<milliseconds>                          what the page asks of an order is answered that much later (how a
//                                                 price typed reads, what the order would do, the most of the tab),
//                                                 each answer in its turn: the time between asking and the answer,
//                                                 which on a network is the plugin's, made long enough to be looked at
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
//   THE VIEW (lib/address.ts: on a network too, and written by the page at every move)
//   ?market=1..  ?tab=chart|book|trades|order|account  ?atab=orders|positions|balances|lending|history|pool
//   ?view=price|depth|pool  ?form=margin|spot (absent: Spot; with ?margin= and the mock-up's own flags, Margin)
import type { Live, Scheme, Undecided } from "./hooks";
import { MARGIN_SHOWS, type MarginShow, type Show, makeDummy, pace } from "./hooks-dummy";

const query = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
const scheme = query.get("scheme");
const show = (query.get("show") ?? "") as Show;
const margin = MARGIN_SHOWS.find((m) => m === query.get("margin")) as MarginShow | undefined;

// (texts as they come: what the wallet's question came back as on a node, and a made-up one for the other kinds)
const ASKED = "needs-user: tokens c8c6aa01f3: Wallet needs your OK: @ex wants to move 0.00197838 ex.#5.";
const HOW = ["closed", "busy", "blocked", "cannot-show"];
const failing = (kind: string | null): { refused: string; undecided?: Undecided } | undefined =>
    !kind ? undefined : HOW.includes(kind) ? { refused: ASKED, undecided: kind as Undecided } : kind === "needs-user" ? { refused: ASKED } : kind === "declined" ? { refused: "declined" } : { refused: `${kind}: request 41 of alice42 at node-7` };

export const hooks = makeDummy({
    show,
    ...(query.get("wallet") === "unread" ? { wallet: "unread" as const } : {}),
    stage2: query.get("stage2") === "on",
    stops: query.get("stops") === "on",
    ...(query.get("background") === "off" ? { background: "off" as const } : query.get("background") === "no" ? { background: "no" as const } : {}),
    elsewhere: query.get("elsewhere") === "on",
    tight: query.get("tight") === "on",
    network: query.get("flags") === "network",
    margin,
    tokens: query.get("tokens") === "long" ? "long" : query.get("tokens") === "longest" ? "longest" : undefined,
    markets: query.get("markets") === "none" ? "none" : query.get("markets") === "alike" ? "alike" : query.get("markets") === "twin" ? "twin" : undefined,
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
// `?slow`: THE ANSWERS ABOUT AN ORDER COME LATE, each by so many milliseconds and in the order they were given. (An
// answer to a question the page has closed by then is not said.) For the walk, `late`: how many answers of each kind
// were given to be said, and how many have been said: more given than said, and one is on its way.
const slow = /^\d+$/.test(query.get("slow") ?? "") ? Math.min(5000, Number(query.get("slow"))) : 0;
const late = { given: { price: 0, quote: 0, most: 0 }, said: { price: 0, quote: 0, most: 0 } };
const later = <A extends unknown[], T>(kind: keyof typeof late.given, ask: (...asked: A) => Live<T>) => (...asked: A): Live<T> => (handler) => {
    let closed = false;
    const stop = ask(...asked)((value, stamp) => {
        late.given[kind] += 1;
        setTimeout(() => {
            late.said[kind] += 1;
            if (!closed) handler(value, stamp);
        }, slow);
    });
    return () => {
        closed = true;
        stop();
    };
}; // prettier-ignore
if (slow) {
    hooks.parse_price = later("price", hooks.parse_price);
    hooks.quote = later("quote", hooks.quote);
    if (hooks.order_most) hooks.order_most = later("most", hooks.order_most);
}
// THE MOST OF AN ORDER IS ASKED AT A PRESS AND NEVER KEPT OPEN. For the walk, `most`: how many questions for it stand
// open now (`open`), and how many were opened since the page was drawn (`opened`). While the form merely stands in
// view none is open; a press of Max or of a part opens one, which is closed at its first answer.
const most = { open: 0, opened: 0 };
if (hooks.order_most) {
    const ask = hooks.order_most;
    hooks.order_most = (...asked) => (handler) => {
        let closed = false;
        most.open += 1;
        most.opened += 1;
        const stop = ask(...asked)(handler);
        return () => {
            if (!closed) most.open -= 1;
            closed = true;
            stop();
        };
    };
}
// (For the walk: how often an older page of history was asked for; `late`, above; and `most`.)
(globalThis as { exMock?: unknown }).exMock = Object.assign(hooks, { late, most });
