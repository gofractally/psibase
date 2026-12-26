// THE DOCK'S TWO REQUESTS FOR A SEND IN A ROLE, as they cross between the dock's page and this frame, and the rules
// they are held to here (agents/app/notes/roles/auth-plugin-contract.wit; plugin/roles-host.ts has the plugins' side).
//
//   roles-wrap { account, parent?, actions, said? }  the auth plugin of `account` is asked to wrap. WHICH PLUGIN IS
//       THE HOST'S TO SAY, from the chain (accounts service -> authService): the dock names the account, never a
//       service, so the whole of what the account sends is handed to that account's own auth plugin and no other.
//   roles-send { account, actions }  what is signed and sent where a layer answered KEYS. One sender for all of it,
//       and it is one of two (`whyNotSent`): THE ACCOUNT THE PERSON ENTERED, sending what its app asked for as it is
//       (`account`: that account; one person's signature is enough), or the rung below a layer, the person at the
//       bottom, sending that layer's own answer (`account`: the layer; several must approve, a proposal).
//
//   roles-working { account, actions: [one] }  after a send: the auth plugin of `account` is asked its `working-on`
//       for that action (does it keep it waiting). Null: it could not be asked.
//
// Bytes cross as lowercase hex. Only the dock's own channel may ask either.
import { accountNamePattern, appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";

import type { Acting } from "./acting";

export interface WireAction {
    sender: string;
    service: string;
    method: string;
    /** The method's argument as its service packed it: lowercase hex. */
    data: string;
}
/** A plugin's answer to `wrap`, as the dock is told it. */
export type WireAnswer =
    | { kind: "parent-actions"; actions: WireAction[] }
    | { kind: "keys"; keys: { service: string; data: string }[]; needed: number }
    | { kind: "refused"; reason: string }
    | { kind: "ask"; path: string };

/**
 * NAMES, BY THE TREE'S SHARED RULES (packages/shared-ui/lib/account-form.ts: no pattern is written beside them).
 * AN ACCOUNT (the one acted as, its parent, a rung of the stack, an action's sender) is `accountNamePattern`: a name
 * may begin with a digit. A SERVICE (an action's, a key's verify service) is held to an app's name (`appNamePattern`:
 * the same, and a letter first), as the dock holds the service of every action it is handed and the broker every
 * service it loads a plugin of or takes evidence for (`valid_app`).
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
 * WHAT THE DOCK'S SEND MAY BE, AND WHO SENDS IT. The owner's rule: a direct send where one person's signatures are
 * enough, a proposal where several must approve. EVERY ACTION OF ONE SEND HAS THE SAME SENDER (nothing of the
 * person's own is mixed with an account's), and that sender is one of these and no other:
 *
 *   THE PERSON. Every action is AN ACTION OF THE AUTH SERVICE OF `account` (the layer that answered them, as the chain
 *     names its auth service now): a proposal, say. Not an action of any other service: an app's own action is never
 *     sent through this door as the person.
 *   AN ACCOUNT THE PERSON ENTERED: one on the stack the dock said and this frame confirmed on the chain, rung by rung
 *     (`acting`: frame.ts `roles-use`). No stack confirmed for this person: nothing is sent as anybody else.
 *       - THE ACCOUNT IN USE (the top of the stack), `account` being that account itself: what its app asked for, as
 *         it is. This is the direct send.
 *       - A RUNG BELOW THE TOP sends ONLY ACTIONS OF THE AUTH SERVICE OF THE RUNG ABOVE IT, the one app that is told
 *         that rung (acting.ts `toldAs`) and the one layer that answers for it: `account` is the rung itself (what
 *         that service's page sent as it) or the rung above (what that layer's plugin answered). The same rule as
 *         the person's, one rung up. An ordinary app's action is never sent as a rung below the top.
 *     EVERY RUNG FROM THE PERSON UP TO THE SENDER must have been confirmed at the level "approve" (its own auth
 *     service's word for the one who entered it: an owner, an approver), not merely View: an account entered to be
 *     viewed is never signed as, and neither is one reached through it.
 *     And the auth service of `account` as the chain names it NOW must be the one read when the stack was confirmed.
 *
 * `authServiceOfAccount`: of `account`, read from the chain for this send. Undefined: it may; else the refusal's words.
 * WHOSE KEY SIGNS is not said here and is nobody's to pick: the sender's own auth service's plugin names the claim
 * (an owned account's passes the question to its owner's), and the vault signs only with a key it holds.
 */
export const whyNotSent = (person: string, acting: Acting | undefined, account: string, authServiceOfAccount: string | undefined, actions: readonly WireAction[]): string | undefined => {
    if (!authServiceOfAccount) return "the account's auth service could not be read from the chain";
    const sender = actions[0]?.sender;
    if (!sender) return "nothing to send";
    if (actions.some((a) => a.sender !== sender)) return "the actions of one send are not all sent by one account";
    const answered = (service: string) => {
        const other = actions.find((a) => a.service !== service);
        return other ? `an action of ${other.service} is not what ${service} answered` : undefined;
    };
    if (sender === person) return answered(authServiceOfAccount);
    if (!acting || acting.person !== person) return `no account is entered: nothing is signed as ${sender}`;
    const rung = acting.stack.lastIndexOf(sender);
    if (rung < 0) return `${sender} is not an account you entered`;
    // THE LEVEL, HELD HERE: every rung from the person up to the sender was confirmed at "approve". A rung entered
    // at a lower level is read as, never signed as, and nothing above it is either.
    for (let at = 0; at <= rung; at++) {
        const level = acting.levels[at];
        if (level === "approve") continue;
        const of = acting.stack[at];
        return level === "view" ? `${of} may be viewed, not acted for` : level === "propose" ? `${of} may be proposed for, not acted for` : `${of} was not confirmed at a level that acts for it`;
    }
    const changed = (confirmed: string | undefined) => (authServiceOfAccount === confirmed ? undefined : `the sign-in service of ${account} is not the one it was entered with`);
    if (account === sender) {
        const own = changed(acting.auth[rung + 1]);
        if (own) return own;
        if (sender === acting.account) return undefined;
        const above = acting.auth[rung + 2];
        const other = actions.find((a) => a.service !== above);
        return other ? `an action of ${other.service} is not sent as ${sender}: it is not the account in use` : undefined;
    }
    if (acting.stack[rung + 1] !== account) return `${sender} is not the account ${account} was entered from`;
    return changed(acting.auth[rung + 2]) ?? answered(authServiceOfAccount);
};

/** What leaves in a send of the dock's: who sends every action of it, and the actions, in order. */
export type Leaving = { sender: string; actions: readonly { service: string; method: string; data: Uint8Array }[] };
/**
 * THE DOOR WHERE A SEND OF THE DOCK'S LEAVES (supervisor.ts `checkOutgoing`): the transaction the legacy `transact`
 * plugin made and had signed is read from its packed bytes, and it must have EXACTLY the actions the send named: as
 * many, in order, each sent by the one sender the rule above allowed, with the same service, method and bytes.
 * Whatever a plugin added, left out or re-addressed on the way is not sent. `read`: the actions of the packed signed
 * transaction (host/transaction.ts), as account and method numbers; `number`: a name as its number. Undefined: it is
 * that transaction; else the words.
 */
export const whyNotLeaving = (
    leaving: Leaving,
    read: () => readonly { sender: bigint; service: bigint; method: bigint; data: Uint8Array }[],
    number: { account(name: string): bigint | undefined; method(name: string): bigint },
): string | undefined => {
    const not = "the transaction about to be sent is not the one the dock's send named";
    let packed: readonly { sender: bigint; service: bigint; method: bigint; data: Uint8Array }[];
    try {
        packed = read();
    } catch {
        return `${not}: it could not be read`;
    }
    const sender = number.account(leaving.sender);
    if (sender === undefined) return `${not}: ${leaving.sender} is no account`;
    if (packed.length !== leaving.actions.length) return `${not}: ${packed.length} action(s), not ${leaving.actions.length}`;
    for (const [i, action] of packed.entries()) {
        const named = leaving.actions[i];
        if (action.sender !== sender) return `${not}: action ${i} is not sent by ${leaving.sender}`;
        if (action.service !== number.account(named.service) || action.method !== number.method(named.method)) return `${not}: action ${i} is not ${named.service}::${named.method}`;
        if (action.data.length !== named.data.length || action.data.some((byte, at) => byte !== named.data[at])) return `${not}: action ${i} has other contents`;
    }
    return undefined;
};

/**
 * THE CODE OF THE FRAME'S ANSWER where a send of the dock's AS AN ACCOUNT THE PERSON ENTERED was refused by the node
 * because THAT ACCOUNT, which is billed for what is sent as it, has no fuel. The dock goes by the code, never by words.
 */
export const OUT_OF_FUEL = "out-of-fuel";
/**
 * What the network's resource service says, after an account, of one that cannot pay for a transaction it is billed
 * for (packages/system/VirtualServer/service/src/tx_cache/balance_cache.rs). It says the account as the text of its
 * number: the name, for every name that is an account's.
 */
const NO_FUEL_WORDS = " has insufficient resource balance";
/**
 * WHETHER A SEND OF THE DOCK'S WAS REFUSED BECAUSE `sender`, WHICH IS BILLED FOR IT, HAS NO FUEL.
 *
 * THIS IS THE ONE PLACE IN THE HOST THAT READS THE WORDS. Neither the node's refusal nor the transaction plugin's
 * error has a mark of its own for "the account that pays has no fuel". So it is told by the resource service's
 * sentence, and only where the failure is the transaction plugin's own (`producer`: the node refused the push it
 * made) and its words are EXACTLY that sentence about EXACTLY the account that sends: the same words about another
 * account, the words inside a longer text, a text that was cut off, the words from any other plugin, and every
 * other refusal are not it. Everything after this goes by the code (`OUT_OF_FUEL`).
 */
export const refusedForFuel = (sender: string, failure: unknown): boolean => {
    const f = failure as { producer?: unknown; message?: unknown } | null | undefined;
    return sender !== "" && f?.producer === "transact" && f.message === `${sender}${NO_FUEL_WORDS}`;
};
/** The failure of such a send, as `rolesSend` gives it to the frame: the code, and words that can be read as they are. */
export const outOfFuel = (sender: string): Error => Object.assign(new Error(`roles: ${sender} is out of fuel`), { code: OUT_OF_FUEL });
/**
 * A FAILED SEND OF THE DOCK'S, AS THE FRAME ANSWERS IT (frame.ts `roles-send`): its words, cut at 300 characters, and
 * the one code a send has (`OUT_OF_FUEL`) where the failure carries exactly it. No other code of a failure crosses.
 */
export const sendFailure = (failure: unknown): { ok: false; message: string; code?: typeof OUT_OF_FUEL } => {
    const message = String((failure as Error)?.message ?? failure).slice(0, 300);
    return (failure as { code?: unknown } | null)?.code === OUT_OF_FUEL ? { ok: false, code: OUT_OF_FUEL, message } : { ok: false, message };
};

/** A plugin's `wrap-answer` (the component's JS: `{ tag, val }`), as the dock is told it. Anything else: refused, in the host's words. */
export const answerOf = (said: unknown): WireAnswer => {
    const not: WireAnswer = { kind: "refused", reason: "its auth plugin's answer could not be read" };
    const v = said as { tag?: unknown; val?: unknown } | null;
    if (!v || typeof v.tag !== "string") return not;
    if (v.tag === "refused") return { kind: "refused", reason: typeof v.val === "string" ? v.val.replace(/\s+/g, " ").trim().slice(0, 200) : "" };
    if (v.tag === "ask") {
        const path = (v.val as { path?: unknown } | null)?.path;
        return typeof path === "string" && path.startsWith("/") && !path.startsWith("//") && path.length <= 256 ? { kind: "ask", path } : not;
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
        const keys: { service: string; data: string }[] = [];
        for (const key of set.keys as { verifyService?: unknown; rawData?: unknown }[]) {
            if (!key || !isService(key.verifyService) || !(key.rawData instanceof Uint8Array) || key.rawData.length > 1024) return not;
            keys.push({ service: key.verifyService, data: toHex(key.rawData) });
        }
        return { kind: "keys", keys, needed: set.needed };
    }
    return not;
};
