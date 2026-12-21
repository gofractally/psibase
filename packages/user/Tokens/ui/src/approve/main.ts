// The wallet's approval page: a view of the wallet's client plugin. See
// approve.html. It reads one request by the id in the address, shows it,
// and tells the plugin what the user decided. What it shows changes when
// the plugin says it changed, never from a press's own return.
//
// WHAT IT READS, IT READS AS LIVE QUERIES of the plugin's own view
// (../lib/live.ts, gofractally/psibase#2583): the request
// (queries/approveRequest.graphql) and, once the request names its token,
// that token's details and the user's balance of it
// (queries/approveToken.graphql). Each is open while the page shows the
// request and is answered again by the plugin when its answer changed: the
// page makes no call to read, hears no event of the plugin's and reads
// nothing on a clock. What moves with time (the minutes left, "expired") is
// counted from the instant in the request's answer (`expires`).
//
// The words and the rules are in ./ask.ts (pure, tested); this file draws.
import {
    type ClientPluginState,
    account,
    appAddressInDock,
    clientPlugin,
    dock,
    dockOrigin,
} from "@psibase/common-lib";

import { type ApproveRequestData, approveRequestQuery } from "../generated/approveRequest.pql";
import { type ApproveTokenData, approveTokenQuery } from "../generated/approveToken.pql";
import { framed, leaveTo } from "../lib/host";
import { type Live, watchLive, written } from "../lib/live";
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

// THE SHEET IS SHOWN BY HOME, in a frame of its own page over the app that
// asked, and nothing sends a tab to it any more (gofractally/psibase#2892). IT
// IS NOT A PLACE IN THE WALLET: opened at the top of a tab it starts nothing
// (no plugin is made, nothing of a request is read, nothing is drawn), and
// the tab goes to Home with the Wallet's FRONT PAGE (the last lines of this
// file). The sheet's own address is not handed on: Home would open it in the
// Wallet's own frame, for a request nobody is asking, and keep it as the
// Wallet's last place. Every app's sheet ends this one way. Everything the
// sheet does is in `start`.
const start = () => {
    // (In a frame this page is a question's sheet: approve.html ends it shortly after its last line.)
    if (framed()) document.documentElement.dataset.framed = "";

    // (The plugin's INTENTS only: what the page reads is a live query's answer.)
    type Methods = {
        /** The user's decision; answers the path to go back to on the asking app's site. */
        decide: { args: { id: string; allow: boolean }; result: { back: string } };
        /** Approves, and gives a standing permission with these limits. See STANDING_FROM_THIS_PAGE. */
        decide_standing: {
            args: { id: string; each: string; total: string; days: number };
            result: { back: string };
        };
    };
    type Events = Record<string, never>;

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

    /** One open live query: what it holds now, how to open it anew, how to let go of it. */
    type Watch<D> = { read: () => Live<D>; retry: () => void; stop: () => void };

    /** The request this page is for, as the plugin's own view is answered it; open while the page shows it. */
    let requestLive: Watch<ApproveRequestData> | null = null;
    /** The request's token and the user's balance of it; open once the request named its token. */
    let tokenLive: { token: number; watch: Watch<ApproveTokenData> } | null = null;

    /** Lets go of what is open (the page is another account's, or shows nothing of a request). */
    const letGo = () => {
        requestLive?.stop();
        requestLive = null;
        tokenLive?.watch.stop();
        tokenLive = null;
    };

    /**
     * The request's token as its live query says it now: the label, what the
     * wallet read of the token, and the user's balance of it. `named`: the
     * query was answered, or failed (which is "it cannot be had": a token the
     * plugin cannot name is called by its number, and no balance line is
     * shown); `counted`: and it said the balance, or why not. A request is
     * not drawn first with a number for a name and then with the name, nor
     * with Approve live before the balance is known.
     */
    const tokenOf = (
        record: Requested,
        reader: string,
    ): { label: string; facts: Asking["facts"]; have: typeof have; named: boolean; counted: boolean } => {
        // (A request about no token, the read grant: nothing to read.)
        if (!record.token) {
            tokenLive?.watch.stop();
            tokenLive = null;
            return { label: labelOf(null, record.token), facts: undefined, have: {}, named: true, counted: true };
        }
        if (tokenLive?.token !== record.token) {
            tokenLive?.watch.stop();
            tokenLive = {
                token: record.token,
                watch: watchLive(
                    "approveToken",
                    approveTokenQuery,
                    { tokens: [record.token] },
                    reader,
                    shown,
                ),
            };
        }
        const live = tokenLive.watch.read();
        const token = live.data?.tokens?.[0] ?? null;
        const balance = live.data?.balancesOf?.[0];
        // (What the wallet's own plugin read of the token; what it left out is not guessed.)
        const facts = token?.issuer
            ? { issuer: token.issuer, unrecallable: token.unrecallable === true, unfreezable: token.unfreezable === true }
            : undefined;
        return {
            label: labelOf(token, record.token),
            facts,
            have: {
                precision: token?.precision,
                // ("0" where the user has no record of the token: the plugin's own text.)
                balance: token && balance ? balance.text : undefined,
            },
            named: live.error !== undefined || live.data !== undefined,
            counted: live.error !== undefined || (live.data !== undefined && live.data.balancesOf != null),
        };
    };

    let reading = 0;
    // The page shows what the user just decided about a READ GRANT. The plugin
    // keeps that answer and not the request, and the request's live query is
    // answered `no-request` then: drawn, the request is gone, and "This request is not known here"
    // took the place of "You allowed this" a moment after the press (seen in a
    // browser). What the user decided stays on the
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
        letGo();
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

    /**
     * WHO THE PAGE IS FOR, then the request's live query opened for that
     * account. Run when the plugin has started, when the session or the
     * account changed, and never on a clock.
     */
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
                askedAs = "";
                letGo();
                return draw(first);
            }
        }
        // The request, as a live query of the account the page is for: an
        // answer that names another account is shown to nobody (`watchLive`).
        const reader = state.user;
        if (!reader) return draw({ kind: "unknown" });
        if (askedAs !== reader || !requestLive) {
            letGo();
            askedAs = reader;
            requestLive = watchLive(
                "approveRequest",
                approveRequestQuery,
                { id },
                reader,
                shown,
            );
        }
        // (What it holds already, a failure to start the plugin too: `tell` is for what comes after.)
        shown();
    };

    /**
     * DRAWS WHAT THE LIVE QUERIES HOLD NOW. Called when one of them was
     * answered (`watchLive`'s `tell`) and when the page's own clock or a press
     * changed what is to be shown. It reads nothing and asks nothing.
     */
    function shown(): void {
        if (!requestLive || decidedHere) return;
        const live = requestLive.read();
        // (On its way, or an answer for another account: nothing of it is shown.)
        if (live.data === undefined && live.error === undefined) return;
        const said = live.data?.request;
        if (!said) {
            const reason = live.error ?? "the wallet gave no answer";
            if (isNoRequest(reason)) {
                // A request this page was showing whose time has run out is
                // said to have expired, also once the plugin dropped it. Any
                // other id says nothing of itself.
                const was = asked && screenOf(asked);
                if (was?.kind !== "over" || was.how !== "expired") asked = null;
                tokenLive?.watch.stop();
                tokenLive = null;
                return draw(was?.kind === "over" ? was : { kind: "unknown" });
            }
            // No answer is not "no such request": say what happened and offer to ask again.
            const watch = requestLive;
            return other(
                ["The request could not be read"],
                [reason],
                { label: "Try again", run: () => watch.retry() },
                walletLink,
            );
        }
        const record = written(said) as Requested;
        const token = tokenOf(record, askedAs);
        const next: Asking = { ...record, label: token.label, facts: token.facts };
        const screen = screenOf(next);
        // (The token's name, and for a request to decide the balance, come
        // with their own answer: until then the page shows what it showed.)
        if (screen.kind === "decide" ? !token.counted : screen.kind === "over" && !token.named) return;
        asked = next;
        have = screen.kind === "decide" ? token.have : {};
        draw(screen);
    }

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
                // Nowhere to go: what the plugin now holds is what the live
                // query says, by itself.
                return shown();
            })
            .catch((e) => {
                // Decided or gone meanwhile: what the plugin holds is the truth
                // (the live query's answer).
                if (isNoRequest(why(e))) return shown();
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

    // Another account, or the plugin was started again: everything read is void.
    // (An open live query asks anew by itself then, ../lib/live.ts: here, who the page is for.)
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
    // A REDRAW ONLY, NEVER A READ: the minutes left, and "expired" once they
    // are gone, are counted from the instant in the request's answer
    // (`expires`) against this device's clock. The plugin is asked nothing
    // here: if it later drops the request, the live query's answer says so by
    // itself. (Only while the page is shown; once at once when it is shown again.)
    dock.every(15000, () => {
        if (!asked || asked.state !== "pending" || pressing) return;
        const screen = screenOf(asked);
        if (screen.kind === "decide") drawDecide(asked);
        // Its time ran out while it was shown: say so, once.
        else if (screen.kind === "over" && !$("decide").hidden) draw(screen);
    });
    if (!id) draw({ kind: "unknown" });
};

if (window.top !== window) start();
else if (dockOrigin(window.location))
    window.location.replace(appAddressInDock("/", "", window.location));
