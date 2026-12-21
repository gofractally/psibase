// Files' approval page: a view of the file store's client plugin. See
// approve.html. It reads one request by the id in the address
// (`grant_request`), shows which app asks and for how much, lets the person
// give another amount, and tells the plugin the answer in one press
// (`grant_answer`). Then it does nothing: the plugin tells the host the
// request is decided, and in the dock the dock takes this frame away.
// What it says and the amounts it takes are in ./lib/approve.ts.
import { type ClientPluginState, account, clientPlugin, STANDING_MS, standing } from "@psibase/common-lib";

import { isUnit } from "./lib/apps";
import { type Words, alsoWords, answeredWords, asked as askedOf, asksWords, chosen, meaningWords, siteOf, startAmount } from "./lib/approve";
import type { GrantRequest } from "./lib/plugin";
import { why as plainly } from "./lib/words";

type Methods = {
    grant_request: { args: { id: string }; result: GrantRequest | null };
    grant_answer: { args: { id: string; quota: number; allow: boolean }; result: null };
};
type Events = { apps_changed: Record<string, never> };

const plugin = clientPlugin<Methods, Events>();
const { id, hinted } = askedOf(window.location.search);
const framed = window.top !== window;

const $ = <T extends HTMLElement>(name: string) => document.getElementById(name) as T;
const why = (e: unknown) => plainly(e);
/** An account name as the page shows one: the `@` mark and the one style, whole. Only for names the program writes. */
const put = (element: HTMLElement, words: Words) =>
    element.replaceChildren(
        ...words.map((word) => {
            if (typeof word === "string") return word;
            const made = document.createElement("span");
            made.className = "account-name";
            made.dataset.account = word.account;
            made.textContent = `@${word.account}`;
            return made;
        }),
    );
const only = (section: "wait" | "decide" | "other") => {
    for (const name of ["wait", "decide", "other"]) $(name).hidden = name !== section;
};
const other = (title: Words, text: Words, act?: { label: string; run: () => void }, link?: { label: string; href: string }) => {
    only("other");
    put($("other-title"), title);
    put($("other-text"), text);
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
    }
};

let state: ClientPluginState = plugin.state();
let asked: GrantRequest | null = null;
/** The request the amount in the form was put there for: it is not put again over what the person typed. */
let filled: string | undefined;
/** What the person answered here: said until the dock takes the page away (or, on its own host, with the way back). */
let answered: boolean | undefined;
let pressing = false;

// WHEN THE BUTTONS TAKE A PRESS AT ALL (common-lib `standing`, gofractally/psibase#2945). The window this page is
// shown in is another page's to size, and that page makes it taller after the question is drawn; the page can be
// scrolled; a line can come above the buttons. A press that was on its way then lands on whatever stands there
// now: one aimed at "Don't allow" can land where "Allow" has come to be. So NEITHER BUTTON takes a press until both
// have stood where they are, in a window of the same size and scroll, for the library's `STANDING_MS`, and any move starts that
// again for both: a "no" that lands on a moved "yes" is the fault, and a "no" held for a moment costs nothing.
// (The amount and its unit answer nothing by themselves: they are read at Allow's press, which is held.)
let setting = false;
/** Which of the question's buttons take a press now. */
const setLive = () => {
    // (Its look may tell of a move, which comes here again: once is enough.)
    if (setting) return;
    setting = true;
    try {
        const still = stood.still();
        $<HTMLButtonElement>("allow").disabled = pressing || !still;
        $<HTMLButtonElement>("decline").disabled = pressing || !still;
    } finally {
        setting = false;
    }
};
const stood = standing(
    () => [$("allow"), $("decline")],
    STANDING_MS,
    // (Moved: held. Stood for the moment: live again, unless an answer is on its way.)
    () => {
        if (asked && !$("decide").hidden) setLive();
    },
);

const drawDecide = (ask: GrantRequest) => {
    only("decide");
    put($("asks"), asksWords(ask));
    $("meaning").textContent = meaningWords(ask);
    const also = alsoWords(ask);
    $("also").hidden = also.length === 0;
    put($("also"), also);
    const amount = $<HTMLInputElement>("amount");
    const unit = $<HTMLSelectElement>("unit");
    if (filled !== ask.id) {
        filled = ask.id;
        const start = startAmount(ask);
        amount.value = start.amount;
        unit.value = start.unit;
    }
    amount.disabled = pressing;
    unit.disabled = pressing;
    $("allow").textContent = "Allow";
    // LAST, when everything is drawn: which buttons take a press, from where they now stand (a question that has
    // just come on screen has moved: it stands for its moment first).
    setLive();
};

const drawAnswered = (ask: GrantRequest, allow: boolean, quota: number) => {
    const { title, text } = answeredWords(ask.app, allow, quota);
    other(
        [title],
        text,
        undefined,
        // (In the dock the frame is taken away; on a page of its own, the way back is the app's own site.)
        framed ? undefined : { label: `Back to @${ask.app}`, href: siteOf(ask.app, window.location) },
    );
};

let reading = 0;
const read = async () => {
    if (state.status === "starting" || answered !== undefined) return;
    if (!id) return other(["This request is not known here"], ["Go back to the app that sent you and try again."]);
    // Nothing of a request is shown, and nothing is decided, under another account than the one it was made as.
    if (!state.user || (hinted && hinted !== state.user))
        return other(
            state.user ? ["This request was made as another account"] : ["Sign in to answer this"],
            state.user ? ["Files is open as ", { account: state.user }, "."] : [],
            framed ? undefined : { label: state.user ? "Choose the account" : "Sign in", run: () => void (state.user ? account.switchTo() : account.signIn()) },
        );
    const mine = ++reading;
    let record: GrantRequest | null;
    try {
        record = await plugin.call("grant_request", { id });
    } catch (e) {
        if (mine !== reading) return;
        return other(["The request could not be read"], [why(e)], { label: "Try again", run: () => void read() });
    }
    if (mine !== reading || answered !== undefined) return;
    asked = record;
    if (!record) return other(["This was answered already"], ["Nothing is waiting for your answer here. The apps that keep files for you are in Files."], undefined, framed ? undefined : { label: "Open Files", href: "/" });
    drawDecide(record);
};

const decide = (allow: boolean) => {
    const deciding = asked;
    if (!id || !deciding || pressing) return;
    // THE BUTTONS HAVE STOOD WHERE THEY ARE FOR THE MOMENT, or the press is not taken, whichever button it is on:
    // looked at here, at the press, since a move can come in the same instant and before any event of it. The
    // buttons are drawn held, and nothing is answered.
    if (!stood.still()) return setLive();
    const status = $("status");
    status.className = "";
    status.textContent = "";
    // The amount matters only to a yes: a no is taken whatever is typed.
    let quota = 0;
    if (allow) {
        const unit = $<HTMLSelectElement>("unit").value;
        const got = chosen($<HTMLInputElement>("amount").value, isUnit(unit) ? unit : "KB");
        if ("fault" in got) {
            status.className = "bad";
            status.textContent = got.fault;
            return;
        }
        quota = got.bytes;
    }
    pressing = true;
    drawDecide(deciding);
    plugin
        .call("grant_answer", { id, quota, allow })
        .then(() => {
            // Decided: the plugin has told the host. Nothing more is done here.
            answered = allow;
            drawAnswered(deciding, allow, quota);
        })
        .catch((e) => {
            status.className = "bad";
            status.textContent = `Not saved: ${why(e)}`;
        })
        .finally(() => {
            pressing = false;
            if (answered === undefined && asked) drawDecide(asked);
        });
};
$("allow").addEventListener("click", () => decide(true));
$("decline").addEventListener("click", () => decide(false));

const quietly = () => void read().catch((e) => console.error("files approve:", why(e)));
// Subscribe first, then read. (Decided elsewhere meanwhile: the page says so.)
plugin.on("apps_changed", quietly);
plugin.onSession(() => {
    asked = null;
    filled = undefined;
    answered = undefined;
    quietly();
});
let started = false;
plugin.onState((next) => {
    const user = state.user;
    state = next;
    if (!started && next.status !== "starting") {
        started = true;
        quietly();
    } else if (started && next.user !== user) quietly();
});
