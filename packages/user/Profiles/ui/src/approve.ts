// Profiles' approval page: a view of the profiles service's client plugin.
// See approve.html. It WATCHES one request by the id in the address (a live
// query of the plugin: plugin-live.ts), shows who asks, what and why, and
// tells the plugin the answer in one press. A request decided elsewhere
// meanwhile is seen to be gone without asking again. Then it does nothing: the plugin tells the host the request is decided, and in
// the dock the dock takes this frame away.
import { accountNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { type ClientPluginState, account } from "@psibase/common-lib";

import type { Asking, Live } from "./hooks";
import { livePlugin, watchRequest } from "./plugin-live";

const plugin = livePlugin();

const query = new URLSearchParams(window.location.search);
/** The request's id, in the form of one; anything else is no request. */
const id = /^[A-Za-z0-9_-]{1,64}$/.test(query.get("request") ?? "") ? (query.get("request") as string) : undefined;
/** The account the asking app ran as: a hint for one thing, whether this page is open as that account. */
const hinted = accountNamePattern.test(query.get("user") ?? "") ? (query.get("user") as string) : undefined;
const framed = window.top !== window;

const $ = <T extends HTMLElement>(name: string) => document.getElementById(name) as T;
const why = (e: unknown) => (e as Error)?.message ?? String(e);
type Words = (string | { account: string })[];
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
/** An app's own site on this network: this host with the app's name in place of this app's. */
const siteOf = (app: string) => `${window.location.protocol}//${app}.${window.location.host.slice(window.location.host.indexOf(".") + 1)}/`;

let state: ClientPluginState = plugin.state();
let asked: Asking | null = null;
/** What the person answered here: said until the dock takes the page away (or, on its own host, with the way back). */
let answered: boolean | undefined;
let pressing = false;

const drawDecide = (ask: Asking) => {
    only("decide");
    put($("asker"), [{ account: ask.app }]);
    put($("asks"), ["May ", { account: ask.app }, " show people's names and pictures?"]);
    const reason = $("reason");
    reason.hidden = !ask.why;
    reason.textContent = ask.why ? `It says: “${ask.why}”` : "";
    put($("meaning"), [
        "It would read what every account says of itself in Profile: the display name, the few words and the picture. Nothing else is read and nothing is changed. If you say no, ",
        { account: ask.app },
        " shows account names only.",
    ]);
    const allow = $<HTMLButtonElement>("allow");
    allow.textContent = `Allow ${ask.app}`;
    allow.disabled = pressing;
    $<HTMLButtonElement>("decline").disabled = pressing;
};

const drawAnswered = (ask: Asking, allow: boolean) =>
    other(
        [allow ? "Allowed" : "Not allowed"],
        allow ? [{ account: ask.app }, " may read profiles. You can stop it in Profile."] : [{ account: ask.app }, " shows account names only. You can change this in Profile."],
        undefined,
        // (In the dock the frame is taken away; on a page of its own, the way back is the app's own site.)
        framed ? undefined : { label: `Back to @${ask.app}`, href: siteOf(ask.app) },
    );

/** What the watch last handed over; undefined: nothing yet (for this account). */
let watched: Live<Asking | null> | undefined;
const draw = () => {
    // (While the person's own answer is on its way the question stays: the watch says "decided" before the call returns.)
    if (state.status === "starting" || answered !== undefined || pressing) return;
    if (!id) return other(["This request is not known here"], ["Go back to the app that sent you and try again."]);
    // Nothing of a request is shown, and nothing is decided, under another account than the one it was made as.
    if (!state.user || (hinted && hinted !== state.user))
        return other(
            state.user ? ["This request was made as another account"] : ["Sign in to answer this"],
            state.user ? ["Profile is open as ", { account: state.user }, "."] : [],
            framed ? undefined : { label: state.user ? "Choose the account" : "Sign in", run: () => void (state.user ? account.switchTo() : account.signIn()) },
        );
    if (!watched) return only("wait");
    if (watched.data === undefined) return other(["The request could not be read"], [watched.error ?? ""]);
    asked = watched.data;
    if (!asked) return other(["This was answered already"], ["Nothing is waiting for your answer here. What you allowed is in Profile."], undefined, framed ? undefined : { label: "Open Profile", href: "/" });
    drawDecide(asked);
};

const decide = (allow: boolean) => {
    const deciding = asked;
    if (!id || !deciding || pressing) return;
    pressing = true;
    const status = $("status");
    status.className = "";
    status.textContent = "";
    drawDecide(deciding);
    plugin
        .call("answer_request", { id, allow })
        .then(() => {
            // Decided: the plugin has told the host. Nothing more is done here.
            answered = allow;
            drawAnswered(deciding, allow);
        })
        .catch((e) => {
            status.className = "bad";
            status.textContent = `Not saved: ${why(e)}`;
        })
        .finally(() => {
            pressing = false;
            draw();
        });
};
$("allow").addEventListener("click", () => decide(true));
$("decline").addEventListener("click", () => decide(false));

// The request is watched: it is handed over now, and again when it is decided (here or elsewhere).
if (id)
    watchRequest(id, (item) => {
        watched = item;
        draw();
    });
plugin.onSession(() => {
    asked = null;
    answered = undefined;
    watched = undefined;
    draw();
});
plugin.onState((next) => {
    state = next;
    draw();
});
