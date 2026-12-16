import { grantText } from "./enter";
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

const submit = (kept: Kept) => {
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
    form.submit();
};

// BACK FROM THE VAULT'S OWN PAGE (`vg=1`), in a browser where the round goes
// by it: that return is itself a fresh load of this page, and all that is
// left to do is the last step. It is made from here, before the load event,
// with what main.ts kept before the visitor left for the vault's page
// (`keepForVaultReturn`): one load less than coming back, working, and
// loading once more to post. Only when the address is the very one the
// vault's page was asked to come back to, the vault's page reports no
// refusal, and the record is the one kept a moment ago; anything else is
// left to main.ts (`resumeHandOver`), as before. So is a return on which the
// app's sign-in is still to be taken (`login`, vault-login.ts): taking it is
// requests this page cannot make before its load event, so that round has
// one load more. The sealed grant, when the
// vault's page returned one, is in this address's fragment and goes on in
// the fragment of the app's entering page, and nowhere else.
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
    /**
     * The vault's page was asked for `account`'s sign-in to the app too (vault-login.ts): it is taken and exchanged
     * on the way back, which is main.ts's to do (`resumeHandOver`), before the last step.
     */
    login?: boolean;
    account?: string;
}

export const keepForVaultReturn = (kept: HandOver) => window.sessionStorage.setItem(RETURN_KEY, JSON.stringify(kept));

const fromVaultPage = (): boolean => {
    const here = new URL(window.location.href);
    if (here.searchParams.get("vg") !== "1" || here.searchParams.has("vg_error")) return false;
    const raw = window.sessionStorage.getItem(RETURN_KEY);
    const kept = raw ? (JSON.parse(raw) as HandOver) : undefined;
    if (!kept || typeof kept.action !== "string" || typeof kept.back !== "string" || typeof kept.token !== "string") return false;
    if (!(Date.now() - kept.at < 10 * 60 * 1000)) return false;
    // (A sign-in waits to be taken first: not from here, which only posts. The record stays for main.ts.)
    if (kept.login) return false;
    const sealed = grantText(new URLSearchParams(here.hash.slice(1)).get("vg"));
    here.searchParams.delete("vg");
    here.hash = "";
    if (here.href !== kept.back) return false;
    window.sessionStorage.removeItem(RETURN_KEY);
    submit({
        action: kept.action + (kept.entering && sealed ? `#grant=${sealed}` : ""),
        fields: {
            token: kept.token,
            path: kept.path,
            maxAge: String(Math.max(0, kept.exp - Math.floor(Date.now() / 1000))),
            ...(kept.visitorOnly ? { visitorOnly: "1" } : {}),
            ...(kept.again ? { again: "1" } : {}),
        },
        at: Date.now(),
    });
    return true;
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
        submit(kept);
        return true;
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
