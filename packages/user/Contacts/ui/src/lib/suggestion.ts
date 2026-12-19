// WHAT ANOTHER APP ASKED CONTACTS, in the words the approval page says
// (approve.ts). There are three kinds (the client plugin's `what`), and the
// page answers EVERY ONE IN PLACE: no kind ends on a sentence with nothing
// to press.
//   - "add" (`suggest`): "the user might want this account in their
//     contacts". The request's text is the account, a line break, the
//     nickname the app offered, a line break, and where a person on a page
//     of their own goes back to.
//   - "resolve": the app wants to ask which account a name stands for, from
//     now on. Allow, or Not now.
//   - "pick": the user chooses one of their contacts for the app, or nobody.
// Nothing here asks anything.
import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import type { Asking } from "@/lib/plugin";

export type Suggestion = { account: string; nickname: string };

const ACCOUNT = accountNamePattern;

/** The account and the nickname offered; undefined: the request is not a suggestion of an account. */
export const suggestionOf = (asking: Pick<Asking, "what" | "text"> | null | undefined): Suggestion | undefined => {
    if (!asking || asking.what !== "add") return undefined;
    const [account = "", nickname = ""] = asking.text.split("\n");
    return ACCOUNT.test(account) ? { account, nickname } : undefined;
};

/** The three kinds of request (the client plugin's `what`): every one has an answer on the approval page. */
export const KINDS = ["add", "resolve", "pick"] as const;

export type Words = {
    title: string;
    about: string;
    /** The small print under the buttons; "": none. */
    more: string;
    /**
     * Which answer the page's buttons give: "add" a suggestion's (`answer_suggestion`), "resolve" the permission's
     * (`answer_request`), "pick" one contact or nobody (`choose`: the page lists the contacts, each a button);
     * "none": there is nothing to answer here (nobody signed in, another account, no request).
     */
    answer: "add" | "resolve" | "pick" | "none";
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
 * A WAITING REQUEST SHOWN TO THE ACCOUNT IT IS FOR ALWAYS HAS A BUTTON (suggestion.test.ts, over every kind).
 */
export const wordsFor = (asking: Pick<Asking, "what" | "text" | "app"> | null | undefined, user: string | null | undefined, forUser: string | null, known: boolean): Words => {
    const none = { more: "", answer: "none" as const, naming: false, add: "", skip: "" };
    if (!user) return { title: "Contacts", about: "Sign in first.", ...none };
    // (A request is shown only to the account it was made as.)
    if (forUser && forUser !== user) return { title: "Contacts", about: `This question is for @${forUser}. You are signed in as @${user}.`, ...none };
    if (!asking) return { title: "Nothing waits here", about: "It was answered already, or taken back.", ...none };
    const { app } = asking;
    if (asking.what === "resolve") {
        // What the plugin does (client-plugin `resolve`, `answer_request`): once allowed, each name the app asks about
        // is answered with ONE account (a contact of that account name, else the contact with that nickname, else the
        // account of that name on the network) or with "none". The list is never given, but nothing bounds how many
        // names it asks. The permission is a row kept on this device for this account and this app until `revoke`
        // (the Contacts page, "Apps that may look up names"); a refusal is kept until the plugin starts again.
        const first = asking.text.trim();
        return {
            title: `Let the ${app} app look up names in your contacts?`,
            about: `${first ? `It asks who “${first}” is. ` : ""}Allowed, it is told which account a name stands for: a nickname you gave a contact, or an account's own name. It never gets your list.`,
            more:
                `It may ask about any name, as often as it likes. It stays allowed on this device until you take it back in Contacts, under “Apps that may look up names”. ` +
                `Not now keeps nothing: it may ask you again another time.`,
            answer: "resolve",
            naming: false,
            add: "Allow",
            skip: "Not now",
        };
    }
    if (asking.what === "pick")
        return {
            title: `Choose a contact for the ${app} app`,
            about: `It gets the account of the one you press, this once, and nothing else of your contacts.`,
            more: "Nothing is remembered: it asks again the next time it wants one.",
            answer: "pick",
            naming: false,
            add: "",
            skip: "Nobody",
        };
    // (A kind this page does not know: the plugin keeps none, so nothing waits that could be answered.)
    if (asking.what !== "add") return { title: "Nothing waits here", about: `The ${app} app asked for something Contacts does not do.`, ...none };
    const suggestion = suggestionOf(asking);
    // (A suggestion of what is not an account's name: it is said no to, and is then gone.)
    if (!suggestion) return { title: "Contacts", about: `The ${app} app suggested a contact, but not by an account's name. Nothing is added.`, more: "", answer: "add", naming: false, add: "", skip: "Not now" };
    const { account } = suggestion;
    if (known) return { title: `@${account} is one of your contacts`, about: `The ${app} app suggested them. Nothing changes; it is told they are a contact of yours.`, more: "", answer: "add", naming: false, add: "OK", skip: "Not now" };
    return { title: `Add @${account} as a contact?`, about: `The ${app} app suggests them. Your contacts stay on this device; it is told only whether you added them.`, more: "", answer: "add", naming: true, add: "Add contact", skip: "Not now" };
};
