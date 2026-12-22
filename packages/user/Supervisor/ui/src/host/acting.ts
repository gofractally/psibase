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
// whose consent and standing permissions are checked: the PERSON's, as the
// frame read them from the key store. "Told" is a name handed to the plugin
// and its page; it opens nothing, and an app never signs in a role by itself.
//
// WHO SENDS, AND WHO PAYS, WHAT IS SENT IN A ROLE (the owner's rule: direct
// send when one person's signatures are enough, a proposal when several must
// approve). The dock unwinds the send through the auth plugin of each account
// on the stack (`wrap`), and only the dock's own send reaches the vault
// (roles-wire.ts `whyNotSent`):
//   - the account's own auth service, step by step up its owners, answers
//     KEYS the person holds: ONE transaction whose every action is SENT BY
//     THE ENTERED ACCOUNT, as its app made them, signed with the person's own
//     key. The account is billed. The chain passes the question up the owners
//     (`auth-delg::checkAuthSys`) with that one claim.
//   - a step says several must approve: nothing is signed as the account. The
//     PERSON sends that layer's own action (a proposal), and pays for it.
// The key is the person's either way: there is no other in the vault.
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

import { accountNamePattern, appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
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
    /**
     * THE LEVEL EACH RUNG WAS CONFIRMED AT, as its own auth service's plugin said it for the one who entered it when
     * the dock said this role (`levels[i]` of `stack[i]`; undefined: none was kept). View is enough to enter an
     * account and read as it; ONLY "approve" LETS ANYTHING BE SIGNED AS IT (roles-wire.ts `whyNotSent`). Of this
     * entered role only: gone with it, kept nowhere else.
     */
    levels: readonly (string | undefined)[];
};

/**
 * NAMES, BY THE TREE'S SHARED RULES (packages/shared-ui/lib/account-form.ts: no pattern is written beside them).
 * THE PERSON AND EACH ACCOUNT ON THE STACK are accounts (`accountNamePattern`): a name may begin with a digit.
 * AN AUTH SERVICE is held to an app's name (`appNamePattern`: the same, and a letter first), as every service is
 * that this host loads a plugin of (the broker's `valid_app`): its plugin is asked, it is matched against the app
 * of a channel (`toldAs`), and its page is at its own address.
 */
const ACCOUNT = accountNamePattern;
const SERVICE = appNamePattern;

/** A stack, the services read for it and the level each rung's service said, read strictly; undefined: no role is in use (or it is not one). */
export const actingOf = (person: string, stack: unknown, auth: unknown, levels?: unknown): Acting | undefined => {
    if (!ACCOUNT.test(person) || !Array.isArray(stack) || stack.length === 0 || stack.length > 8 || !stack.every((a): a is string => typeof a === "string" && ACCOUNT.test(a) && a !== person)) return undefined;
    if (!Array.isArray(auth) || auth.length !== stack.length + 1 || !auth.every((a): a is string => typeof a === "string" && SERVICE.test(a))) return undefined;
    // (Levels that are not one for each rung, or not a level: none is kept, and nothing is signed as any rung.)
    const said: unknown[] = Array.isArray(levels) && levels.length === stack.length ? levels : [];
    return { person, account: stack[stack.length - 1], stack: [...stack], auth: [...auth], levels: stack.map((_, i) => (said[i] === "view" || said[i] === "propose" || said[i] === "approve" ? said[i] : undefined)) };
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
 * WHY A STACK THE DOCK SAID IS NOT CONFIRMED, AS A CODE (the dock acts on the code, never on the words):
 *   "unread":  IT COULD NOT BE READ. A read of the chain or of an auth service's plugin FAILED (the node did not
 *              answer, the plugin could not be run). Nothing is known about whether the person may act there, and
 *              nothing is concluded: the dock keeps the stack, sends nothing, and asks again.
 *   "refused": IT WAS READ, AND IT DOES NOT SAY THIS PERSON MAY: the chain names no such account or no service for
 *              it, or the account's own service says a level below View. The dock leaves the role.
 */
export type NotConfirmed = { code: "unread" | "refused"; message: string };
/** What one read came to: it failed (`failed`), or its answer (`read`, which may be "none": undefined). */
export type Read<T> = { failed: true; why?: string } | { failed?: undefined; read: T };
/** `asking`, as a `Read`: whatever way it fails, it could not be read. */
export const readOf = <T>(asking: Promise<T>): Promise<Read<T>> =>
    asking.then(
        (read) => ({ read }),
        (failure: unknown) => ({ failed: true, why: `${String((failure as { producer?: unknown } | null)?.producer ?? "")}: ${String((failure as Error | null)?.message ?? failure)}`.slice(0, 160) }),
    );
/**
 * WHETHER THE NODE ANSWERED A REQUEST a plugin made: any status it sent, the refusals among them. NOT ANSWERED: the
 * request never came back (`undefined`: it failed on the way; 0), or what came back says the node could not be
 * reached or was not ready (502, 503, 504).
 */
export const nodeAnswered = (status: number | undefined): boolean => status !== undefined && status !== 0 && status !== 502 && status !== 503 && status !== 504;
/**
 * A failure of a call the frame made into a plugin: its words, the service whose plugin produced it where one did,
 * and whether a request the call made went unanswered by the node.
 */
export const failedBy = (message: string, producer: unknown, unanswered = false): Error => Object.assign(new Error(message), { unanswered }, typeof producer === "string" && producer ? { producer } : {});
/**
 * A FAILED CALL INTO AN AUTH SERVICE'S PLUGIN (its `level`): WAS SOMETHING READ? Yes where A PLUGIN PRODUCED THE
 * FAILURE (it ran: the service's own, or one it called, the host's door to the node among them) AND THE NODE ANSWERED
 * EVERY REQUEST THE CALL MADE: the service, or the node for it, said no (a query it does not answer for this person
 * comes back as an error of the query). That is read, and it does not say the person may. A failure nobody's plugin
 * produced (it could not be loaded or run), or one in a call where a request went unanswered, is a read that failed.
 */
export const answeredNo = (failure: unknown): boolean => {
    const f = failure as { producer?: unknown; unanswered?: unknown } | null;
    return typeof f?.producer === "string" && f.producer !== "" && f.unanswered === false;
};
/**
 * THE VERDICT ON A STACK from the reads the frame made for it: `own`, the person's own auth service; `rungs`, for
 * each account entered, its auth service and the level that service's plugin says for the one who entered it.
 * Undefined: confirmed. A REFUSAL THAT WAS READ COUNTS BEFORE A READ THAT FAILED: where one rung says "none" the
 * stack is refused whatever else could not be read; only a stack with nothing against it and something unread is
 * "unread".
 */
export const stackVerdict = (own: Read<string | undefined>, rungs: readonly Read<{ service: string; level: string | undefined } | undefined>[]): NotConfirmed | undefined => {
    if (rungs.length === 0) return { code: "refused", message: "not a role the host can read" };
    const answered = rungs.filter((rung) => !rung.failed);
    if ((!own.failed && !own.read) || answered.some((rung) => !rung.read?.service)) return { code: "refused", message: "the chain names no sign-in service for an account on the way" };
    if (answered.some((rung) => !mayBeTold([rung.read?.level]))) return { code: "refused", message: "the account's own sign-in service does not say this person may see it" };
    // (The words name the first read that failed, for whoever reads the console; the dock acts on the code alone.)
    const first = [own, ...rungs].find((read) => read.failed) as { why?: string } | undefined;
    if (first) return { code: "unread", message: `the sign-in service of an account on the way could not be read${first.why ? ` (${first.why})` : ""}` };
    return undefined;
};

/**
 * WHERE A CLIENT PLUGIN'S TRANSACTION GOES. `told`: the plugin that made it was told a role account (so what it
 * packed names that account). `dock`: what the dock answered when asked whether a role is in use (undefined: NOBODY
 * WAS ASKED, because no dock stands above this frame's page: roles-submit.ts `askedFor`). A dock that was asked and
 * did not answer is not asked of here: nothing is sent, whatever the plugin was told (roles-submit.ts `sendOrHand`).
 *   "sign"     no role anywhere: signed with the person's key, as ever
 *   "dock"     the dock unwinds it through the role's auth service (`wrap`); nothing is signed here
 *   "nothing"  the two disagree, or nobody was asked for a plugin that was told a role: NOTHING is sent.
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
 * `sendAs`: set for the one call that is the dock's own send as an account the person entered; the transaction's own
 * plugin, and no other caller, is then answered that account.
 *
 * Answers: `run` (the accounts plugin answers, as ever); `answer` with the value; `refuse` (the call fails: rather
 * nothing than the person).
 */
export const legacySaid = (
    caller: string | undefined,
    told: { as: string | undefined } | undefined,
    intf: string | undefined,
    method: string,
    sendAs?: string,
): { do: "run" } | { do: "answer"; value: unknown } | { do: "refuse"; why: string } => {
    if (caller === SUPERVISOR_CALLER) return { do: "run" };
    // (THE TRANSACTION'S OWN MACHINERY, `transact`: it asks who is signed in, makes that account the sender of what
    // is added, and has that account's own auth plugin name the claim and make the proof. THAT IS THE PERSON, in a
    // role too, for every call but one: THE DOCK'S OWN SEND AS AN ACCOUNT THE PERSON ENTERED (`sendAs`: supervisor.ts
    // `rolesSend`, after roles-wire.ts `whyNotSent`; set by nothing an app or a plugin can reach). Then it is answered
    // THAT ACCOUNT, so the transaction's actions are the account's and the claim comes from the account's own auth
    // service, which passes the question to its owner's. An app's call in a role is captured before it is signed or
    // pushed (supervisor.ts `roleCapture`) and is answered the person here, as ever.)
    if (caller === TRANSACT_CALLER) return sendAs !== undefined && intf === "api" && method === "get-current-user" ? { do: "answer", value: sendAs } : { do: "run" };
    if (!told) return { do: "run" };
    // (THE HOST'S OWN PLUGINS, `host:*`: they carry a plugin's request to the node and pick WHOSE TOKEN it bears.
    // Token, keys and consent stay the person's in a role, so they are answered as ever. Seen on a chain: answered
    // the role account, a layer's own plugin's query went out with no token at all, "sign-in required".)
    if (caller === HOST_CALLER) return { do: "run" };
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
