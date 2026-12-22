// THE HOST'S CALLS FOR AUTH PLUGINS: `supervisor:roles/host` (agents/app/notes/roles/auth-plugin-contract.wit).
// Built into the supervisor like `supervisor:bridge/*`, but GIVEN TO EVERY PLUGIN: an auth service's plugin is
// nobody's privileged plugin. What each call may do is checked where it is made, and the checks are here, as
// plain functions of what the host knows, so that each can be held by a test.
//
// NOT BUILT, and said by name (NOT_BUILT): `vault-holds` (the vault has no "do you hold this key" question), and
// the push itself of `push-pre-approved` (its bounds are checked first; then it refuses, until the host can pack
// and send a transaction with no claim).
import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";

/** The import's name, as a plugin's component names it. */
export const ROLES_HOST = "supervisor:roles/host";
/** The interface every auth service's plugin exports. */
export const ROLES_HOOK = "roles-hook-auth";

/** `host:types/types.error`, as the host throws it for a `result<_, error>`. */
export interface RolesError {
    code: number;
    producer: { service: string; plugin: string };
    message: string;
}
/** The named refusals of `push-pre-approved` (the codes of the .wit) and the two that are not built. */
export const REFUSED = {
    notAuthService: { code: 1, name: "not-auth-service" },
    oneAction: { code: 2, name: "one-action" },
    sender: { code: 3, name: "sender" },
    service: { code: 4, name: "service" },
    claims: { code: 5, name: "claims" },
    outsideCall: { code: 6, name: "outside-call" },
    rate: { code: 7, name: "rate" },
    /** The node did not take it (or could not be asked): its words. */
    node: { code: 8, name: "node-refused" },
    notBuilt: { code: 99, name: "not-built" },
} as const;
export type Refusal = (typeof REFUSED)[keyof typeof REFUSED];
export const refusal = (why: Refusal, words: string): RolesError => ({ code: why.code, producer: { service: "supervisor", plugin: "roles" }, message: `${why.name}: ${words}` });

/** An action as the .wit's record, in the names the component's JS has. */
export interface RolesAction {
    sender: string;
    service: string;
    method: string;
    rawData: Uint8Array;
}
export interface Rendered {
    headline: string;
    detail: string | undefined;
}
export interface Working {
    state: "none" | "deciding" | "sent" | "declined";
    headline: string;
    link: string | undefined;
}

/** A sender is an account, by the tree's one rule for its name (packages/shared-ui/lib/account-form.ts): it may begin with a digit. */
const ACCOUNT = accountNamePattern;
const METHOD = /^[A-Za-z][A-Za-z0-9_]{0,31}$/;
export const MAX_HEADLINE = 60;
/** A headline as the host passes it on: plain text, one line, bounded. */
export const headline = (said: unknown): string => (typeof said === "string" ? said.replace(/\s+/g, " ").trim().slice(0, MAX_HEADLINE) : "");
/** The host's own line for an action whose service's plugin could not be asked. */
export const plainLine = (action: { service: string; method: string }): Rendered => ({ headline: headline(`${action.service}: ${action.method}`), detail: undefined });
/** A path of a service's own site, or none. */
export const sitePath = (said: unknown): string | undefined => (typeof said === "string" && said.startsWith("/") && !said.startsWith("//") && said.length <= 256 ? said : undefined);

/** How many pushes one page may make in RATE_WINDOW_MS. */
export const RATE_MOST = 6;
export const RATE_WINDOW_MS = 60_000;
/** The pushes of each page, by when: the per-page bound. `now` in ms. True: this one is within the bound (and is counted). */
export const withinRate = (pushes: Map<string, number[]>, page: string, now: number): boolean => {
    const recent = (pushes.get(page) ?? []).filter((at) => now - at < RATE_WINDOW_MS);
    if (recent.length >= RATE_MOST) {
        pushes.set(page, recent);
        return false;
    }
    pushes.set(page, [...recent, now]);
    return true;
};

/**
 * WHAT `push-pre-approved` IS HELD TO, before anything is sent (psibase-ea's six bounds):
 *   1. exactly one action, AND ITS SERVICE IS THE CALLING PLUGIN'S OWN, taken from the host's stack and never from
 *      an argument (the function takes no service; `actions` here is what the host itself built);
 *   2. the sender's auth service, READ FROM THE CHAIN AT THE CALL, is that service;
 *   3. no claim and no proof: the vault is not asked;
 *   4. only inside a call that a page began;
 *   5. (the answer: accepted or refused, with the node's words; where it is sent)
 *   6. a bound on how many one page may make.
 * Undefined: it may be sent.
 */
export const whyNotPushed = (now: {
    /** The service of the plugin that calls, as the host's own stack says it; undefined: no call is running. */
    caller: string | undefined;
    /** A page began the call that is running. */
    pageCall: boolean;
    /** What would be sent. */
    actions: readonly { sender: string; service: string; method: string }[];
    /** The sender's auth service as the chain says it now; undefined: no such account, or no answer. */
    authServiceOfSender: string | undefined;
    /** Claims or proofs that would go with it. */
    claims: number;
    /** The page's pushes are within the bound. */
    withinRate: boolean;
}): RolesError | undefined => {
    if (!now.caller || !now.pageCall) return refusal(REFUSED.outsideCall, "only inside a call that a page began");
    if (now.actions.length !== 1) return refusal(REFUSED.oneAction, `exactly one action, not ${now.actions.length}`);
    const action = now.actions[0];
    if (action.service !== now.caller) return refusal(REFUSED.service, `a plugin of ${now.caller} sends no action of ${action.service}`);
    if (!ACCOUNT.test(action.sender) || !METHOD.test(action.method)) return refusal(REFUSED.sender, "the sender or the method is not a name");
    if (now.authServiceOfSender === undefined) return refusal(REFUSED.sender, `${action.sender} is no account the chain names`);
    if (now.authServiceOfSender !== now.caller) return refusal(REFUSED.sender, `the auth service of ${action.sender} is ${now.authServiceOfSender}, not ${now.caller}`);
    if (now.claims !== 0) return refusal(REFUSED.claims, "it is sent with no claim and no proof");
    if (!now.withinRate) return refusal(REFUSED.rate, `no more than ${RATE_MOST} a minute from one page`);
    return undefined;
};
