// Contacts' approval page: a view of the contacts app's client plugin. See
// approve.html. It WATCHES one request by the id in the address (and, for a
// suggestion, whether that account is a contact already; for a pick, the
// list), says what is
// asked (lib/suggestion.ts: the words, tested apart), and tells the plugin
// what the user decided: `answer_suggestion` for an app's suggestion of a
// contact, `answer_request` for an app that wants to look up names,
// `choose` for an app that wants one contact. After the decision it does
// nothing: in the dock the dock takes this page away and the asking app's
// call goes on; on this app's own host the host sends the person back to
// the app that asked.
import { type ClientPluginState, STANDING_MS, standing } from "@psibase/common-lib";

import { livePlugin } from "@/lib/live";
import { type Asking, type Contact, ROWS, type Stop, watchRows } from "@/lib/plugin";
import { type Words, suggestionOf, wordsFor } from "@/lib/suggestion";
import { why } from "@/lib/words";

import { identiconElement } from "./identicon";

const plugin = livePlugin();
const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const asked = new URLSearchParams(window.location.search);
const id = asked.get("request") ?? "";
const forUser = asked.get("user");

const add = $<HTMLButtonElement>("add");
const skip = $<HTMLButtonElement>("skip");
const nickname = $<HTMLInputElement>("called");
const choices = $<HTMLUListElement>("choices");
const moreChoices = $<HTMLButtonElement>("more-choices");
const status = $("status");
const say = (text: string, bad = false) => {
    status.className = bad ? "fine bad" : "fine";
    status.textContent = text;
    // (The line stands above the buttons: when it comes or goes they move.)
    stood.look();
};

let asking: Asking | null = null;
let words: Words = wordsFor(null, null, forUser, false);
/** The request as its watch said it last (while the person's answer is on its way, that is not drawn). */
let latest: Asking | null = null;
/** The person decided: nothing a watch says is drawn any more. */
let over = false;
/** The person's answer is on its way. */
let held = false;

const draw = (user: string | null | undefined, known: boolean) => {
    words = wordsFor(asking, user, forUser, known);
    $("title").textContent = words.title;
    $("about").textContent = words.about;
    $("more").textContent = words.more;
    $("naming").hidden = !words.naming;
    add.hidden = !words.add;
    add.textContent = words.add;
    skip.hidden = !words.skip;
    skip.textContent = words.skip;
    choices.hidden = words.answer !== "pick";
    const suggestion = words.add ? suggestionOf(asking) : undefined;
    const face = $("face");
    face.hidden = !suggestion;
    if (suggestion) face.replaceChildren(identiconElement(suggestion.account, 96));
    setLive();
    return suggestion;
};

// WHEN THE BUTTONS TAKE A PRESS AT ALL (common-lib `standing`, gofractally/psibase#2945). The window this page is
// shown in is another page's to size, and that page makes it taller after the question is drawn; the page can be
// scrolled; a line can come above the buttons (the status line, a longer list). A press that was on its way then
// lands on whatever stands there now: one aimed at "Not now" can land where "Add contact" has come to be. So NO
// BUTTON THAT ANSWERS takes a press until all of them have stood where they are, in a window of the same size and
// scroll, for the library's `STANDING_MS`, and any move starts that again for all of them: a "no" held for a moment costs nothing.
/** The buttons that answer the question: the two under it and, for a pick, each contact's. */
const answering = (): HTMLButtonElement[] => [add, skip, ...choices.querySelectorAll("button")];
let setting = false;
/** Which buttons take a press now. Run last, when everything is drawn: from where they now stand. */
const setLive = () => {
    // (Its look may tell of a move, which comes here again: once is enough.)
    if (setting) return;
    setting = true;
    try {
        const off = held || !stood.still();
        for (const button of answering()) button.disabled = off;
        // ("Show more" answers nothing; what it brings moves the others, and they are held for it.)
        moreChoices.disabled = held;
    } finally {
        setting = false;
    }
};
const stood = standing(
    answering,
    STANDING_MS,
    // (Moved: held. Stood for the moment: live again, unless an answer is on its way.)
    () => {
        if (!over) setLive();
    },
);

/** Every button of the page, on or off together: one answer is given at a time. */
const hold = (off: boolean) => {
    held = off;
    setLive();
};

/** Decided. Where nobody takes this page away or sends the person back, it says what was done. */
const decided = (text: string) => {
    over = true;
    asking = null;
    $("naming").hidden = add.hidden = skip.hidden = choices.hidden = moreChoices.hidden = true;
    $("more").textContent = "";
    $("about").textContent = text;
};

/** One press. `call`: the plugin's answer; a problem it says (a nickname that is taken) leaves the question open. */
const answer = (call: () => Promise<{ problem: string; text: string } | null>, done: string) => {
    if (held || over) return;
    // THE BUTTONS HAVE STOOD WHERE THEY ARE FOR THE MOMENT, or the press is not taken, whichever button it is on:
    // looked at here, at the press, since a move can come in the same instant and before any event of it. The
    // buttons are drawn held, and nothing is answered.
    if (!stood.still()) return setLive();
    hold(true);
    say("");
    call().then(
        (outcome) => {
            if (!outcome?.problem) return decided(done);
            hold(false);
            show();
            say(outcome.text, true);
        },
        (e) => {
            hold(false);
            show();
            say(why(e), true);
        },
    );
};

// ---- `pick`: the user's contacts, each a button ----

const row = (contact: Contact) => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "choice";
    button.dataset.account = contact.account;
    // (Held as it is made: `setLive` says when it takes a press.)
    button.disabled = true;
    const name = contact.nickname || contact.display_name;
    if (name) button.append(Object.assign(document.createElement("b"), { textContent: name }));
    button.append(Object.assign(document.createElement("span"), { className: "acct", textContent: `@${contact.account}` }));
    button.addEventListener("click", () => answer(() => plugin.call("choose", { id, account: contact.account }), `The ${asking?.app ?? ""} app is given @${contact.account}.`));
    const item = document.createElement("li");
    item.append(button);
    return item;
};
/** How many contacts are offered, and the watch of them: another when more are asked for. */
let offered = ROWS;
let stopChoices: Stop | undefined;
const watchChoices = () => {
    stopChoices?.();
    stopChoices = watchRows(plugin, offered, null, (item) => {
        if (over) return;
        if (item.data === undefined) return say(item.error ?? "", true);
        choices.replaceChildren(...item.data.contacts.map(row));
        moreChoices.hidden = item.data.contacts.length >= item.data.total;
        if (!item.data.total) say("You have no contacts yet.");
        setLive();
    });
};
moreChoices.addEventListener("click", () => {
    offered += ROWS;
    watchChoices();
});

/** Whether the account suggested is a contact already, as its watch said; undefined: not said yet. */
let known: boolean | undefined;
let stopKnown: Stop | undefined;
let offeredName = false;

/** Draws the request as it was said last. */
const show = () => {
    // (While the person's answer is on its way nothing is drawn over the question: `decided` says what became of it,
    // or the question is drawn again as it is then.)
    if (over || held) return;
    asking = latest;
    const suggestion = suggestionOf(asking);
    if (suggestion && !stopKnown) {
        // (Said before the question is drawn: "Add" is not offered for somebody who is a contact.)
        stopKnown = plugin.watchContact(suggestion.account, (item) => {
            if (item.data === undefined) {
                known ??= false;
                show();
                return say(item.error ?? "", true);
            }
            known = !!item.data;
            show();
        });
    }
    if (suggestion && known === undefined) return;
    if (draw(user, !!known) && !known && !offeredName) {
        offeredName = true;
        nickname.value = suggestion?.nickname ?? "";
    }
    if (words.answer === "pick" && !stopChoices) watchChoices();
};

let user: string | null | undefined;
const begin = (state: ClientPluginState) => {
    user = state.user;
    if (!state.user || !id || (forUser && forUser !== state.user)) return void draw(state.user, false);
    plugin.watchRequest(id, (item) => {
        if (over) return;
        if (item.data === undefined) {
            draw(user, false);
            return say(item.error ?? "", true);
        }
        latest = item.data;
        show();
    });
};

add.addEventListener("click", () => {
    if (words.answer === "add") answer(() => plugin.call("answer_suggestion", { id, add: true, nickname: nickname.value }), "They are one of your contacts.");
    else if (words.answer === "resolve") answer(() => plugin.call("answer_request", { id, allow: true }), `The ${asking?.app ?? ""} app may look up names in your contacts.`);
});
skip.addEventListener("click", () => {
    if (words.answer === "add") answer(() => plugin.call("answer_suggestion", { id, add: false, nickname: "" }), "Nothing was added.");
    else if (words.answer === "resolve") answer(() => plugin.call("answer_request", { id, allow: false }), "Not allowed. Nothing was kept.");
    else if (words.answer === "pick") answer(() => plugin.call("choose", { id, account: "" }), "Nobody was chosen.");
});
nickname.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !add.disabled && words.answer === "add") answer(() => plugin.call("answer_suggestion", { id, add: true, nickname: nickname.value }), "They are one of your contacts.");
});

let started = false;
plugin.onState((state) => {
    if (started || state.status === "starting") return;
    started = true;
    begin(state);
});
