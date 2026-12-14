// WHO AN APP'S PLUGIN IS TOLD IT RUNS AS, WHILE A ROLE IS IN USE.
//
// The person may use the dock as another account (a role). An app then sees
// ONLY THE ROLE ACCOUNT: its page is told it by the dock, and its client
// plugin is told it here (`host::user()`, the host's state, the session the
// page asks for), so that what the plugin packs into an action names the
// account that sends it. The same app presents the same thing whichever of the
// account's people is looking.
//
// WHAT DOES NOT CHANGE: whose token the app's queries carry, whose keys sign,
// whose consent and standing permissions are checked, who pays: the PERSON's,
// as the frame read them from the key store. "Told" is a name handed to the
// plugin and its page; it opens nothing.
//
// WHO SAYS A ROLE IS IN USE: the dock's page, on its own channel, for the
// account it is signed in as (frame.ts `roles-use`). It names the role account
// and the auth services of the accounts on the stack the person entered.
//
// WHO IS TOLD THE ROLE: the plugin of an app the dock shows (a channel the
// dock carries for that app). NOT the dock's own plugin, not the terminal
// page, not a page outside the dock, and NOT the auth service of an account on
// the stack: those services are the one place that learns the person (their
// plugin is handed account and parent by `wrap`, and their own page acts for
// the person who is looking). An auth service that is on no account of the
// stack is an app like any other: it is told the role, never the person.

import { DOCK_APP } from "./origin";

export type Acting = {
    /** The account the dock is signed in as. */
    person: string;
    /** The role account in use (the top of the stack). */
    account: string;
    /** The auth services of the accounts on the stack, the person's own included. */
    auth: readonly string[];
};

const ACCOUNT = /^[a-z][a-z0-9-]{0,17}$/;

/** The dock's `roles-use`, read strictly; undefined: no role is in use (or what was said is not one). */
export const actingOf = (person: string, account: unknown, auth: unknown): Acting | undefined => {
    if (typeof account !== "string" || !ACCOUNT.test(account) || account === person || !ACCOUNT.test(person)) return undefined;
    if (!Array.isArray(auth) || auth.length > 16 || !auth.every((a): a is string => typeof a === "string" && ACCOUNT.test(a))) return undefined;
    return { person, account, auth: [...auth] };
};

/**
 * The account the plugin and page of `channel` are told, where it is not the one the page's app is entered as
 * (`user`); undefined: they are told `user`, as ever.
 */
export const toldAs = (acting: Acting | undefined, user: string, channel: { app: string; shell?: string; terminal?: boolean }): string | undefined => {
    if (!acting || !user || acting.person !== user) return undefined;
    // Only a channel the dock carries for an app it shows.
    if (channel.shell !== DOCK_APP || channel.terminal === true || channel.app === DOCK_APP) return undefined;
    // The auth services of the stack learn the person.
    if (acting.auth.includes(channel.app)) return undefined;
    return acting.account;
};

/**
 * THE LEVEL BOUND: a role is told to an app only when, at each step of the stack, the auth service of the account
 * entered says the one who entered it has AT LEAST View there (its plugin's `level`, asked when the dock says the
 * role, never remembered). `levels`: that answer for each step, in order; undefined where a service gave none.
 */
export const mayBeTold = (levels: readonly (string | undefined)[]): boolean => levels.length > 0 && levels.every((level) => level === "view" || level === "propose" || level === "approve");

/**
 * WHERE A CLIENT PLUGIN'S TRANSACTION GOES. `told`: the plugin that made it was told a role account (so what it
 * packed names that account). `dock`: what the dock answered when asked whether a role is in use (undefined: it did
 * not answer).
 *   "sign"     no role anywhere: signed with the person's key, as ever
 *   "dock"     the dock unwinds it through the role's auth service (`wrap`); nothing is signed here
 *   "nothing"  the two disagree, or the dock did not answer for a plugin that was told a role: NOTHING is sent.
 *              What a plugin made as a role never reaches the vault with the person's key as if it were the role's.
 */
export const whereItGoes = (told: boolean, dock: boolean | undefined): "sign" | "dock" | "nothing" => (told ? (dock === true ? "dock" : "nothing") : dock === true ? "nothing" : "sign");

/** How a host is named among the frame's hosts and among the shared workers: one for each (user, told). */
export const hostKey = (user: string, told: string | undefined): string => (told ? `${user}>${told}` : user);
