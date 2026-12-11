// Contacts' approval page: a view of the contacts app's client plugin. See
// approve.html. It reads ONE request by the id in the address, says what is
// asked (lib/suggestion.ts: the words, tested apart), and tells the plugin
// what the user decided. After the decision it does nothing: in the dock
// the dock takes this page away and the asking app's call goes on; on this
// app's own host the host sends the person back to the app that asked.
import { type ClientPluginState, clientPlugin } from "@psibase/common-lib";

import type { Asking, Events, Methods } from "@/lib/plugin";
import { suggestionOf, wordsFor } from "@/lib/suggestion";
import { why } from "@/lib/words";

import { identiconElement } from "./identicon";

const plugin = clientPlugin<Methods, Events>();
const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const asked = new URLSearchParams(window.location.search);
const id = asked.get("request") ?? "";
const forUser = asked.get("user");

const add = $<HTMLButtonElement>("add");
const skip = $<HTMLButtonElement>("skip");
const nickname = $<HTMLInputElement>("nickname");
const status = $("status");
const say = (text: string, bad = false) => {
    status.className = bad ? "fine bad" : "fine";
    status.textContent = text;
};

let asking: Asking | null = null;

const draw = (user: string | null | undefined, known: boolean) => {
    const words = wordsFor(asking, user, forUser, known);
    $("title").textContent = words.title;
    $("about").textContent = words.about;
    $("naming").hidden = !words.naming;
    add.hidden = !words.add;
    add.textContent = words.add;
    skip.hidden = !words.skip;
    skip.textContent = words.skip;
    const suggestion = words.add ? suggestionOf(asking) : undefined;
    const face = $("face");
    face.hidden = !suggestion;
    if (suggestion) face.replaceChildren(identiconElement(suggestion.account, 96));
    return suggestion;
};

const begin = async (state: ClientPluginState) => {
    if (!state.user || !id || (forUser && forUser !== state.user)) return void draw(state.user, false);
    try {
        asking = await plugin.call("pending_request", { id });
        const suggestion = suggestionOf(asking);
        const known = suggestion ? !!(await plugin.call("contact", { account: suggestion.account })) : false;
        if (draw(state.user, known) && !known) nickname.value = suggestion?.nickname ?? "";
    } catch (e) {
        draw(state.user, false);
        say(why(e), true);
    }
};

/** One press, either way. A problem with the nickname is said in the plugin's words, and the person chooses again. */
const answer = (adds: boolean) => {
    add.disabled = skip.disabled = true;
    say("");
    plugin.call("answer_suggestion", { id, add: adds, nickname: nickname.value }).then(
        (outcome) => {
            if (!outcome.problem) {
                // (Decided. Where nobody takes this page away or sends the person back, it says what was done.)
                asking = null;
                $("naming").hidden = add.hidden = skip.hidden = true;
                $("about").textContent = adds ? "They are one of your contacts." : "Nothing was added.";
                return;
            }
            add.disabled = skip.disabled = false;
            say(outcome.text, true);
        },
        (e) => {
            add.disabled = skip.disabled = false;
            say(why(e), true);
        },
    );
};
add.addEventListener("click", () => answer(true));
skip.addEventListener("click", () => answer(false));
nickname.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !add.disabled) answer(true);
});

let started = false;
plugin.onState((state) => {
    if (started || state.status === "starting") return;
    started = true;
    void begin(state);
});
