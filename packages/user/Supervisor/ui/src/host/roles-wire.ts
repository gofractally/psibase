// THE DOCK'S TWO REQUESTS FOR A SEND IN A ROLE, as they cross between the dock's page and this frame, and the rules
// they are held to here (agents/app/notes/roles/auth-plugin-contract.wit; plugin/roles-host.ts has the plugins' side).
//
//   roles-wrap { account, parent?, actions, said? }  the auth plugin of `account` is asked to wrap. WHICH PLUGIN IS
//       THE HOST'S TO SAY, from the chain (accounts service -> authService): the dock names the account, never a
//       service, so the whole of what the account sends is handed to that account's own auth plugin and no other.
//   roles-send { account, actions }  what the layer at the bottom is to sign, sent as the signed-in person. Only
//       actions of `account`'s own auth service (the layer that answered them) are sent this way.
//
//   roles-working { account, actions: [one] }  after a send: the auth plugin of `account` is asked its `working-on`
//       for that action (does it keep it waiting). Null: it could not be asked.
//
// Bytes cross as lowercase hex. Only the dock's own channel may ask either.
import { accountNamePattern, appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";

export interface WireAction {
    sender: string;
    service: string;
    method: string;
    /** The method's argument as its service packed it: lowercase hex. */
    data: string;
}
/**
 * A KEY OF A LAYER'S SET, as the dock is told it: THE ID OF THE CODE THAT CHECKS ITS SIGNATURES (`checker`: the 8
 * bytes a claim for the key carries) beside the key as that code reads it (`data`). Both lowercase hex, as every
 * byte on this wire. An id names no account: no verify service's name crosses here, and nothing joins the two.
 */
export interface WireKey {
    checker: string;
    data: string;
}
/** A plugin's answer to `wrap`, as the dock is told it. */
export type WireAnswer =
    | { kind: "parent-actions"; actions: WireAction[] }
    | { kind: "keys"; keys: WireKey[]; needed: number }
    | { kind: "refused"; reason: string }
    // (`reason`: WHY THE PLUGIN ASKS where it could not look at the account's own keys, in its own words, for the
    // person: supervisor:roles `ask-page.reason`. No member where it gave none.)
    | { kind: "ask"; path: string; reason?: string };

/**
 * NAMES, BY THE TREE'S SHARED RULES (packages/shared-ui/lib/account-form.ts: no pattern is written beside them).
 * AN ACCOUNT (the one acted as, its parent, a rung of the stack, an action's sender) is `accountNamePattern`: a name
 * may begin with a digit. A SERVICE (an action's) is held to an app's name (`appNamePattern`: the same, and a letter
 * first), as the dock holds the service of every action it is handed and the broker every service it loads a
 * plugin of or takes evidence for (`valid_app`). (A key's checker is no name: `CHECKER_BYTES`, below.)
 */
const ACCOUNT = accountNamePattern;
const SERVICE = appNamePattern;
const METHOD = /^[A-Za-z][A-Za-z0-9_]{0,31}$/;
const HEX = /^(?:[0-9a-f]{2})*$/;
export const MAX_ACTIONS = 16;

/** The dock's four requests about a send in a role. */
export type RolesAsk = "roles-wrap" | "roles-send" | "roles-render" | "roles-working";
/**
 * WHO MAY ASK ANY OF THEM: the dock's own page, on its own channel (the view of no app, and not the terminal's), for
 * the account it is signed in as. `app`: the app of the page's origin; `channel`: the channel the request came on;
 * `user`: who the page's host is signed in as (none: nobody); `as`: who the request says it is for. Undefined: it
 * may; else the refusal's words, which the dock is answered (`{ ok: false, message }`) and nothing is asked of any plugin.
 */
export const whyNotTheDocks = (dock: string, from: { app: string; channel: { app: string; shell?: string; terminal?: boolean }; user: string | undefined }, as: unknown): string | undefined => {
    if (from.app !== dock || from.channel.app !== dock || from.channel.shell !== undefined || from.channel.terminal === true) return "only the dock unwinds a send";
    if (!from.user || as !== from.user) return "this page is not signed in as that account";
    return undefined;
};
/** `roles-render` and `roles-working` are about ONE action. Undefined: the count is right for the request. */
export const whyNotCounted = (ask: RolesAsk, actions: number): string | undefined => ((ask === "roles-render" || ask === "roles-working") && actions !== 1 ? "one action is described at a time" : undefined);
/**
 * WHAT AN AUTH PLUGIN'S `working-on` SAID, as the dock is told it: one of the hook's four states, with the service
 * asked. Undefined: no word of the four (the dock then concludes nothing; never "none").
 */
export const workingOf = (service: string, said: unknown, headline: (said: unknown) => string, sitePath: (said: unknown) => string | undefined): { service: string; state: "none" | "deciding" | "sent" | "declined"; headline: string; link: string | null } | undefined => {
    const of = said as { state?: unknown; headline?: unknown; link?: unknown } | null | undefined;
    const state = of?.state;
    if (state !== "none" && state !== "deciding" && state !== "sent" && state !== "declined") return undefined;
    return { service, state, headline: headline(of?.headline), link: sitePath(of?.link) ?? null };
};
export const MAX_DATA = 256 * 1024;
export const MAX_SAID = 64 * 1024;
/** How long the id of a checker's code is: the 8 bytes a claim carries (the beginning of the hash of the code). */
const CHECKER_BYTES = 8;
/** The members of a key as an auth plugin answers one (host:types `claim`): these two and no other. */
const KEY_MEMBERS: readonly string[] = ["checker", "rawData"];

export const toHex = (bytes: Uint8Array): string => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
export const fromHex = (hex: string): Uint8Array => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));
export const isAccount = (said: unknown): said is string => typeof said === "string" && ACCOUNT.test(said);
const isService = (said: unknown): said is string => typeof said === "string" && SERVICE.test(said);

/** The actions of a request, read strictly; undefined: not actions. */
export const actionsOf = (said: unknown): WireAction[] | undefined => {
    if (!Array.isArray(said) || said.length === 0 || said.length > MAX_ACTIONS) return undefined;
    const out: WireAction[] = [];
    for (const one of said as Partial<WireAction>[]) {
        if (!one || !isAccount(one.sender) || !isService(one.service) || typeof one.method !== "string" || !METHOD.test(one.method)) return undefined;
        if (typeof one.data !== "string" || !HEX.test(one.data) || one.data.length > 2 * MAX_DATA) return undefined;
        out.push({ sender: one.sender, service: one.service, method: one.method, data: one.data });
    }
    return out;
};
/** What a page said to its plugin (`said`): hex, bounded; undefined: none, or not that. */
export const saidOf = (said: unknown): Uint8Array | undefined => (typeof said === "string" && HEX.test(said) && said.length <= 2 * MAX_SAID ? fromHex(said) : undefined);

/**
 * WHO IS SENT THE WHOLE: the actions go to the auth plugin of `account` only if every one of them is `account`'s to
 * send (its sender). The dock built them so; a request that does not hold it is refused here too.
 */
export const whyNotWrapped = (account: string, actions: readonly WireAction[]): string | undefined => (actions.every((a) => a.sender === account) ? undefined : `not every action is ${account}'s to send`);

/**
 * WHAT IS SENT AS THE PERSON at the bottom of an unwind: actions the person sends, and EVERY ONE AN ACTION OF THE
 * AUTH SERVICE OF `account` (the layer that answered them, as the chain names its auth service now). Not an action
 * of any other service: an app's own action is sent by the app's own page, as it always was.
 */
export const whyNotSent = (person: string, authServiceOfAccount: string | undefined, actions: readonly WireAction[]): string | undefined => {
    if (!authServiceOfAccount) return "the account's auth service could not be read from the chain";
    if (actions.some((a) => a.sender !== person)) return `an action sent by another account is not signed as ${person}`;
    const other = actions.find((a) => a.service !== authServiceOfAccount);
    return other ? `an action of ${other.service} is not what ${authServiceOfAccount} answered` : undefined;
};

/** A plugin's words for the person (why it refuses, why it asks), as they cross to the dock: ONE LINE, at most 200 characters of it. */
const wordsOf = (said: string): string => said.replace(/\s+/g, " ").trim().slice(0, 200);

/** A plugin's `wrap-answer` (the component's JS: `{ tag, val }`), as the dock is told it. Anything else: refused, in the host's words. */
export const answerOf = (said: unknown): WireAnswer => {
    const not: WireAnswer = { kind: "refused", reason: "its auth plugin's answer could not be read" };
    const v = said as { tag?: unknown; val?: unknown } | null;
    if (!v || typeof v.tag !== "string") return not;
    if (v.tag === "refused") return { kind: "refused", reason: typeof v.val === "string" ? wordsOf(v.val) : "" };
    if (v.tag === "ask") {
        const page = v.val as { path?: unknown; reason?: unknown } | null;
        const path = page?.path;
        if (typeof path !== "string" || !path.startsWith("/") || path.startsWith("//") || path.length > 256) return not;
        // WHY IT ASKS (`ask-page.reason`, an option of text): none, or the plugin's own words of what it could not
        // read of the account's own keys. They are told to the dock as they are, and the dock shows them with the
        // page. What is neither text nor none is no answer of the contract's.
        const reason = page?.reason;
        if (reason === undefined || reason === null) return { kind: "ask", path };
        if (typeof reason !== "string") return not;
        const words = wordsOf(reason);
        return words ? { kind: "ask", path, reason: words } : { kind: "ask", path };
    }
    if (v.tag === "parent-actions") {
        if (!Array.isArray(v.val) || v.val.length === 0 || v.val.length > MAX_ACTIONS) return not;
        const actions: WireAction[] = [];
        for (const one of v.val as { sender?: unknown; service?: unknown; method?: unknown; rawData?: unknown }[]) {
            if (!one || !isService(one.service) || typeof one.method !== "string" || !METHOD.test(one.method) || !(one.rawData instanceof Uint8Array) || one.rawData.length > MAX_DATA) return not;
            // (The sender is the host's to write, where it knows the parent: the dock's unwind does. What the plugin wrote is dropped.)
            actions.push({ sender: "", service: one.service, method: one.method, data: toHex(one.rawData) });
        }
        return { kind: "parent-actions", actions };
    }
    if (v.tag === "keys") {
        const set = v.val as { keys?: unknown; needed?: unknown } | null;
        if (!set || !Array.isArray(set.keys) || set.keys.length > 32 || typeof set.needed !== "number" || !Number.isInteger(set.needed)) return not;
        const keys: WireKey[] = [];
        for (const key of set.keys as { checker?: unknown; rawData?: unknown }[]) {
            // A KEY'S CHECKER IS THE ID OF ITS CODE: exactly 8 bytes, as bytes. A NAME IS NOT READ AS ONE, in the
            // record as it was (`verifyService`), where the id belongs, or beside it: an id names no account, and a
            // key told with a name could show one account and be checked by another's code.
            if (!key || typeof key !== "object" || !Object.keys(key).every((member) => KEY_MEMBERS.includes(member))) return not;
            if (!(key.checker instanceof Uint8Array) || key.checker.length !== CHECKER_BYTES || !(key.rawData instanceof Uint8Array) || key.rawData.length > 1024) return not;
            keys.push({ checker: toHex(key.checker), data: toHex(key.rawData) });
        }
        return { kind: "keys", keys, needed: set.needed };
    }
    return not;
};
