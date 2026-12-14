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
    /** The accounts entered, in order: the first was entered by the person, each next one from the one before. */
    stack: readonly string[];
    /** The auth services, read from the chain: `auth[0]` the person's own, `auth[i + 1]` that of `stack[i]`. */
    auth: readonly string[];
};

const ACCOUNT = /^[a-z][a-z0-9-]{0,17}$/;

/** A stack and the services read for it, read strictly; undefined: no role is in use (or it is not one). */
export const actingOf = (person: string, stack: unknown, auth: unknown): Acting | undefined => {
    if (!ACCOUNT.test(person) || !Array.isArray(stack) || stack.length === 0 || stack.length > 8 || !stack.every((a): a is string => typeof a === "string" && ACCOUNT.test(a) && a !== person)) return undefined;
    if (!Array.isArray(auth) || auth.length !== stack.length + 1 || !auth.every((a): a is string => typeof a === "string" && ACCOUNT.test(a))) return undefined;
    return { person, account: stack[stack.length - 1], stack: [...stack], auth: [...auth] };
};

/**
 * The account the plugin and page of `channel` are told, where it is not the one the page's app is entered as
 * (`user`); undefined: they are told `user`, the person.
 *
 * AN ORDINARY APP is told the account in use (the top of the stack).
 * THE AUTH SERVICE OF AN ACCOUNT ON THE STACK is told THE RUNG DIRECTLY BELOW that account, never further down: for
 * the first account entered that is the person; for a deeper one it is the account it was entered from (the union's
 * service, while alice > larimerllc > tradeunion, is told larimerllc and never learns alice). Where a service is the
 * own one of several rungs, the deepest counts. The person's own auth service is told the person.
 * A service that is the auth service of no account on the stack is an ordinary app.
 */
export const toldAs = (acting: Acting | undefined, user: string, channel: { app: string; shell?: string; terminal?: boolean }): string | undefined => {
    if (!acting || !user || acting.person !== user) return undefined;
    // Only a channel the dock carries for an app it shows.
    if (channel.shell !== DOCK_APP || channel.terminal === true || channel.app === DOCK_APP) return undefined;
    const rung = acting.auth.lastIndexOf(channel.app) - 1;
    if (rung > 0) return acting.stack[rung - 1];
    // (rung 0: the first account's own service; rung -1: the person's own. Both: the person.)
    if (rung === 0 || rung === -1) return undefined;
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

/** The service of the transaction plugin on the call stack. */
export const TRANSACT_CALLER = "transact";
/** The service of the host's own plugins (`host:common`, `host:auth`, …) on the call stack. */
export const HOST_CALLER = "host";
/** The name the supervisor's own calls carry on the host's call stack (supervisor.ts `supervisorCall`). */
export const SUPERVISOR_CALLER = "supervisor";

/**
 * WHAT A LEGACY PLUGIN IS ANSWERED WHEN IT ASKS THE HOST WHO IS SIGNED IN (`host:accounts`), while the call it runs in
 * was made for an account the page is TOLD (a role in use; the dock's word for the page's app, by `toldAs`' rule).
 * Every plugin's call to another goes through the supervisor's one dispatcher, so the answer is the supervisor's to
 * give, and the accounts plugin (which would read the PERSON from its own records) is not run for it.
 *
 * `caller`: who calls, from the host's own call stack; the supervisor's OWN reads (who signs, whose token, whose
 * session) keep meaning the person and are never answered here. `told`: undefined, no role for this call (everything
 * runs as ever); else the account told, or `{ as: undefined }` where a role is in use and the dock named none.
 *
 * Answers: `run` (the accounts plugin answers, as ever); `answer` with the value; `refuse` (the call fails: rather
 * nothing than the person).
 */
export const legacySaid = (
    caller: string | undefined,
    told: { as: string | undefined } | undefined,
    intf: string | undefined,
    method: string,
): { do: "run" } | { do: "answer"; value: unknown } | { do: "refuse"; why: string } => {
    if (!told || caller === SUPERVISOR_CALLER) return { do: "run" };
    // (THE HOST'S OWN PLUGINS, `host:*`: they carry a plugin's request to the node and pick WHOSE TOKEN it bears.
    // Token, keys and consent stay the person's in a role, so they are answered as ever. Seen on a chain: answered
    // the role account, a layer's own plugin's query went out with no token at all, "sign-in required".)
    if (caller === HOST_CALLER) return { do: "run" };
    // (THE TRANSACTION'S OWN MACHINERY, `transact`: it asks who signs, and loads that account's auth plugin. Who
    // signs is the person, in a role too; a captured transaction is stopped before it is signed or pushed
    // (supervisor.ts `roleCapture`), and the dock names its sender. Seen on a chain: answered the role account, it
    // went for the role's auth plugin, which the call had not loaded, and the page's call failed before the capture.)
    if (caller === TRANSACT_CALLER) return { do: "run" };
    const no = (why: string) => ({ do: "refuse" as const, why });
    if (intf === "api" && method === "is-logged-in") return { do: "run" };
    // (`admin`: the accounts plugin itself answers only the network's own privileged plugins there, which keep the
    // session for everybody and are not the app's; they run as ever. Seen on a chain: the accounts app's plugin asks
    // `admin.get-connected-accounts` while a layer's auth plugin is asked the level.)
    if (intf === "admin") return { do: "run" };
    if (told.as === undefined) return no("who you act as is not known to this page");
    if (intf === "api" && method === "get-current-user") return { do: "answer", value: told.as };
    // (The accounts "connected" to the app: in a role, the one it is told and no other of the person's.)
    if (intf === "active-app" && method === "get-connected-accounts") return { do: "answer", value: [told.as] };
    // (Anything else, `active-app`'s login, logout, connect, disconnect, changes the PERSON's session: not while acting as another account.)
    return no("that is not done while you act as another account");
};

/**
 * WHOSE VAULT AN APP IS TOLD IT IS (`host:vault` `keys.status` and the ticket answers, which name the account and
 * the vault's page for it). The vault is the PERSON's; an app used in a role is told the account it is told for
 * everything else, and NO PAGE (its address names the person). `caller`: who called host:vault, from the host's own
 * stack; the supervisor's, the host's and the transaction's own plugins are answered the person, as in `legacySaid`.
 * Found by the walk that calls every such export from an app's page in a role (roles-x.mjs): the status answered
 * the person's name and the person's vault page to an ordinary app.
 */
export const vaultNamed = (caller: string | undefined, person: string, page: string, told: { as: string | undefined } | undefined): { account?: string; page?: string } => {
    if (!told || caller === SUPERVISOR_CALLER || caller === HOST_CALLER || caller === TRANSACT_CALLER) return { account: person, page };
    return told.as === undefined ? {} : { account: told.as };
};

/**
 * IN A ROLE THE VAULT GIVES AN APP NOTHING BUT ITS STATUS: THE ONE RULE, for whichever way an app's call would reach
 * the vault (a legacy plugin's `host:vault`, below; a client plugin's host call, host.ts `keysFor`). A role has no
 * keys of its own, and an app must not get material derived from the PERSON's secrets under the role's name.
 *
 * BY KIND, REFUSED BY DEFAULT. `kind` is what the call is classified as: "status" (it says only whether the vault
 * can be used: no key, no signature, nothing derived, no ticket) is answered; ANYTHING ELSE, a kind nobody has
 * classified included, is refused in the words. So a call added later is refused in a role unless somebody shows it
 * uses nothing of the person's secrets and names it "status".
 * `told`: undefined, no role (the vault is asked, as ever); else the account told.
 */
export const keysRefusal = (kind: unknown, told: { as: string | undefined } | undefined): string | undefined => {
    if (!told || kind === "status") return undefined;
    return `Keys are not available while acting as ${told.as ?? "another account"}`;
};

/**
 * THE RULE ABOVE FOR A LEGACY PLUGIN'S `host:vault`: every operation that reads or uses the person's secrets (the
 * public keys, `sign`, `derive-secret`, the seeds and their lists, the export / import / destroy tickets) is refused
 * in plain words BEFORE the vault is asked, so nothing is derived. The words, or undefined (the vault is asked, as
 * ever): no role, the status, or one of the three callers on the legacy call stack that keep meaning the person
 * (`legacySaid`).
 * (Settings sealed per person and role are the supervisor's to do later, not the app's.)
 */
export const vaultRefusal = (caller: string | undefined, op: unknown, told: { as: string | undefined } | undefined): string | undefined => {
    if (caller === SUPERVISOR_CALLER || caller === HOST_CALLER || caller === TRANSACT_CALLER) return undefined;
    return keysRefusal(op, told);
};
