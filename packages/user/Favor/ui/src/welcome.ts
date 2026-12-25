// Favor's welcome page. See welcome.html. A new account is shown the favor
// the account that invited it showed it, and offers the same good will in
// return, or not now. Either way the step is over: the page asks the dock
// for Home, and the dock, which leads the welcome, goes on
// (packages/user/Home/README.md, decision 21). At this app's own address it
// goes to Favor's own page instead.
//
// A VIEW OF FAVOR'S CLIENT PLUGIN, as Favor's page is: the figures are
// the plugin's `tie(inviter, unit)` in PSI, which is a unit by its code,
// and the press is its `extend(inviter, unit, amount, ...)`, the account's
// own ordinary command. An amount is a whole number of the unit's smallest
// steps, written for a person with the places the plugin's `units()` says
// the unit has (goodwill.mjs). It works the moment the account exists: the
// invite's favor is on record already, and extending needs nothing set up
// first. Nothing leaves the account: a favor is a non-binding accounting
// of good will.
//
// THE FIRST LINE'S FIGURE IS THE CHAIN'S: the favors the inviter has shown
// this account in PSI (`shown_to_you`). Where there is none on record the
// line is not drawn, and no figure is made up for it (goodwill.mjs).
import { account, clientPlugin, dock } from "@psibase/common-lib";

import { extending, read, written } from "./goodwill.mjs";
import { invitedBy } from "./invited";
import type { Done, Events } from "./plugin";

/** A whole number of a unit's smallest steps (the plugin's `u64`): a number, or decimal text where a number would not be exact. */
type Steps = number | string;
/** What this page reads of a tie as the plugin's `tie` gives it. */
type Tie = { shown_to_you: Steps; you_extend: Steps; your_fee_ppm: number; your_forwarding: boolean };
/**
 * THE CALLS THIS PAGE MAKES, as Favor's plugin declares them (client-plugin/api/src/lib.rs). They are written
 * here, and not taken from plugin.ts, until Favor's own page is brought over to units by code and whole-step
 * amounts too (gofractally/psibase#3147): plugin.ts still has the calls of before.
 */
type Calls = {
    made_by_invite: { args: { id: number }; result: boolean };
    units: { args: Record<string, never>; result: { code: number; letters: string; name: string; places: number }[] };
    tie: { args: { peer: string; unit: number }; result: Tie | null };
    extend: { args: { peer: string; unit: number; amount: string; fee_ppm: number; forwarding: boolean }; result: Done };
};

const plugin = clientPlugin<Calls, Events>();
const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const why = (e: unknown) => (e as Error)?.message ?? String(e);
/** Who invited this account and by which invite, as the address says: a claim, until the invite's own record bears it out (invited.ts). */
const asked = new URLSearchParams(window.location.search);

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
    // The two accounts' tie in PSI, as the chain has it now (null where there is none), and PSI as the plugin has it.
    const { unit, tie, shown, offer, back, already } = await read((method: "units" | "tie", args: never) => plugin.call(method, args), inviter);
    const amount = (steps: bigint) => `${written(steps, unit.places)} ${unit.letters}`;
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
        plugin.call("extend", extending(inviter, offer, tie)).then(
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
