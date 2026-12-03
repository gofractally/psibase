// The wallet's approval page: a view of the wallet's client plugin. See
// approve.html. It reads one request by the id in the address, shows it,
// and tells the plugin what the user decided. What it shows changes when
// the plugin says it changed, never from a press's own return.
//
// The words and the rules are in ./ask.ts (pure, tested); this file draws.
import {
    type ClientPluginState,
    clientPlugin,
    signInUrls,
} from "@psibase/common-lib";

import {
    type Asking,
    type Screen,
    type Words,
    approveLabel,
    askWords,
    asker,
    backAddress,
    balanceText,
    historyWords,
    meaningWords,
    minutesLeft,
    requestId,
    requestUser,
    screenFor,
    sender,
    siteOf,
    switchFirst,
} from "./ask";

type Page = {
    first: number | null;
    after: string | null;
    last: number | null;
    before: string | null;
};
type TokenInfo = { id: number; precision: number; symbol: string };
type BalanceLine = { token: TokenInfo; amount: string };
type Methods = {
    /** One request by its id; null for one the plugin does not know. */
    decision: { args: { id: string }; result: Asking | null };
    decide: { args: { id: string; allow: boolean }; result: unknown };
    token: { args: { id: number }; result: TokenInfo | null };
    balances: {
        args: { page: Page };
        result: { edges: { node: BalanceLine }[] };
    };
};
type Events = {
    request_changed: Record<string, never>;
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

const plugin = clientPlugin<Methods, Events>();
const id = requestId(window.location.search);
// The account the asking app ran as: a hint for the switch, nothing more.
const hinted = requestUser(window.location.search);
const host = window.location.host;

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
let have: { balance?: string; precision?: number } = {};
let pressing = false;

// ------------------------------------------------------------- drawing

const only = (section: "wait" | "decide" | "other") => {
    for (const name of ["wait", "decide", "other"])
        $(name).hidden = name !== section;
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
    const me = state.user;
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
    approve.disabled = pressing || (!!left && !left.enough);
    $<HTMLButtonElement>("decline").disabled = pressing;
    const minutes = minutesLeft(ask, Date.now() / 1000);
    $("time").textContent =
        minutes === undefined
            ? ""
            : minutes <= 1
              ? "This request can be decided for less than a minute more."
              : `This request can be decided for ${minutes} more minutes.`;
};

const drawOver = (
    ask: Asking,
    how: "allowed" | "declined" | "expired" | "overtaken",
) => {
    const app = asker(ask);
    const back = backAddress(ask, host);
    const backLink = {
        label: `Back to @${app}`,
        href: back ?? siteOf(app, host),
    };
    if (how === "allowed")
        return other(
            ["You approved this"],
            askWords(ask, state.user),
            undefined,
            backLink,
        );
    if (how === "declined")
        return other(
            ["You declined this"],
            ["Nothing was moved. ", acct(app), " was told."],
            undefined,
            backLink,
        );
    if (how === "expired")
        return other(
            ["This request has expired"],
            ["Nothing was moved. Go back to ", acct(app), " and ask again."],
            undefined,
            backLink,
        );
    return other(
        ["This request was withdrawn"],
        [acct(app), " took it back. Nothing was moved."],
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
                        run: () => window.location.assign(signInUrls.connect()),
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
                    run: () =>
                        window.location.assign(signInUrls.switchTo(askedOf)),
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
                    "It may have been decided already, have expired, or have been made in another browser or on another device. Go back to the app that sent you and ask again.",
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
const readBalance = async (ask: Asking) => {
    try {
        const [token, mine] = await Promise.all([
            plugin.call("token", { id: ask.token_id }),
            plugin.call("balances", { page: FIRST }),
        ]);
        const line = mine.edges.find(
            (edge) => edge.node.token.id === ask.token_id,
        )?.node;
        have = {
            precision: token?.precision,
            balance: line?.amount ?? (token ? "0" : undefined),
        };
    } catch {
        have = {};
    }
};

let reading = 0;
const read = async () => {
    if (!id) return draw({ kind: "unknown" });
    if (state.status === "starting") return;
    const mine = ++reading;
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
    try {
        asked = await plugin.call("decision", { id });
    } catch (e) {
        if (mine !== reading) return;
        // No answer is not "no such request": say what happened and offer to ask again.
        return other(
            ["The request could not be read"],
            [why(e)],
            { label: "Try again", run: () => void read() },
            walletLink,
        );
    }
    if (mine !== reading) return;
    const screen = screenFor(asked, state.user || null);
    if (screen.kind === "decide") await readBalance(screen.ask);
    if (mine !== reading) return;
    draw(screen);
};

// ------------------------------------------------------------- deciding

const decide = (allow: boolean) => {
    if (!id || pressing) return;
    pressing = true;
    const status = $("status");
    status.className = "";
    status.textContent = allow ? "Approving" : "Declining";
    if (asked) drawDecide(asked);
    plugin
        .call("decide", { id, allow })
        // The decision is the plugin's to keep: read it back, with where to go.
        .then(() => plugin.call("decision", { id }))
        .then((after) => {
            asked = after;
            const back = after && backAddress(after, host);
            if (back) return window.location.assign(back);
            draw(screenFor(after, state.user || null));
        })
        .catch((e) => {
            status.className = "bad";
            status.textContent = `Not ${allow ? "approved" : "declined"}: ${why(e)}`;
        })
        .finally(() => {
            pressing = false;
            if (asked && screenFor(asked, state.user || null).kind === "decide")
                drawDecide(asked);
        });
};
$("approve").addEventListener("click", () => decide(true));
$("decline").addEventListener("click", () => decide(false));

// --------------------------------------------------------------- wiring

const quietly = () =>
    void read().catch((e) => console.error("approve:", why(e)));

// Subscribe first, then read.
plugin.on("request_changed", quietly);
plugin.on("balance_changed", () => {
    if (asked && screenFor(asked, state.user || null).kind === "decide")
        void readBalance(asked).then(() => asked && drawDecide(asked));
});
// Another account, or the plugin was started again: everything read is void.
plugin.onSession(() => {
    asked = null;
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
window.setInterval(() => {
    if (!asked || screenFor(asked, state.user || null).kind !== "decide")
        return;
    if (minutesLeft(asked, Date.now() / 1000) === 0) quietly();
    else if (!pressing) drawDecide(asked);
}, 15000);
if (!id) draw({ kind: "unknown" });
