import { noteRound, notesFor } from "./arrival-does";
import { readDestination } from "./destination";
import { dockSignedOut } from "./device-mark";
import { finishedByThePage, grantText } from "./enter";
import { atNodeOwn, forNodeOwn } from "./node-own";
// The last step of a sign-in round, made so that it leaves no entry in the
// tab's history.
//
// The session goes to the app by a form post (main.ts `postSession`). A
// form submitted by a page that has finished loading ADDS an entry: Back
// from the app then lands on this page as it was in the middle of the
// round, which is no place to be. A navigation that a document starts
// before its load event REPLACES its entry. So the fields are kept for a
// moment and this page is loaded once more, in place of itself (`leaveBy`);
// this module, which runs before anything else of the page, finds them and
// submits the form at once (`submitting`). With every other hop of the
// round a replacement too, Back from the app goes to where the visitor was
// before the round.
//
// The fields are kept in this tab's sessionStorage, which only this origin
// reads, for the time of one page load; they are taken out before the form
// is submitted, and nothing is submitted for a record that is older than a
// few seconds or was not asked for by this page's own address (`last`).

const KEY = "psibase.sign-in.last-step.v1";
const MARK = "last";

interface Kept {
    action: string;
    fields: Record<string, string>;
    at: number;
}

/**
 * Posts the form. NOT TO ONE OF THE NODE'S OWN SERVICES (node-own.ts; gofractally/psibase#3386): a session is posted to
 * an app's host and to no other, whatever a record says. Then nothing is posted, and the answer is no.
 * `posting`: run as the form goes, and only then.
 */
const submit = (kept: Kept, posting?: () => void): boolean => {
    if (atNodeOwn(kept.action)) return false;
    const form = document.createElement("form");
    form.method = "POST";
    form.action = kept.action;
    form.hidden = true;
    for (const [name, value] of Object.entries(kept.fields)) {
        const input = document.createElement("input");
        input.type = "hidden";
        input.name = name;
        input.value = value;
        form.append(input);
    }
    (document.body ?? document.documentElement).append(form);
    posting?.();
    form.submit();
    return true;
};

// BACK FROM THE VAULT'S OWN PAGE (`vg=1`), in a browser where the round goes
// by it: that return is itself a fresh load of this page, and all that is
// left to do is the last step. It is made from here, before the load event,
// with what main.ts kept before the visitor left for the vault's page
// (`keepForVaultReturn`): one load less than coming back, working, and
// loading once more to post. Only when the address is the very one the
// vault's page was asked to come back to, the vault's page reports no
// refusal, and the record is the one kept a moment ago; anything else is
// left to main.ts (`resumeHandOver`), as before. The sealed grant, when the
// vault's page returned one, is in this address's fragment and goes on in
// the fragment of the app's entering page, and nowhere else.
//
// NOT AT ONCE where the vault's frame in this page is to be handed the
// account's signing key first, or the app's login is still to be made
// (enter.ts `finishedByThePage`; gofractally/psibase#3252): both need the
// page, and the session is posted after them (main.ts `resumeHandOver`).
const RETURN_KEY = "psibase.sign-in.hand-over.v1";

/** What main.ts keeps, for this tab, while the visitor is on the vault's own page on the way into the app. */
export interface HandOver {
    token: string;
    exp: number;
    visitorOnly: boolean;
    app: string;
    path: string;
    at: number;
    /** Where the last step posts to (enter.ts `lastStep`), and whether that is an app's entering page. */
    action?: string;
    entering?: boolean;
    again?: boolean;
    /** The address the vault's page was asked to come back to. */
    back?: string;
    /** The app's login is not this round's (quiet-entry.ts `takesLoginBack`): it stays where the vault's page gave the app's pages nothing. */
    loginStays?: boolean;
    /** The account the app is being entered as: whose key is carried back, and whose login is owed. */
    account?: string;
    /** The vault's frame in this page gave a request for the account's signing key to be carried to it (enter.ts): what comes back is handed to it before the session is posted. */
    keyAsked?: boolean;
    /** The app's login could not be made for want of that key and is OWED (enter.ts `owesLogin`): it is made when the visitor is back, before the session is posted. */
    loginOwed?: boolean;
}

export const keepForVaultReturn = (kept: HandOver) => window.sessionStorage.setItem(RETURN_KEY, JSON.stringify(kept));

const fromVaultPage = (): boolean => {
    const here = new URL(window.location.href);
    if (here.searchParams.get("vg") !== "1" || here.searchParams.has("vg_error")) return false;
    const raw = window.sessionStorage.getItem(RETURN_KEY);
    const kept = raw ? (JSON.parse(raw) as HandOver) : undefined;
    if (!kept || typeof kept.action !== "string" || typeof kept.back !== "string" || typeof kept.token !== "string") return false;
    if (!(Date.now() - kept.at < 10 * 60 * 1000)) return false;
    // (A record of a round into one of the node's own services is finished by nobody: left where it is for main.ts,
    // which refuses it too. enter.ts `returnsTo`.)
    if (forNodeOwn(kept)) return false;
    // (The page has something to do first: left to main.ts, with the record where it is.)
    if (finishedByThePage(kept)) return false;
    // THE DOCK SIGNED THE ROUND'S ACCOUNT OUT WHILE THE TAB WAS AWAY (device-mark.ts `dockSignedOut`: this browser's
    // record marks it, or the note of the sign-out names it; gofractally/psibase#3409): NOTHING IS POSTED. The round
    // began while the account was in, and asks nothing more of the page; posted here, the app would be entered as an
    // account that is in again only by its own log-in. Left to main.ts, with the record where it is: the note is
    // taken up there, and the return is read as one that brought no key (enter.ts `refusedReturn`), which ends on
    // the account's log-in.
    if (typeof kept.account === "string" && kept.account !== "" && dockSignedOut(kept.account)) return false;
    const sealed = grantText(new URLSearchParams(here.hash.slice(1)).get("vg"));
    here.searchParams.delete("vg");
    here.hash = "";
    if (here.href !== kept.back) return false;
    window.sessionStorage.removeItem(RETURN_KEY);
    // THE SESSION IS POSTED INTO THE APP BY THIS LOAD ITSELF: the tab's mark is written here, as main.ts writes it
    // where it posts (`postSession`), and under the name main.ts reads it by on the arrival that may follow: the
    // app's name AS THE ADDRESS HAS IT (arrival-does.ts R1; gofractally/psibase#3394).
    const notes = notesFor(readDestination(here.searchParams).app);
    return submit(
        {
            action: kept.action + (kept.entering && sealed ? `#grant=${sealed}` : ""),
            fields: {
                token: kept.token,
                path: kept.path,
                maxAge: String(Math.max(0, kept.exp - Math.floor(Date.now() / 1000))),
                ...(kept.visitorOnly ? { visitorOnly: "1" } : {}),
                ...(kept.again ? { again: "1" } : {}),
            },
            at: Date.now(),
        },
        () => noteRound(window.sessionStorage, notes, "posts", Date.now()),
    );
};

/** True when this page load is the last step and has left for the app: nothing else of the page is to run. */
export const submitting: boolean = (() => {
    try {
        if (fromVaultPage()) return true;
        if (!new URLSearchParams(window.location.search).has(MARK)) return false;
        const raw = window.sessionStorage.getItem(KEY);
        window.sessionStorage.removeItem(KEY);
        const kept = raw ? (JSON.parse(raw) as Kept) : undefined;
        if (!kept || typeof kept.action !== "string" || !(Date.now() - kept.at < 15_000)) return false;
        return submit(kept);
    } catch {
        return false;
    }
})();

/** Posts `fields` to `action` as a top-level form, in place of this page's entry in the history. */
export const leaveBy = (action: string, fields: Record<string, string>): void => {
    try {
        window.sessionStorage.setItem(KEY, JSON.stringify({ action, fields, at: Date.now() } satisfies Kept));
        const here = new URL(window.location.href);
        here.searchParams.set(MARK, "1");
        here.hash = "";
        window.location.replace(here.href);
    } catch {
        // No storage here: as before, at the cost of an entry in the history.
        submit({ action, fields, at: Date.now() });
    }
};
