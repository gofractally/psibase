// Contacts' welcome page: a view of the contacts app's client plugin. See
// welcome.html. A new account is asked once whether the account that
// invited it should be one of its contacts. One press either way, and the
// step is over: the page asks the dock for Home, and the dock, which leads
// the welcome, goes on (packages/user/Home/README.md, decision 21). At this
// app's own address it goes to the Contacts page instead.
//
// The contact is added as any contact is (`add`), with no nickname and no
// note, and is kept on this device like the rest of the list. Whether the
// inviter is a contact already is WATCHED (`watchContact`): the page says
// what the plugin says, now and when that changes.
import { type ClientPluginState, dock, onlyInHome } from "@psibase/common-lib";

import { livePlugin } from "@/lib/live";
import { pictureUrl, why } from "@/lib/words";

import { identiconElement } from "./identicon";
import { invitedBy } from "./invited";

// CONTACTS' WELCOME PAGE IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one
// hand-over every app makes): at the top of its tab this page hands the tab to Home, open at the same place, and
// does nothing else: no plugin is made, nothing is drawn, nobody is asked.
const start = () => {
    const plugin = livePlugin();
    const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
    /**
     * Who invited this account and by which invite, as the address says: a claim. `inviter` is set once the invite's own
     * record bears it out (invited.ts: the invite was used, made this account, and that inviter paid for it); until
     * then, and if it does not, nobody is named and nothing is offered.
     */
    const asked = new URLSearchParams(window.location.search);
    let inviter: string | undefined;

    /** THE STEP IS OVER, whatever was chosen. In the dock: Home, please (the dock goes on). On a page of its own: the Contacts page. */
    const done = async () => {
        if (await dock.ready) dock.open(dock.app, "/");
        else window.location.replace("/");
    };

    const add = $<HTMLButtonElement>("add");
    const skip = $<HTMLButtonElement>("skip");
    const status = $("status");
    const say = (text: string, bad = false) => {
        status.className = bad ? "fine bad" : "fine";
        status.textContent = text;
    };

    /** What the page says, and whether there is anything to add. `skip` then reads "Continue". */
    const draw = (title: string, about: string, offer: boolean) => {
        $("title").textContent = title;
        $("about").textContent = about;
        add.hidden = !offer;
        skip.textContent = offer ? "Not now" : "Continue";
        skip.classList.toggle("ghost", offer);
    };

    /**
     * The inviter's face: the identicon every app and the invite's own page draw for the name. A PICTURE COMES ONLY
     * THROUGH PROFILES' PLUGIN (as the Contacts plugin holds it: `avatar`, a path of the profiles app's site, asked for through this page's own host), so it is
     * drawn over the identicon only where the plugin has one. For an account that has just been made it has none yet:
     * Profiles has not been asked whether Contacts may read, and this page does not raise that question in the middle
     * of the welcome, nor ask the profiles site for a picture behind Profiles' back (it did until 2026-12-10).
     */
    const drawFace = (account: string, avatar = "") => {
        const face = $("face");
        face.replaceChildren(identiconElement(account, 96));
        face.hidden = false;
        if (!avatar) return;
        const picture = new Image();
        picture.alt = "";
        picture.onload = () => face.replaceChildren(picture);
        picture.src = pictureUrl(avatar);
    };
    $("face").hidden = true;

    const begin = async (state: ClientPluginState) => {
        if (!state.user) return draw("Contacts", "Sign in first.", false);
        inviter = (await invitedBy(asked.get("inviter"), asked.get("invite"), state.user, (id) => plugin.call("made_by_invite", { id })))?.inviter;
        if (!inviter) return draw("Contacts", "Nobody was named to add.", false);
        const who = inviter;
        drawFace(who);
        let picture = "";
        plugin.watchContact(who, (item) => {
            if (item.error !== undefined) say(item.error, true);
            const kept = item.data;
            if (kept?.avatar && kept.avatar !== picture) drawFace(who, (picture = kept.avatar));
            if (kept) return draw(`@${who} is one of your contacts`, "Nothing more to do here.", false);
            draw(`Add @${who} as a contact?`, "They invited you. Contacts are people you can find, pay and message quickly.", true);
        });
    };

    add.addEventListener("click", () => {
        if (!inviter) return;
        add.disabled = skip.disabled = true;
        say("");
        plugin.call("add", { account: inviter, nickname: "", note: "" }).then(
            (outcome) => {
                // (Refused in the plugin's own words: shown as they are, and the person chooses again.)
                if (!outcome.problem) return void done();
                add.disabled = skip.disabled = false;
                say(outcome.text, true);
            },
            (e) => {
                add.disabled = skip.disabled = false;
                say(why(e), true);
            },
        );
    });
    skip.addEventListener("click", () => void done());

    let started = false;
    plugin.onState((state) => {
        if (started || state.status === "starting") return;
        started = true;
        void begin(state);
    });
};

if (!onlyInHome()) start();
