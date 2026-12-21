// Somebody's account, typed: the page's one rule for it (words.ts `accountTyped`, `ACCOUNT`). What goes on to the
// plugin is the account's name as the plugin takes it: lower case, and no "@" kept.
import { ACCOUNT, accountTyped } from "./words";

/** What is said where what was typed is no account's name. */
export const NOT_AN_ACCOUNT = "Enter the person's account name, such as alice.";
/** What is said where it is the account that is signed in. */
export const YOURSELF = "Choose somebody other than yourself.";

/**
 * What was typed as somebody's account: its name, or what is wrong, in words. `you`: the account that is signed
 * in, where the page says it; it is refused here, before anything is asked.
 */
export function whoTyped(text: string, you?: string): { account: string } | { wrong: string } {
    const account = accountTyped(text);
    if (!ACCOUNT.test(account)) return { wrong: NOT_AN_ACCOUNT };
    if (you !== undefined && account === you) return { wrong: YOURSELF };
    return { account };
}

/** Whether what is typed so far is already an account's name: only then is anything said or drawn of the person. */
export const named = (text: string): string | null => {
    const account = accountTyped(text);
    return ACCOUNT.test(account) ? account : null;
};
