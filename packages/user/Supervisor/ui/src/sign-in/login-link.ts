// "LOG IN", REACHED BY A LINK (`step=account&intent=login[&name=<account>]`): the first screen's form, and nothing
// else of the page. From the accounts' own button it comes with no name, and the name is typed. A page that knows
// which account the person is about to use (the node's admin page, after an account was handed to their passkey)
// adds `name`: the form then comes with that name in it, and "Log in" is the one press.
//
// AN ADDRESS IS WRITTEN BY ANYBODY. The name is the only thing taken from it, and only if it is an account's name
// to the letter (by the tree's one rule, as the form's own field takes a typed one: it may begin with a digit); it
// is put in the form's field, as if typed, and nothing is done with it until the person presses.
// A name that is not one is not taken: the form comes empty.
import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";

export interface LogInLink {
    /** The address asks for the log-in form. */
    screen: boolean;
    /** The account's name the form starts with; "" where the address gives none that is a name. */
    name: string;
}

export const logInLink = (query: URLSearchParams): LogInLink => {
    const screen = query.get("step") === "account" && query.get("intent") === "login";
    const names = query.getAll("name");
    const name = screen && names.length === 1 && accountNamePattern.test(names[0]) ? names[0] : "";
    return { screen, name };
};

/** The form's words. `signedIn`: the browser is signed in already, and came from its accounts. */
export const logInWords = (name: string, signedIn: boolean): { headline: string; lede: string; back: boolean } =>
    name
        ? { headline: `Log in as ${name}`, lede: "Your passkey signs you in.", back: signedIn }
        : { headline: "Log in to another account", lede: "Enter its username. Its passkey signs you in.", back: true };
