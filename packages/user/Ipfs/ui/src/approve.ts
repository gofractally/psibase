// Files' approval page: a view of the file store's client plugin. See
// approve.html. It reads one request by the id in the address
// (`grant_request`), shows which app asks and for how much, lets the person
// give another amount, and tells the plugin the answer in one press
// (`grant_answer`). Then it does nothing: the plugin tells the host the
// request is decided, and in the dock the dock takes this frame away.
// What it says and the amounts it takes are in ./lib/approve.ts.
import { type ClientPluginState, account, appAddressInDock, clientPlugin, dockOrigin } from "@psibase/common-lib";

import { isUnit } from "./lib/apps";
import { type Words, alsoWords, answeredWords, asked as askedOf, asksWords, chosen, meaningWords, siteOf, startAmount } from "./lib/approve";
import type { GrantRequest } from "./lib/plugin";
import { why as plainly } from "./lib/words";

type Methods = {
    grant_request: { args: { id: string }; result: GrantRequest | null };
    grant_answer: { args: { id: string; quota: number; allow: boolean }; result: null };
};
type Events = { apps_changed: Record<string, never> };

// THE SHEET IS SHOWN BY HOME, in a frame over the app that asked, and nothing sends a tab to it any more. IT IS NOT
// A PLACE IN THE APP: opened at the top of a tab it starts nothing and draws nothing, and the tab goes to Home with
// the app's FRONT PAGE (the last lines of this file). The sheet's own address is not handed on: Home would open it in
// the app's own frame, for a request nobody is asking, and keep it as the app's last place. (What follows is the
// page as it was, inside `start`.)
const start = () => {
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
        const allow = $<HTMLButtonElement>("allow");
        allow.textContent = "Allow";
        allow.disabled = pressing;
        $<HTMLButtonElement>("decline").disabled = pressing;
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
};

if (window.top !== window) start();
else if (dockOrigin(window.location)) window.location.replace(appAddressInDock("/", "", window.location));
