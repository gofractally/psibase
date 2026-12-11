// A SUGGESTION: another app's plugin said "the user might want this account
// in their contacts" (`suggest` of the client plugin). The request's text is
// the account, a line break, the nickname the app offered, a line break, and
// where a person on a page of their own goes back to. These are the words
// the approval page says of one (approve.ts); nothing here asks anything.
import type { Asking } from "@/lib/plugin";

export type Suggestion = { account: string; nickname: string };

const ACCOUNT = /^[a-z][a-z0-9-]{0,17}$/;

/** The account and the nickname offered; undefined: the request is not a suggestion of an account. */
export const suggestionOf = (asking: Pick<Asking, "what" | "text"> | null | undefined): Suggestion | undefined => {
    if (!asking || asking.what !== "add") return undefined;
    const [account = "", nickname = ""] = asking.text.split("\n");
    return ACCOUNT.test(account) ? { account, nickname } : undefined;
};

export type Words = {
    title: string;
    about: string;
    /** The nickname can be typed. */
    naming: boolean;
    /** The main button's word; "": there is none. */
    add: string;
    /** The other button's word; "": there is none. */
    skip: string;
};

/**
 * What the page says. `asking`: the request, or null where nothing waits under that id. `user`: who is signed in;
 * `forUser`: who the address says the request is for. `known`: the account is one of the user's contacts already.
 */
export const wordsFor = (asking: Pick<Asking, "what" | "text" | "app"> | null | undefined, user: string | null | undefined, forUser: string | null, known: boolean): Words => {
    const none = { naming: false, add: "", skip: "" };
    if (!user) return { title: "Contacts", about: "Sign in first.", ...none };
    // (A request is shown only to the account it was made as.)
    if (forUser && forUser !== user) return { title: "Contacts", about: `This question is for @${forUser}. You are signed in as @${user}.`, ...none };
    if (!asking) return { title: "Nothing waits here", about: "It was answered already, or taken back.", ...none };
    const suggestion = suggestionOf(asking);
    if (!suggestion) return { title: "Contacts", about: `The ${asking.app} app asks for something that is answered in Contacts itself. Open Contacts to answer.`, ...none };
    const { account } = suggestion;
    if (known) return { title: `@${account} is one of your contacts`, about: `The ${asking.app} app suggested them. Nothing changes; it is told they are a contact of yours.`, naming: false, add: "OK", skip: "Not now" };
    return { title: `Add @${account} as a contact?`, about: `The ${asking.app} app suggests them. Your contacts stay on this device; it is told only whether you added them.`, naming: true, add: "Add contact", skip: "Not now" };
};
