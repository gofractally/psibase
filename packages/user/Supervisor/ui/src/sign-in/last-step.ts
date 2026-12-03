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

/** True when this page load is the last step and has left for the app: nothing else of the page is to run. */
export const submitting: boolean = (() => {
    try {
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
