// Profiles' approval sheet: a view of the profiles service's client plugin.
// See approve.html. It WATCHES one request by the id in the address (a live
// query of the plugin: plugin-live.ts), shows who asks, what and why, and
// tells the plugin the answer in one press. A request decided elsewhere
// meanwhile is seen to be gone without asking again. Then it does nothing: the
// plugin tells the host the request is decided, and Home takes this frame away.
//
// THE SHEET IS SHOWN BY HOME, IN ITS WINDOW FOR ANOTHER APP'S QUESTION, AND NOWHERE ELSE (gofractally/psibase#2892).
// It is not a place in Profile: opened at the top of a tab it starts nothing and draws nothing (approve.html shows
// nothing until this file says so), and the tab goes to Home with Profile's front page.
import { accountNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { type ClientPluginState, STANDING_MS, appAddressInDock, dockOrigin, standing } from "@psibase/common-lib";

import type { Asking, Live } from "./hooks";
import { livePlugin, watchRequest } from "./plugin-live";

const start = () => {
    const plugin = livePlugin();

    const query = new URLSearchParams(window.location.search);
    /** The request's id, in the form of one; anything else is no request. */
    const id = /^[A-Za-z0-9_-]{1,64}$/.test(query.get("request") ?? "") ? (query.get("request") as string) : undefined;
    /** The account the asking app ran as: a hint for one thing, whether this page is open as that account. */
    const hinted = accountNamePattern.test(query.get("user") ?? "") ? (query.get("user") as string) : undefined;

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
    const other = (title: Words, text: Words) => {
        only("other");
        put($("other-title"), title);
        put($("other-text"), text);
    };

    let state: ClientPluginState = plugin.state();
    let asked: Asking | null = null;
    /** What the person answered here: said until Home takes the sheet away. */
    let answered: boolean | undefined;
    let pressing = false;

    // WHEN THE BUTTONS TAKE A PRESS AT ALL (common-lib `standing`, gofractally/psibase#2945). The frame this sheet is
    // shown in is Home's to size, and Home makes it taller after the question is drawn; the page can be scrolled in
    // it; the app's reason comes above the buttons. A press that is on its way can then land on another button than
    // the one it was aimed at: one aimed at "Don't allow" where "Allow" has come to be. So NEITHER BUTTON takes a
    // press until both have stood where they are, in a window of the same size and scroll, for the library's
    // `STANDING_MS`, and any move starts that again for both: a "no" held for a moment costs nothing.
    /** The buttons that answer the question. */
    const answering = () => [$<HTMLButtonElement>("allow"), $<HTMLButtonElement>("decline")];
    let setting = false;
    /** Which of the question's buttons take a press now. */
    const setLive = () => {
        // (Its look may tell of a move, which comes here again: once is enough.)
        if (setting) return;
        setting = true;
        try {
            const off = pressing || !stood.still();
            for (const button of answering()) button.disabled = off;
        } finally {
            setting = false;
        }
    };
    /** The watch of where the two stand, from now on. */
    const watching = () =>
        standing(
            answering,
            STANDING_MS,
            // (Moved: held. Stood for the moment: live again, unless an answer is on its way.)
            () => {
                if (asked && !$("decide").hidden) setLive();
            },
        );
    let stood = watching();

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
        $("allow").textContent = `Allow ${ask.app}`;
        // LAST, when everything is drawn: which buttons take a press, from where they now stand (a question that has
        // just come on screen has moved, and so has one whose reason came or went: it stands for its moment first).
        setLive();
    };

    const drawAnswered = (ask: Asking, allow: boolean) =>
        other(
            [allow ? "Allowed" : "Not allowed"],
            allow ? [{ account: ask.app }, " may read profiles. You can stop it in Profile."] : [{ account: ask.app }, " shows account names only. You can change this in Profile."],
        );

    /** What the watch last handed over; undefined: nothing yet (for this account). */
    let watched: Live<Asking | null> | undefined;
    const draw = () => {
        // (While the person's own answer is on its way the question stays: the watch says "decided" before the call returns.)
        if (state.status === "starting" || answered !== undefined || pressing) return;
        if (!id) return other(["This request is not known here"], ["Go back to the app that sent you and try again."]);
        // Nothing of a request is shown, and nothing is decided, under another account than the one it was made as.
        if (!state.user || (hinted && hinted !== state.user))
            return other(state.user ? ["This request was made as another account"] : ["Sign in to answer this"], state.user ? ["Profile is open as ", { account: state.user }, "."] : []);
        if (!watched) return only("wait");
        if (watched.data === undefined) return other(["The request could not be read"], [watched.error ?? ""]);
        asked = watched.data;
        if (!asked) return other(["This was answered already"], ["Nothing is waiting for your answer here. What you allowed is in Profile."]);
        drawDecide(asked);
    };

    const decide = (allow: boolean) => {
        const deciding = asked;
        if (!id || !deciding || pressing) return;
        // THE BUTTONS HAVE STOOD WHERE THEY ARE FOR THE MOMENT, or the press is not taken, whichever button it is on:
        // looked at here, at the press, since a move can come in the same instant and before any event of it. The
        // buttons are drawn held, and nothing is answered.
        if (!stood.still()) return setLive();
        pressing = true;
        const status = $("status");
        status.className = "";
        status.textContent = "";
        drawDecide(deciding);
        plugin
            .call("answer_request", { id, allow })
            .then(() => {
                // Decided: the plugin has told the host. Nothing more is done here, and nothing is watched: no timer is left.
                answered = allow;
                stood.stop();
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

    only("wait");
    // The request is watched: it is handed over now, and again when it is decided (here or elsewhere).
    if (id)
        watchRequest(id, (item) => {
            watched = item;
            draw();
        });
    plugin.onSession(() => {
        // (An answer given here ended the watch of the buttons; the question can be drawn again, so they are watched anew.)
        if (answered !== undefined) stood = watching();
        asked = null;
        answered = undefined;
        watched = undefined;
        draw();
    });
    plugin.onState((next) => {
        state = next;
        draw();
    });
};

if (window.top !== window) start();
else if (dockOrigin(window.location)) window.location.replace(appAddressInDock("/", "", window.location));
