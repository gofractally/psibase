// "SWITCH TO IT": THE ONE THING A PAGE MAY ASK THE DOCK ABOUT WHO IS IN USE.
//
// The page of an auth service that just made an account for the person may ask the dock to go on as that account:
//
//     { dock: 1, type: "enter-account", account }
//
// THE DOCK DECIDES BY WHAT IT KNOWS ITSELF; nothing the page says is taken on its word but which account it means.
// (THE ASK NAMES NO TRANSACTION: a page is not told the id of the transaction it sent. The browser's host answers a
// plugin's send with the block and an empty id, packages/user/Supervisor/ui/src/host/frame.ts; an ask that had to
// name one was never heard on a node.) It is honoured only when ALL of these hold, and otherwise ignored, with a
// line on the console and no answer to the page:
//
//   (i)   IT COMES FROM A FRAME THE DOCK ITSELF MADE AND LOADED for an app, that app is in front, it is not an
//         approval page and not a document that went elsewhere by itself (main.ts: `pageOfWindow`, the origin the
//         browser reports, `left`); AND THAT APP IS THE ACCOUNT'S AUTH SERVICE, as the accounts service says now.
//         So a page can only ask about accounts its own service controls.
//   (ii)  THE PERSON PRESSED SOMETHING A MOMENT AGO, as the dock's own browser says (hosts-core.ts `pressedNow`:
//         `navigator.userActivation.isActive`, which a press inside the framed page sets for the pages above it and
//         no script can set). FAILS CLOSED: a browser that does not say is taken as no press, and the ask is
//         ignored there. THE LIMIT: a press ANYWHERE in the dock or the page a moment ago counts, not only the
//         press of that button; the browser does not say which.
//   (iii) THE ACCOUNT IS ONE THE PERSON MAY ACT AS, by the registry's answer for the account in use, asked NOW.
//   (iv)  THE ACCOUNT WAS MADE WHILE THAT FRAME WAS UP: it was NOT among the accounts the registry listed for the
//         account in use when the frame was made (the dock's own note of that moment, never the page's word). An
//         account the person could act as before is not entered this way: that is the account menu's. THE LIMIT:
//         the dock knows of no transaction; "made by this page" is held as "new to the person since this page was
//         up, and under this page's service".
//
// Then the dock runs the same step its own menu's row runs (main.ts `enterListed`), with the same confirmation of
// the role stack by the supervisor's frame.

// WHICH ACCOUNT IS MEANT, AND WHICH IS THE SAME (long names, gofractally/psibase#2608). The page names the account
// by its NAME: up to 24 characters, by the chain's own rule (shared-ui `accountNamePattern`). An account is a number,
// and a name whose code does not fit the number is hashed: the text of that number is `#...`, not the name, and it is
// that text the registry and the accounts service answer an account as. So what is asked is held against what they
// list BY NUMBER (`sameAccount`): the name and the text of its number are one account, and no two texts are compared.
import { accountNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { accountNumberFromString } from "../../../CommonApi/common/packages/common-lib/src/account-number";

export const ENTER_ACCOUNT = "enter-account";

/** Why an ask was not honoured. */
export type EnterRefusal = "not-a-loaded-frame" | "no-press" | "bad-ask" | "not-its-auth-service" | "not-listed" | "not-made-here";

/**
 * Whether two texts are ONE ACCOUNT: each a name or the text of a number (`#...`), compared as the numbers they are.
 * What is no account's text is the same as nothing, itself included.
 */
export const sameAccount = (one: string, other: string): boolean => {
    const number = accountNumberFromString(one);
    return number !== 0n && number === accountNumberFromString(other);
};

/** The registry's own row of `account` among `rows`, found by number; undefined: it lists none. */
export const listedRow = <R extends { account: string }>(rows: readonly R[], account: string): R | undefined => rows.find((row) => sameAccount(row.account, account));

/**
 * WHAT IS DECIDED THE MOMENT THE MESSAGE ARRIVES, before anything is asked of the node: the frame, the press, and
 * that the ask is one. The account it names, or why it is ignored.
 */
export const enterHeard = (heard: {
    /** The frame it came from, as the dock knows it; undefined: not a frame of the dock's making. */
    frame: { inFront: boolean; approval: boolean; left: boolean } | undefined;
    /** The dock's own browser says the person pressed something a moment ago. */
    pressed: boolean;
    account: unknown;
}): { account: string } | EnterRefusal => {
    if (!heard.frame || !heard.frame.inFront || heard.frame.approval || heard.frame.left) return "not-a-loaded-frame";
    if (heard.pressed !== true) return "no-press";
    if (typeof heard.account !== "string" || !accountNamePattern.test(heard.account)) return "bad-ask";
    return { account: heard.account };
};

/**
 * WHAT IS DECIDED ONCE THE NODE HAS ANSWERED: whether the dock goes on as `account`.
 *   `app`           the app of the frame that asked;
 *   `authService`   the account's auth service, as the accounts service says now (undefined: no such account, or it did not say);
 *   `listed`        the accounts the registry lists for the account in use, asked now;
 *   `listedAtLoad`  those it listed when the frame was made (undefined: the dock did not know then).
 * Each of these is an account's text as its source says it, a name or the text of a number: they are held against
 * one another by number (`sameAccount`).
 */
export const enterAsked = (asked: { app: string; account: string; authService: string | undefined; listed: readonly string[]; listedAtLoad: readonly string[] | undefined }): "enter" | EnterRefusal => {
    if (asked.authService === undefined || !sameAccount(asked.authService, asked.app)) return "not-its-auth-service";
    if (!listedRow(asked.listed.map((account) => ({ account })), asked.account)) return "not-listed";
    if (asked.listedAtLoad === undefined || asked.listedAtLoad.some((listed) => sameAccount(listed, asked.account))) return "not-made-here";
    return "enter";
};

/**
 * THE DOCK'S NOTE OF WHAT THE REGISTRY LISTED WHEN A FRAME WAS MADE, by frame. Taken when the frame is made if the
 * list is known then; if not, at the first list that is known afterwards (which, should an account have been made in
 * between, only makes that account one that cannot be entered this way).
 */
export const makeLoadNotes = <Id>() => {
    const notes = new Map<Id, { of: string; accounts: readonly string[] | undefined }>();
    return {
        /** A frame was made, for the account in use `of`; `accounts`: what is listed now, if known. */
        made(id: Id, of: string, accounts: readonly string[] | undefined) {
            notes.set(id, { of, accounts: accounts && [...accounts] });
        },
        /** The list for `of` is known (again): every frame that has none yet takes it. */
        known(of: string, accounts: readonly string[]) {
            for (const note of notes.values()) if (note.of === of && note.accounts === undefined) note.accounts = [...accounts];
        },
        gone(id: Id) {
            notes.delete(id);
        },
        /** What was listed for `of` when the frame `id` was made; undefined: not known, or the frame was made for another account. */
        of(id: Id, of: string): readonly string[] | undefined {
            const note = notes.get(id);
            return note && note.of === of ? note.accounts : undefined;
        },
    };
};

/**
 * Keep the creation page behind the first read of the registry. An unavailable
 * or truncated list is not evidence that an account is new. In that case the
 * page can still create accounts and the person can enter one from the menu.
 */
export const startCreation = async (
    read: () => Promise<readonly { account: string; more?: boolean }[]>,
    current: () => boolean,
    start: (listed: string[] | undefined) => void,
): Promise<void> => {
    if (!current()) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let listed: string[] | undefined;
    try {
        const rows = await Promise.race([read(), new Promise<undefined>((resolve) => { timer = setTimeout(() => resolve(undefined), 10_000); })]);
        if (rows && !rows.some((row) => row.more)) listed = rows.map((row) => row.account);
    } catch {
        // Fail closed. A later answer, after creation, cannot replace this baseline.
    } finally {
        clearTimeout(timer);
    }
    if (current()) start(listed);
};
