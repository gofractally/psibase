// Favor's welcome page. See welcome.html. A new account is shown the favor
// the account that invited it showed it, and offers the same good will in
// return, or not now. Either way the step is over: the page asks the dock
// for Home, and the dock, which leads the welcome, goes on
// (packages/user/Home/README.md, decision 21). At this app's own address it
// goes to Favor's own page instead.
//
// A VIEW OF FAVOR'S CLIENT PLUGIN, as Favor's page is (plugin.ts): the
// figures are the plugin's `tie(inviter, "PSI")`, and the press is its
// `extend(inviter, "PSI", amount, ...)`, the account's own ordinary
// command. It works the moment the account exists: the invite's favor is
// on record already, and extending needs nothing set up first. Nothing
// leaves the account: a favor is a non-binding accounting of good will.
//
// THE FIRST LINE'S FIGURE IS THE CHAIN'S: the favors the inviter has shown
// this account in PSI (`shown_to_you`). Where there is none on record the
// line is not drawn, and no figure is made up for it (goodwill.mjs).
import { account, clientPlugin, dock, onlyInHome } from "@psibase/common-lib";

import { SYMBOL, figures } from "./goodwill.mjs";
import { invitedBy } from "./invited";
import { display } from "./money.mjs";
import type { Events, Methods } from "./plugin";

// FAVOR'S WELCOME PAGE IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one
// hand-over every app makes): at the top of its tab this page hands the tab to Home, open at the same place, and
// does nothing else: no plugin is made, nothing is drawn, nobody is asked.
const start = () => {
    const plugin = clientPlugin<Methods, Events>();
    const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
    const why = (e: unknown) => (e as Error)?.message ?? String(e);
    /** Who invited this account and by which invite, as the address says: a claim, until the invite's own record bears it out (invited.ts). */
    const asked = new URLSearchParams(window.location.search);
    const amount = (value: string) => `${display(value, 0)} ${SYMBOL}`;

    /** THE STEP IS OVER, whatever was chosen. In the dock: Home, please (the dock goes on). On a page of its own: Favor's page. */
    const done = async () => {
        if (await dock.ready) dock.open(dock.app, "/");
        else window.location.replace("/");
    };

    const extend = $<HTMLButtonElement>("extend");
    const skip = $<HTMLButtonElement>("skip");
    const status = $("status");
    const say = (text: string, bad = false) => {
        status.className = bad ? "fine bad" : "fine";
        status.textContent = text;
    };
    /** Nothing to offer here: one line of why, and the way on. */
    const only = (sub: string) => {
        $("sub").textContent = sub;
        for (const id of ["lines", "lines-back", "extend", "sign-in"]) $(id).hidden = true;
        $("fine").textContent = "";
        skip.textContent = "Continue";
        skip.classList.remove("ghost");
    };

    /** NOTHING TO RETURN: in the dock the step is passed over (the dock goes on); on a page of its own, one line of why. */
    const pass = async (sub: string) => {
        only(sub);
        if (await dock.ready) dock.open(dock.app, "/");
    };

    const begin = async (user: string | null | undefined) => {
        if (!user) {
            // NOBODY IS SIGNED IN. In the dock the account is the dock's and the way to sign in is its bar's; on a page
            // of its own: the network's sign-in.
            only("Sign in first.");
            if (await dock.ready) return;
            skip.textContent = "Not now";
            skip.classList.add("ghost");
            $("sign-in").hidden = false;
            return;
        }
        // THE INVITER IS WHO THE INVITE'S RECORD SAYS: used, for this account, paid for by them. Else nobody is named.
        const inviter = (await invitedBy(asked.get("inviter"), asked.get("invite"), user, (id) => plugin.call("made_by_invite", { id })))?.inviter;
        if (!inviter) return pass("Nobody was named to offer it to.");
        // The two accounts' tie in PSI, as the chain has it now; null where there is none.
        const tie = await plugin.call("tie", { peer: inviter, symbol: SYMBOL });
        const { shown, offer, back, already } = figures(tie?.shown_to_you, tie?.you_extend);
        if (already) return only(`You already extend @${inviter} ${amount(already)} of good will.`);
        // NO FAVOR OF THE INVITER'S IS ON RECORD: there is no "the same" to offer in return, and no figure is made up.
        if (!shown) return pass(`@${inviter} has no favor on record with you to return.`);

        $("sub").textContent = shown ? `Offer @${inviter} the same in return.` : `Offer @${inviter} good will in return.`;
        $("row-shown").hidden = !shown;
        if (shown) {
            $("shown-label").textContent = `Favor @${inviter} showed you`;
            $("shown-amt").textContent = amount(shown);
        }
        $("offer-label").textContent = `Good will to @${inviter}`;
        $("offer-small").textContent = shown ? "The same, offered in return" : "Offered by you";
        $("offer-amt").textContent = amount(offer);
        $("back-label").textContent = `Can flow back to @${inviter}`;
        $("back-small").textContent = shown ? `${amount(shown)} returning the favor, then ${amount(offer)} of good will` : `${amount(offer)} of good will`;
        $("back-amt").textContent = amount(back);
        $("fine").textContent = shown
            ? `Nothing leaves your account. @${inviter}'s good will made the gift possible; this is the same in return, so favors can pass through the two of you in either direction. Change or end it in Favor at any time.`
            : `Nothing leaves your account. It is how much favor you are willing to show @${inviter} before any comes back. Change or end it in Favor at any time.`;
        $("lines").hidden = $("lines-back").hidden = false;
        extend.textContent = `Extend ${amount(offer)}`;
        extend.hidden = false;
        extend.onclick = () => {
            extend.disabled = skip.disabled = true;
            say("Extending…");
            // (What the tie already says of passing favors on stays as it is; a new one passes them on and keeps nothing, as the inviter's does.)
            plugin.call("extend", { peer: inviter, symbol: SYMBOL, amount: offer, fee_ppm: tie?.your_fee_ppm ?? 0, forwarding: tie?.your_forwarding ?? true }).then(
                () => void done(),
                (e) => {
                    extend.disabled = skip.disabled = false;
                    say(`Not extended: ${why(e)}`, true);
                },
            );
        };
    };

    skip.addEventListener("click", () => void done());
    $("sign-in").addEventListener("click", () => void account.signIn().catch((e) => say(why(e), true)));

    // Once the plugin says who it runs as (in the dock: the dock's account, at once; no round for this app).
    let started = false;
    plugin.onState((state) => {
        if (started || state.status === "starting") return;
        started = true;
        begin(state.user).catch((e) => {
            only("Favor could not be read just now.");
            say(why(e), true);
        });
    });
};

if (!onlyInHome()) start();
