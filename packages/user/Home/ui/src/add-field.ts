// "ADD AN APP": THE NAME FIELD OF THE LANDING PAGE.
//
// A person puts an app on their home screen by typing its account's name and pressing "Add" (Enter in the field is
// that press). It is the dock's own row, under the home screen; it needs no store and no other app.
//
// WHAT HOLDS, each by a test of this module's (add-field.test.ts):
//
//   - NOTHING BUT THE PERSON'S TYPING FILLS THE FIELD, and nothing but their press adds. What the mounted row hands
//     the dock is `draw` and `clear`: there is no way to hand it a name or a press, so no address, no link and no
//     app's message can. It listens for typing, for the form's one press and for "Try again", and sets no clock.
//   - ONLY AN ACCOUNT THAT EXISTS IS ADDED, BY THE CHAIN'S OWN ANSWER TO THAT PRESS. Every press asks the chain, once:
//     A KEPT ANSWER IS NEVER USED IN ITS PLACE (the dock lets a press join an asking about the same account that is
//     still in the air: the same question, still open). "No such account" adds nothing; "could not be asked" adds
//     nothing and concludes nothing, and the person's next press asks again. A name no account can have is not asked
//     about at all.
//   - WHAT IS ADDED IS THE VERY TEXT THE FIELD SHOWS: the field's text is the account's name as an account has it
//     (`addText`), so the person reads the name before they press. An answer for a text that is no longer in the
//     field, or that was in it before the account in use changed, adds nothing.
//   - NOTHING IS FETCHED FROM THE ACCOUNT'S HOST AND NOTHING IS FRAMED BY AN ADD: the row can ask where an account
//     stands (the dock's own question, of the accounts app's plugin and, through the dock's own host, of the owners'
//     service: roles-hooks.ts `standingOf`) and add a name to the list, and can do nothing else (`AddDoings`). The app's page is opened by the person, from the home screen.
//   - WHAT AN ADD WRITES IS THE ACCOUNT'S OWN LIST AND NOTHING ELSE (grid.ts `added`).
//
// "Add" is not offered (the button's own `disabled`) wherever the press would fail by what this device knows, and
// the line above the field says why. The line is ABOVE the field so that a list a browser draws under a field covers
// nothing the person has to read or press (common-lib quiet-field.ts).
//
// Nothing here draws by itself or knows the page: the parts are handed in (`mountAddField`), and so is everything
// the row does (`AddDoings`), as main.ts binds it.
import { quietField } from "../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { strayWords } from "./arrive";
import { CANT_APPS, type ListState, mayChange } from "./grid";
import { networkWords } from "./host-link";

/** The most the field holds. */
export const MAX_ADD_TEXT = 32;
/** The ids of the row's parts (index.html). The field's has no word a password manager reads. */
export const ADD_IDS = { form: "add-app", field: "add-app-field", go: "add-app-go", said: "add-app-said", again: "add-app-again" } as const;
/** The row's words. `example`: the field's placeholder, an example of what is typed. */
export const ADD_WORDS = {
    label: "Add an app",
    example: "chat",
    go: "Add",
    looking: (text: string) => `Looking for "${text}"…`,
    notOne: (text: string) => `"${text}" is not an account on this network.`,
    // (The dock's own words for it, where an address named the account: arrive.ts `strayWords`.)
    unasked: (text: string) => strayWords(text, "", "unread").line.trim(),
    already: (text: string) => `@${text} is already on your Home.`,
    full: "Your home screen is full.",
    loading: "Loading your apps…",
    added: (account: string) => `@${account} is on your Home now.`,
} as const;

/**
 * THE FIELD'S TEXT, from what was typed: THE ACCOUNT'S NAME EXACTLY AS IT WOULD BE ADDED. Lower case; spaces dropped;
 * one "@" at its start dropped (a name is often written with one); `MAX_ADD_TEXT` at the most. Whether it is a name
 * an account can have is not decided here: the line says so where it is not.
 */
export const addText = (typed: string): string => typed.replace(/\s+/g, "").replace(/^@/, "").toLowerCase().slice(0, MAX_ADD_TEXT);

/**
 * WHETHER AN ADD CAN BE MADE NOW, by what this device knows; and where not, why.
 *  - "no-network": the page's own host is not connected (the add is a write of the account's settings through it);
 *  - "loading": the account's list is still being read for the first time (grid.ts "copy"): it ends by itself;
 *  - "cant": the account's apps could not be loaded: the network could not be asked for the starting grid, or the add
 *    would write the account's first list and this device has not seen what the account's file holds;
 *  - "yes": exactly where "Add" and "Remove" are offered anywhere (grid.ts `mayChange`).
 */
export type May = "yes" | "no-network" | "loading" | "cant";
export const mayAdd = (of: { down: boolean; state: ListState; own: boolean; remote: boolean; fileRead: boolean }): May => (of.down ? "no-network" : of.state === "copy" ? "loading" : mayChange(of) ? "yes" : "cant");
/**
 * WHY NOT, as a line says it; undefined where it can be made. `again`: the press that asks for the apps again goes
 * with the line. (The same holds of a "Remove": what is offered where is one rule, grid.ts `mayChange`. The dock's
 * note over an app that cannot open says these words beside its "Remove from Home": arrive.ts `mutedRemove`.)
 */
export const whyNot = (may: May): { line: string; again?: true } | undefined =>
    may === "no-network" ? { line: networkWords(true) } : may === "loading" ? { line: ADD_WORDS.loading } : may === "cant" ? { line: CANT_APPS, again: true } : undefined;
/**
 * WHY AN APP THAT IS NOT ON THE HOME SCREEN CANNOT BE PUT THERE NOW, as the one line said beside a press that is not
 * offered; undefined: it can. What this device does not know comes first (`whyNot`); then a home screen that holds as
 * many apps as it can (`full`). For a press that needs no name typed and no asking of the chain: "Add to Home" in
 * the dock's line over the store's page (arrive.ts `carriedAdd`).
 */
export const cantAdd = (may: May, full: boolean): string | undefined => whyNot(may)?.line ?? (full ? ADD_WORDS.full : undefined);

/**
 * WHETHER THE ROW IS SHOWN on the landing page: somebody is signed in; the home screen is what the page shows, not
 * the store's list; and the home screen's own place does not already say that the apps could not be loaded, with
 * its own "Try again" (nothing is said twice).
 */
export const addRowShown = (of: { signedIn: boolean; store: boolean; cantInPlace: boolean }): boolean => of.signedIn && !of.store && !of.cantInPlace;

/**
 * WHETHER THE TAB'S ADDRESS IS LEFT FOR THE LANDING PAGE'S AFTER AN ADD: where it names the very account that was
 * added (`named`: desk.ts `parse` of the tab's address; the dock's line about that account was showing). The landing
 * page then shows the home screen with the new icon, and address and view agree; nothing is framed. An address that
 * names another account, or the landing page's own, stays.
 */
export const addLands = (named: { app: string } | undefined, account: string): boolean => named?.app === account;

/**
 * EVERYTHING THE ROW DOES OR ASKS, handed in. It is all the row can do: there is no doing here that opens a page,
 * makes a frame or asks anything of an account's own host.
 */
export type AddDoings = {
    /** Whether `text` is a name an account can have, by the chain's rule for a name. */
    isAccount(text: string): boolean;
    /** THE CHAIN IS ASKED whether there is such an account. Undefined (or a failure): it could not be asked. */
    standing(account: string): Promise<"exists" | "none" | undefined>;
    /** Whether the account is on the home screen already. */
    has(account: string): boolean;
    /** Whether the home screen holds as many apps as it can. */
    full(): boolean;
    /** Whether an add can be made now (`mayAdd`). */
    may(): May;
    /** THE ONE WRITE: the account at the end of the list. */
    add(account: string): void;
    /** "Try again", where the apps could not be loaded: they are asked for again. */
    again(): void;
};

/** What the row shows: the field's text, the line above it, whether "Try again" stands beside the line, and whether "Add" is not offered. */
export type AddShows = { text: string; line: string; again: boolean; disabled: boolean };

/**
 * THE ROW'S STATES, with nothing of the page in them. `draw`: what it shows changed with no event of the person's (the
 * chain answered).
 */
export const addField = (d: AddDoings, draw: () => void) => {
    /** The field's text. */
    let text = "";
    /** Counted with every change of the text and of the account in use: an answer to an asking begun before is dropped. */
    let turn = 0;
    /** The chain is being asked about the text, after the press. */
    let asking = false;
    /** The text the chain answered "no such account" for, and the one it could not be asked about: until the text changes. */
    let none: string | undefined;
    let unasked: string | undefined;
    /** The account just added: its line stands until the person types again. */
    let added: string | undefined;

    /**
     * WHAT THIS DEVICE KNOWS THAT STANDS AGAINST ADDING `name`, the first that holds; undefined: nothing does. None of
     * it is asked of the chain.
     */
    const against = (name: string): { line: string; again?: true } | undefined => {
        const not = whyNot(d.may());
        if (not) return not;
        if (!d.isAccount(name)) return { line: ADD_WORDS.notOne(name) };
        if (d.has(name)) return { line: ADD_WORDS.already(name) };
        if (d.full()) return { line: ADD_WORDS.full };
        return undefined;
    };
    const shows = (): AddShows => {
        // (Nothing typed: no line, but for the word of what was just added.)
        if (!text) return { text, line: added === undefined ? "" : ADD_WORDS.added(added), again: false, disabled: true };
        const stands = against(text);
        if (stands) return { text, line: stands.line, again: stands.again === true, disabled: true };
        // (The chain said "no such account" of this very text: the press is not offered for it again until it changes.)
        if (none === text) return { text, line: ADD_WORDS.notOne(text), again: false, disabled: true };
        if (asking) return { text, line: ADD_WORDS.looking(text), again: false, disabled: true };
        // (It could not be asked: nothing is concluded, and the same press asks again.)
        if (unasked === text) return { text, line: ADD_WORDS.unasked(text), again: false, disabled: false };
        return { text, line: "", again: false, disabled: false };
    };
    /** The text is another, or the account in use is: nothing that was asked or said of the one before stays. */
    const forget = () => {
        turn += 1;
        asking = false;
        none = unasked = added = undefined;
    };
    return {
        shows,
        /** THE PERSON TYPED: the field's text is what `addText` makes of it. */
        typed(raw: string): void {
            const now = addText(raw);
            if (now === text) return;
            text = now;
            forget();
        },
        /**
         * THE PRESS ("Add", or Enter in the field). Only where "Add" is offered. THE CHAIN IS ASKED about the field's
         * text; and where it says that the account exists, what this device knows is looked at once more, and the
         * account is added: the one write, and the field is emptied.
         */
        press(): void {
            if (shows().disabled) return;
            const account = text;
            const mine = turn;
            asking = true;
            unasked = undefined;
            draw();
            void d
                .standing(account)
                .then(
                    (said) => said,
                    () => undefined,
                )
                .then((said) => {
                    // (She typed on, or another account is in use: the answer is nobody's.)
                    if (mine !== turn) return;
                    asking = false;
                    if (said === "exists") {
                        if (!against(account)) {
                            d.add(account);
                            text = "";
                            added = account;
                        }
                    } else if (said === "none") none = account;
                    else unasked = account;
                    draw();
                });
        },
        /** "Try again", where the apps could not be loaded. */
        again: (): void => d.again(),
        /** ANOTHER ACCOUNT IS IN USE (a sign-out, a role entered or left): the field is emptied, and nothing asked or said for the one before stays. */
        clear(): void {
            text = "";
            forget();
        },
    };
};

/** The row's parts, as the page has them (index.html, by `ADD_IDS`). */
export type AddParts = { form: HTMLFormElement; field: HTMLInputElement; go: HTMLButtonElement; said: HTMLElement; again: HTMLButtonElement };

/**
 * THE ROW ON THE PAGE. The field is made nobody's sign-in (common-lib `quietField`). THE ONLY LISTENERS: the field's
 * `input`, the form's `submit` (one for the button and for Enter), and the press on "Try again".
 * WHAT IS HANDED BACK IS `draw` (what this device knows may have changed: shown anew) AND `clear` (another account is
 * in use), AND NOTHING ELSE.
 */
export const mountAddField = (parts: AddParts, doings: AddDoings): { draw(): void; clear(): void } => {
    quietField(parts.field, { example: ADD_WORDS.example, label: ADD_WORDS.label, id: ADD_IDS.field });
    const put = (now: AddShows): void => {
        // (The field's text is the name as it would be added: what was typed is replaced by it where they differ.)
        if (parts.field.value !== now.text) parts.field.value = now.text;
        parts.said.textContent = now.line;
        parts.again.hidden = !now.again;
        parts.go.disabled = now.disabled;
    };
    const row: ReturnType<typeof addField> = addField(doings, () => put(row.shows()));
    parts.field.addEventListener("input", () => {
        row.typed(parts.field.value);
        put(row.shows());
    });
    parts.form.addEventListener("submit", (event) => {
        event.preventDefault();
        row.press();
    });
    parts.again.addEventListener("click", () => row.again());
    put(row.shows());
    return {
        draw: () => put(row.shows()),
        clear: () => {
            row.clear();
            put(row.shows());
        },
    };
};
