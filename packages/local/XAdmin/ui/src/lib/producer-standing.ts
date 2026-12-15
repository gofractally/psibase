// HOW THE PRODUCER'S ACCOUNT STANDS, as the chain says it: still held by
// this node (the account is on auth-delegate, answering to the key in the
// node's vault), or handed over to keys of the person's own (on auth-sig,
// with a record there). The admin page's bootstrap acts (Open sign-up, Pay
// the account, Pay the miner's pot) are transactions as that account
// signed by the node's vault: the chain refuses them after the hand-over,
// so the page reads this and does not offer them.

export type ProducerStanding =
    /** On auth-delegate: the node's vault signs for it. */
    | "held"
    /** On auth-sig, with keys: the person's own. */
    | "handed-over"
    /** Anything else (another auth service; auth-sig with no record): this page does not act for it. */
    | "other";

export const AUTH_DELEGATE = "auth-delg";
export const AUTH_SIG = "auth-sig";

/** The standing, from the account's auth service and whether auth-sig has a record for it. */
export const standingOf = (authService: string | null | undefined, hasKeys: boolean): ProducerStanding =>
    authService === AUTH_DELEGATE ? "held" : authService === AUTH_SIG && hasKeys ? "handed-over" : "other";

/**
 * What a bootstrap control says INSTEAD of its button, where the node can
 * no longer sign as the producer's account. Nothing: the control is
 * offered (the node holds the account, or the chain has not answered yet).
 */
export const insteadOfBootstrap = (standing: ProducerStanding | undefined, producer: string): string | undefined =>
    standing === "handed-over"
        ? `The producer account is yours now: send from your Wallet as ${producer}.`
        : standing === "other"
          ? `This node does not hold the producer account ${producer}: it cannot send as it.`
          : undefined;

/** What the Producer account block says of each standing. */
export const standingWords = (standing: ProducerStanding, producer: string): string =>
    standing === "held"
        ? `${producer} is held by this node: the node's vault signs for it after you touch your passkey.`
        : standing === "handed-over"
          ? `${producer} is handed over to your passkey. To enter Home as ${producer}: open Home, press "Sign in", type ${producer}, press "Log in" and use that passkey.`
          : `${producer} is neither held by this node nor on keys of its own: this page does nothing for it.`;
