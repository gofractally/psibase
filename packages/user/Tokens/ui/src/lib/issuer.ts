// What a token's issuer may do, in plain words, and where its terms are.
//
// A token's issuer is the account that created it, for good. Accepting a
// token is agreeing to that account's terms, so before a user accepts one
// the wallet names the issuer, says each right the issuer holds or gave
// up, and links to the issuer's own site, where its terms are.
import type { TokenInfo } from "./schemas";

export type IssuerRight = {
    /** Which right this is: stable, for tests and keys. */
    key: "take" | "freeze" | "holders" | "sees" | "cancel" | "proxies";
    /** The issuer holds the right now. */
    held: boolean;
    text: string;
};

/** The groups of a token's actions its issuer may route to its contract. */
export const PROXY = { transfer: 1, accept: 2, setUp: 4, read: 8 } as const;

const GROUPS: [number, string][] = [
    [PROXY.transfer, "transfers"],
    [PROXY.accept, "who may hold it"],
    [PROXY.setUp, "setting up escrows and offers"],
    [PROXY.read, "balances"],
];

/** A set of groups in words: "transfers, balances"; "nothing" for none. */
export const proxyWords = (bits: number) => {
    const names = GROUPS.filter(([bit]) => bits & bit).map(([, name]) => name);
    return names.length ? names.join(", ") : "nothing";
};

/**
 * What the wallet says of every token whose issuer may route any of its
 * actions to its own contract, wherever the token's terms are shown.
 */
export const RUN_BY_ISSUER =
    "this token is run by its issuer's contract; the network guarantees only its interface";

/** The token's balances are kept by its issuer, not by the network. */
export const balancesKeptByIssuer = (token: TokenInfo) =>
    (token.proxies & PROXY.read) !== 0;

/**
 * A cancelled token: nothing of it moves again. `canRemove`: the reader
 * may remove what is left of it (its issuer at once; anyone from the
 * deadline). `now` in seconds.
 */
export const cancellation = (
    token: TokenInfo,
    reader: string | null,
    now: number = Date.now() / 1000,
) => ({
    cancelled: token.cancelled !== 0,
    canRemove:
        token.cancelled !== 0 &&
        (reader === token.issuer || now >= token.cancelled),
    deadline: token.cancelled,
});

/** The words on every row of a cancelled token. */
export const CANCELLED = "cancelled, to be removed";

/**
 * Each right of a token's issuer, as a sentence said to somebody who
 * holds or may hold the token. Always these six, in this order.
 */
export const issuerRights = (token: TokenInfo): IssuerRight[] => [
    {
        key: "proxies",
        held: token.mayProxy !== 0,
        text:
            token.mayProxy === 0
                ? "The network's own rules run this token, for good: its issuer's contract is never asked."
                : `The issuer's contract runs part of this token: ${RUN_BY_ISSUER}. Asked now about: ${proxyWords(token.proxies)}. May come to be asked about: ${proxyWords(token.mayProxy)}.`,
    },
    {
        key: "take",
        held: !token.unrecallable,
        text: token.unrecallable
            ? "The issuer gave up taking funds: it can never take this token from any address."
            : "The issuer can take funds from any address of this token, yours included.",
    },
    {
        key: "freeze",
        held: !token.unfreezable,
        text: token.unfreezable
            ? "The issuer gave up freezing: it can never freeze an address of this token."
            : "The issuer can freeze any address of this token: frozen, nothing goes in or out.",
    },
    {
        key: "cancel",
        held: !token.uncancellable,
        text: token.cancelled
            ? "The issuer has cancelled this token: nothing of it moves again, and what is left of it is being removed."
            : token.uncancellable
              ? "The issuer gave up cancelling: it can never cancel this token."
              : "The issuer can cancel this token; balances are then gone.",
    },
    {
        key: "holders",
        held: !token.openToAll,
        text: token.openToAll
            ? "The issuer has no say over who may hold it, for good: anyone may accept this token."
            : token.approvesHolders
              ? "The issuer chooses who may hold it: you can accept this token only if the issuer approves your account, in advance or when its contract is asked."
              : "Anyone may hold it, unless the issuer rejects their account first. The issuer can start choosing who may hold it.",
    },
    {
        key: "sees",
        held: token.issuerSeesAll,
        text: token.issuerSeesAll
            ? "The issuer can see your balance and transfers of this token."
            : "The issuer cannot see your balance and transfers of this token, except those it is a party of. This can never change.",
    },
];

/**
 * THE TERMS ADDRESS OF A TOKEN, the one every issuer serves
 * (gofractally/psibase#2404, decision 33; `../../../TERMS-PAGE.md`):
 * `https://<issuer>.<network>/token/<name or number>/terms`, on this
 * network: this page's address with the app's name replaced by the
 * issuer's, the scheme and the port kept. The token is named by ITS OWN
 * NAME where its issuer gave it one (`TokenInfo.name`, as the plugin
 * gives it: the network's token is `//psi.<network>/token/psi/terms`),
 * else by its number. THE ONE PLACE the wallet builds it. `from` is this
 * page's address.
 *
 * It is where the token's terms are, with Accept and Reject: a link the
 * user opens; the wallet never loads it.
 */
export const termsUrl = (
    issuer: string,
    token: { id: number; name: string },
    from: string = window.location.href,
) => {
    const url = new URL(from);
    const labels = url.hostname.split(".");
    labels[0] = issuer;
    url.hostname = labels.join(".");
    return `${url.origin}/token/${token.name || token.id}/terms`;
};
