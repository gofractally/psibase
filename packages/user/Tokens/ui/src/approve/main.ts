// The wallet's approval page: a view of the wallet's client plugin. See
// approve.html. It reads one request by the id in the address, shows it,
// and tells the plugin what the user decided. What it shows changes when
// the plugin says it changed, never from a press's own return.
//
// The words and the rules are in ./ask.ts (pure, tested); this file draws.
import {
    type ClientPluginState,
    account,
    clientPlugin,
    dock,
} from "@psibase/common-lib";

import { framed, leaveTo } from "../lib/host";
import {
    type Asking,
    type Requested,
    type Screen,
    type Words,
    approveLabel,
    askWords,
    asker,
    backAddress,
    balanceText,
    historyWords,
    isNoRequest,
    headingWords,
    isAcceptAsk,
    isReadAsk,
    labelOf,
    mayApprove,
    mayDraw,
    notOpenAs,
    meaningWords,
    minutesLeft,
    readDecidedWords,
    requestId,
    requestUser,
    screenFor,
    sender,
    settleLeft,
    siteOf,
    standingLabel,
    standingOffer,
    standingWords,
    switchFirst,
} from "./ask";

// (In a frame this page is a question's sheet: approve.html ends it shortly after its last line.)
if (framed()) document.documentElement.dataset.framed = "";

type Page = {
    first: number | null;
    after: string | null;
    last: number | null;
    before: string | null;
};
type TokenInfo = { id: number; precision: number; symbol: string; issuer?: string; unrecallable?: boolean; unfreezable?: boolean };
type BalanceLine = { token: TokenInfo; amount: string };
type Methods = {
    /**
     * One request by its id, for the account the wallet is open as. An id
     * nothing can be shown under here is the failure `no-request`.
     */
    request: { args: { id: string }; result: Requested };
    /** The user's decision; answers the path to go back to on the asking app's site. */
    decide: { args: { id: string; allow: boolean }; result: { back: string } };
    /** Approves, and gives a standing permission with these limits. See STANDING_FROM_THIS_PAGE. */
    decide_standing: {
        args: { id: string; each: string; total: string; days: number };
        result: { back: string };
    };
    token: { args: { id: number }; result: TokenInfo | null };
    balances: {
        args: { page: Page };
        result: { edges: { node: BalanceLine }[] };
    };
};
type Events = {
    /** A request appeared or changed state (also when it is found expired). */
    decisions_changed: Record<string, never>;
    balance_changed: { balance: BalanceLine };
};

// THE CAUTION ("Read the name before you approve ... anyone can make an
// account with a name close to one you know"). The owner's rule as it
// stands: it is shown for a request that is NOT known (a link with nothing
// behind it), and a request this page shows is always a known one, so it is
// off here. Whether it is also shown on the FIRST approval a user ever
// gives an app on a device is a question that is with the owner; that is
// what this switch is for. The plugin says which approval is the first
// (`first_time`); this page never works it out.
const CAUTION_ON_FIRST_APPROVAL = false;

// THE STANDING PERMISSION. An app may ask, with a payment, to make the like
// in future without asking (`standing`: the limits it proposes). Off: the
// page says that it was asked and that it is not given here, and approves
// the one payment. The owner: "the last step is the settings to remember..
// until that process is ready the plugin simply asks user every time". On
// (the step that brings those settings turns it on): the proposal is shown
// with a second button that gives it as proposed. Limits of the user's own
// choosing belong to that step too; nothing here offers them.
const STANDING_FROM_THIS_PAGE = false;

const plugin = clientPlugin<Methods, Events>();
const id = requestId(window.location.search);
// The account the asking app ran as: a hint for the switch, nothing more.
const hinted = requestUser(window.location.search);
const host = window.location.host;
/** This page's app, as its host names it: the wallet. */
const service = window.location.hostname.split(".")[0];

const $ = <T extends HTMLElement>(name: string) =>
    document.getElementById(name) as T;
const why = (e: unknown) => (e as Error)?.message ?? String(e);

/**
 * An account name as the page shows one: the `@` mark and the one style
 * every account name has, whole and never broken across lines. Only for
 * names the program writes; what a user or an app wrote (a memo) is text.
 */
const accountName = (account: string): HTMLElement => {
    const made = document.createElement("span");
    made.className = "account-name";
    made.dataset.account = account;
    made.textContent = `@${account}`;
    return made;
};
const acct = (account: string) => ({ account });

/** Writes a sentence into an element, each account name as a name. */
const put = (element: HTMLElement, words: Words) => {
    element.replaceChildren(
        ...words.map((word) =>
            typeof word === "string" ? word : accountName(word.account),
        ),
    );
};
/** The same, hiding the element when there is nothing to say. */
const show = (name: string, words?: Words) => {
    const element = $(name);
    element.hidden = !words || words.length === 0;
    put(element, words ?? []);
};

let state: ClientPluginState = plugin.state();
let asked: Asking | null = null;
// The account the wallet was open as when `asked` was read: whose request
// the page shows. A decision is given as that account and no other
// (gofractally/psibase#2390): the wallet may have been entered as another
// since, in another tab, and this page not told yet.
let askedAs = "";
let have: { balance?: string; precision?: number } = {};
let pressing = false;
const now = () => Date.now() / 1000;
const screenOf = (ask: Asking | null): Screen =>
    screenFor(ask, state.user || null, now());

// ------------------------------------------------------------- drawing

// WHEN APPROVE IS LIVE (the rule and its reason: ask.ts, mayApprove). Not
// for a moment after the request comes on screen, nor after the page comes
// back into view or regains focus; never while it is not visible. One
// clock for all of it: the page's own, which does not jump.
const clock = () => performance.now();
/** When the request now on screen came on screen; null while none is. */
let shownAt: number | null = null;
/** When the page last came into view or regained focus. */
let focusedAt = clock();
let settling: number | undefined;
const approvable = () =>
    mayApprove(
        clock(),
        shownAt,
        focusedAt,
        // (Shown to the person: the dock's word under the dock, where this
        // page's document says "visible" also while the app it is on top
        // of is behind another; the document's own at the wallet's host.)
        dock.visible(),
    );

const only = (section: "wait" | "decide" | "other") => {
    for (const name of ["wait", "decide", "other"])
        $(name).hidden = name !== section;
    // A request that leaves the screen and comes back starts its moment again.
    if (section !== "decide") shownAt = null;
};

/** A screen with a title, a few words and at most two ways on. */
const other = (
    title: Words,
    text: Words,
    act?: { label: string; run: () => void },
    link?: { label: string; href: string },
    note: Words = [],
) => {
    only("other");
    put($("other-title"), title);
    put($("other-text"), text);
    put($("other-note"), note);
    const button = $<HTMLButtonElement>("other-act");
    button.hidden = !act;
    if (act) {
        button.textContent = act.label;
        button.onclick = act.run;
    }
    const anchor = $<HTMLAnchorElement>("other-link");
    anchor.hidden = !link;
    if (link) {
        anchor.textContent = link.label;
        anchor.href = link.href;
        anchor.className = act ? "button" : "button primary";
    }
};

const walletLink = { label: "Open the wallet", href: "/" };

const drawDecide = (ask: Asking) => {
    only("decide");
    if (shownAt === null) shownAt = clock();
    const me = state.user;
    $("heading").textContent = headingWords(ask);
    put($("asker"), [acct(asker(ask))]);
    const via = sender(ask);
    show(
        "through",
        via ? ["The request reached the wallet through ", acct(via), "."] : [],
    );
    put($("asks"), askWords(ask, me));
    put($("meaning"), meaningWords(ask, me));
    // A memo is what the asking app wrote: shown as it is, never as a name.
    show("memo", ask.memo ? [`It says: “${ask.memo}”`] : []);
    const left = balanceText(ask, me, have.balance, have.precision);
    show("left", left ? [left.text] : []);
    $("left").className = left && !left.enough ? "bad" : "";
    put($("history"), historyWords(ask));
    const offered = STANDING_FROM_THIS_PAGE && !!ask.standing;
    show("standing", offered ? standingOffer(ask) : standingWords(ask));
    show(
        "caution",
        CAUTION_ON_FIRST_APPROVAL && ask.first_time
            ? [
                  "Read the name before you approve: ",
                  acct(asker(ask)),
                  ". Anyone can make an account with a name close to one you know.",
              ]
            : [],
    );
    const approve = $<HTMLButtonElement>("approve");
    approve.textContent = approveLabel(ask);
    approve.disabled = pressing || (!!left && !left.enough) || !approvable();
    // Drawn again when the moment is over, so that the button comes alive.
    window.clearTimeout(settling);
    const wait = settleLeft(clock(), shownAt, focusedAt);
    if (wait > 0)
        settling = window.setTimeout(() => {
            if (asked && !$("decide").hidden) drawDecide(asked);
        }, wait + 20);
    const also = $<HTMLButtonElement>("approve-also");
    also.hidden = !offered;
    also.textContent = offered ? standingLabel(ask) : "";
    also.disabled = approve.disabled;
    $<HTMLButtonElement>("decline").disabled = pressing;
    const minutes = minutesLeft(ask, now());
    $("time").textContent =
        minutes <= 1
            ? "This request can be decided for less than a minute more."
            : `This request can be decided for ${minutes} more minutes.`;
};

const drawOver = (ask: Asking, how: "approved" | "declined" | "expired") => {
    const app = asker(ask);
    const back = backAddress(ask.back, app, host);
    const backLink = {
        label: `Back to @${app}`,
        href: back ?? siteOf(app, host),
    };
    if (how === "approved")
        return other(
            ["You approved this"],
            askWords(ask, state.user),
            undefined,
            backLink,
        );
    if (how === "declined")
        return other(
            ["You declined this"],
            [isAcceptAsk(ask) ? "You do not hold it. " : "Nothing was moved. ", acct(app), " was told."],
            undefined,
            backLink,
        );
    return other(
        ["This request has expired"],
        [isAcceptAsk(ask) ? "Nothing changed. Go back to " : "Nothing was moved. Go back to ", acct(app), " and ask again."],
        undefined,
        backLink,
    );
};

const draw = (screen: Screen) => {
    switch (screen.kind) {
        case "decide":
            return drawDecide(screen.ask);
        case "over":
            return drawOver(screen.ask, screen.how);
        case "another-user": {
            // Nothing of the request is shown, and nothing is decided, under
            // another account. A switch is the user's own press.
            const { askedOf, openAs } = screen;
            const openNow: Words = openAs
                ? ["The wallet is open as ", acct(openAs), "."]
                : ["The wallet is not open as anybody."];
            // An account this device does not know as the wallet's is not
            // named from a link: the user picks in the ordinary chooser.
            if (!askedOf)
                return other(
                    ["This request was made as another account"],
                    [
                        ...openNow,
                        " Open the wallet as the account you were using in the app that sent you.",
                    ],
                    {
                        label: "Choose the account",
                        run: () => void account.switchTo(),
                    },
                    undefined,
                    [
                        "The wallet stays open as that account afterwards, in every tab.",
                    ],
                );
            return other(
                ["This request was made as ", acct(askedOf)],
                openNow,
                {
                    label: openAs
                        ? `Switch the wallet to @${askedOf}`
                        : `Open the wallet as @${askedOf}`,
                    run: () => void account.switchTo(askedOf),
                },
                undefined,
                [
                    "The wallet stays open as ",
                    acct(askedOf),
                    " afterwards, in every tab.",
                ],
            );
        }
        case "unsupported":
            return other(
                ["This request cannot be shown here"],
                [
                    acct(screen.app),
                    " asked the wallet for something this page does not know how to show. Nothing was approved.",
                ],
                undefined,
                walletLink,
            );
        case "unknown":
            return other(
                ["This request is not known here"],
                [
                    "It may have been used already, have expired, have been withdrawn, or have been made as another account or in another browser. Go back to the app that sent you and ask again.",
                ],
                undefined,
                walletLink,
            );
    }
};

const drawWho = () => {
    const who = $("who");
    if (state.status === "starting") who.textContent = "Connecting";
    else if (state.user) put(who, [acct(state.user)]);
    else who.textContent = "Not signed in";
};

// -------------------------------------------------------------- reading

const FIRST: Page = { first: 100, after: null, last: null, before: null };

/** What the user has of the token, for "what is left". Nothing if it cannot be had. */
const readBalance = async (ask: Requested) => {
    try {
        const [token, mine] = await Promise.all([
            plugin.call("token", { id: ask.token }),
            plugin.call("balances", { page: FIRST }),
        ]);
        const line = mine.edges.find(
            (edge) => edge.node.token.id === ask.token,
        )?.node;
        have = {
            precision: token?.precision,
            balance: line?.amount ?? (token ? "0" : undefined),
        };
    } catch {
        have = {};
    }
};

/**
 * A record with the label of its token. A token the plugin cannot name is
 * called by its number: the amount is the record's either way.
 */
const labelled = async (record: Requested): Promise<Asking> => {
    const token = await plugin
        .call("token", { id: record.token })
        .catch(() => null);
    // (What the wallet's own plugin read of the token; what it left out is not guessed.)
    const facts = token?.issuer ? { issuer: token.issuer, unrecallable: token.unrecallable === true, unfreezable: token.unfreezable === true } : undefined;
    return { ...record, label: labelOf(token, record.token), facts };
};

let reading = 0;
// The page shows what the user just decided about a READ GRANT. The plugin
// keeps that answer and not the request, and says `decisions_changed`: read
// again then, the request is gone, and "This request is not known here"
// took the place of "You allowed this" a moment after the press (seen in a
// browser: Exchange e2e/grant.mjs, G4). What the user decided stays on the
// page until the wallet is another account's.
let decidedHere = false;
/**
 * Who THIS PAGE'S OWN HOST says the session is for: the account, `null`
 * for nobody, `undefined` where it could not be asked. Asked of the node
 * each time, never kept: the session is a cookie this page cannot read.
 */
const hostAccount = async (): Promise<string | null | undefined> => {
    // IN THE DOCK (2026-12-10, Home README decision 2): the dock's session serves every app in it, and nothing
    // enters the wallet's own host there any more. The account is the dock's, as the dock said it from its own
    // origin (the library hears nobody else: common-lib `account`, `dock`); this page's calls go through the dock's
    // one supervisor as that account, so what is shown and what is approved are one account's. In a frame that is
    // not the dock's the library asks this host, as below.
    if (framed()) return account.refresh();
    try {
        const reply = await fetch("/common/whoami", { cache: "no-store" });
        if (!reply.ok) return undefined;
        const said = ((await reply.json()) as { account?: unknown } | null)?.account;
        if (typeof said === "string") return said || null;
        return said === null ? null : undefined;
    } catch {
        return undefined;
    }
};

/**
 * The wallet's host is not entered as the account the request was made
 * as: ONE LINE, and nothing of the request, of a balance or of anybody's
 * figures. At the top of its own window the person may open the wallet
 * as that account; in a frame the library has told the dock already.
 */
const drawNotOpenAs = (who: string | null | undefined, user: string | undefined) => {
    asked = null;
    askedAs = "";
    have = {};
    other(
        notOpenAs(who, user),
        [],
        framed()
            ? undefined
            : {
                  label: user ? `Open the wallet as @${user}` : "Choose the account",
                  run: () => void account.switchTo(user),
              },
    );
};

const read = async () => {
    if (!id) return draw({ kind: "unknown" });
    if (state.status === "starting") return;
    if (decidedHere) return;
    const mine = ++reading;
    // BEFORE ANYTHING OF THE REQUEST: this page must be for the account the
    // request was made as (`mayDraw`): on a page of its own, who the
    // wallet's host is entered as; in the dock, the dock's account.
    const who = await hostAccount();
    if (mine !== reading) return;
    const expected = hinted ?? (state.user || undefined);
    if (!mayDraw(who, expected)) return drawNotOpenAs(who, expected);
    // The wallet has to be open as the account the request was made as
    // before anything of it is read.
    if (hinted && hinted !== state.user) {
        const session = await plugin.session();
        if (mine !== reading) return;
        const connected = session.unavailable ? [] : session.accounts;
        const first = switchFirst(hinted, state.user || null, connected);
        if (first) {
            asked = null;
            return draw(first);
        }
    }
    let record: Asking;
    const reader = state.user;
    try {
        record = await labelled(
            await plugin.callAs(reader || null, "request", { id }),
        );
    } catch (e) {
        if (mine !== reading) return;
        if (isNoRequest(why(e))) {
            // A request this page was showing whose time has run out is
            // said to have expired: the page read when it ends. Any other
            // id says nothing of itself.
            const was = asked && screenOf(asked);
            if (was?.kind !== "over" || was.how !== "expired") asked = null;
            return draw(was?.kind === "over" ? was : { kind: "unknown" });
        }
        // No answer is not "no such request": say what happened and offer to ask again.
        return other(
            ["The request could not be read"],
            [why(e)],
            { label: "Try again", run: () => void read() },
            walletLink,
        );
    }
    if (mine !== reading) return;
    asked = record;
    askedAs = reader;
    const screen = screenOf(asked);
    if (screen.kind === "decide") await readBalance(screen.ask);
    if (mine !== reading) return;
    draw(screen);
};

// ------------------------------------------------------------- deciding

const decide = (allow: boolean, standing = false) => {
    if (!id || pressing) return;
    // The rule itself, whatever the button looked like when it was pressed.
    if (allow && !approvable()) return;
    const deciding = asked;
    const shownTo = askedAs || null;
    // The limits given are those the record proposes: read from it at the press.
    const limits =
        standing && STANDING_FROM_THIS_PAGE ? deciding?.standing : undefined;
    if (standing && !limits) return;
    pressing = true;
    const status = $("status");
    status.className = "";
    status.textContent = allow ? "Approving" : "Declining";
    if (asked) drawDecide(asked);
    // As the account whose request this page shows, or not at all: the
    // library's bound call, which says so in words when the wallet is
    // somebody else's by now.
    (
        (limits
            ? account.callAs(shownTo, service, "decide_standing", {
                  id,
                  ...limits,
              })
            : account.callAs(shownTo, service, "decide", {
                  id,
                  allow,
              })) as Promise<{ back: string }>
    )
        .then(({ back }) => {
            // The plugin recorded the decision and says where the asking
            // app wants the user back: there, if it is on that app's site.
            const to = deciding && backAddress(back, asker(deciding), host);
            // (Under the dock this page does not navigate: the plugin
            // told the host the request is decided, and the dock takes
            // this frame away. `leaveTo` does nothing in a frame, and
            // with a host that takes `dismiss_to` the plugin gives no
            // address here at all, so this line is not reached there.)
            if (to) return leaveTo(to);
            // A read grant: the plugin keeps the answer and not the
            // request, and there is no path back but the app's own site,
            // as a link.
            if (deciding && isReadAsk(deciding)) {
                asked = null;
                // (A read that is under way is not drawn over this either.)
                decidedHere = true;
                ++reading;
                return other(
                    [allow ? "You allowed this" : "You said no"],
                    readDecidedWords(deciding, allow),
                    undefined,
                    {
                        label: `Back to @${asker(deciding)}`,
                        href: siteOf(asker(deciding), host),
                    },
                );
            }
            // Nowhere to go: show what the plugin now holds.
            return read();
        })
        .catch((e) => {
            // Decided or gone meanwhile: what the plugin holds is the truth.
            if (isNoRequest(why(e))) return read();
            status.className = "bad";
            status.textContent = `Not ${allow ? "approved" : "declined"}: ${why(e)}`;
            // The wallet is another account's by now: nothing was decided,
            // and the page reads again as whoever it is open as (the host
            // tells it of the other account by itself; this is for a page
            // that was told before the press and had not drawn it yet).
            if ((e as Error)?.name === "AccountChangedError") quietly();
        })
        .finally(() => {
            pressing = false;
            if (asked && screenOf(asked).kind === "decide") drawDecide(asked);
        });
};
$("approve").addEventListener("click", () => decide(true));
$("approve-also").addEventListener("click", () => decide(true, true));
$("decline").addEventListener("click", () => decide(false));

// --------------------------------------------------------------- wiring

const quietly = () =>
    void read().catch((e) => console.error("approve:", why(e)));

// The page came back into view or regained focus (also a page restored
// from the browser's back-forward cache): Approve's moment starts again.
const refocused = () => {
    focusedAt = clock();
    if (asked && !$("decide").hidden) drawDecide(asked);
};
dock.onVisibility(refocused);
// FOCUS, AT THE TOP OF A WINDOW ONLY. A window that was behind another
// can be brought forward by the very press that lands on Approve, so
// there the moment starts again. IN A FRAME (under the dock) focus says
// nothing of the kind: the frame is given focus by the first press
// inside it, and starting the moment again then dropped that press (the
// button went dead under the finger). What protects a framed page is
// the moment after the request comes on screen (`shownAt`) and after
// the document becomes visible, both of which still hold.
if (!framed()) window.addEventListener("focus", refocused);
// A PRESS THAT LANDS AFTER THE MOMENT IS NEVER DROPPED FOR A LATE TIMER.
// The button comes alive when a timer draws the page again, and a
// browser may run the timers of a frame (or of a page behind another)
// late. So the pointer moving over the page, which comes before any
// press, brings the button up to date too.
const settled = () => {
    const approve = $<HTMLButtonElement>("approve");
    if (asked && !$("decide").hidden && approve.disabled && approvable())
        drawDecide(asked);
};
document.addEventListener("pointermove", settled, true);
document.addEventListener("pointerdown", settled, true);
document.addEventListener("keydown", settled, true);
window.addEventListener("pageshow", refocused);

// Subscribe first, then read.
plugin.on("decisions_changed", quietly);
plugin.on("balance_changed", () => {
    const showing = asked;
    if (showing && screenOf(showing).kind === "decide")
        void readBalance(showing).then(() => {
            if (asked === showing && screenOf(showing).kind === "decide")
                drawDecide(showing);
        });
});
// Another account, or the plugin was started again: everything read is void.
plugin.onSession(() => {
    asked = null;
    decidedHere = false;
    have = {};
    quietly();
});
let started = false;
plugin.onState((next) => {
    const user = state.user;
    state = next;
    drawWho();
    if (!started && next.status !== "starting") {
        started = true;
        quietly();
    } else if (started && next.user !== user) {
        quietly();
    }
});
// The minutes left are counted here; when they are gone the plugin is asked what became of it.
// (Only while the page is shown; once at once when it is shown again.)
let ranOut: Asking | null = null;
dock.every(15000, () => {
    if (!asked || asked.state !== "pending" || asked === ranOut) return;
    const screen = screenOf(asked);
    if (screen.kind === "over") {
        // Its time ran out while it was shown: say so once, and let the plugin find it gone.
        ranOut = asked;
        draw(screen);
        quietly();
    } else if (screen.kind === "decide" && !pressing) drawDecide(asked);
});
if (!id) draw({ kind: "unknown" });
