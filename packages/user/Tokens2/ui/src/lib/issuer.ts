// What a token's issuer may do, in plain words, and where its terms are.
//
// A token's issuer is the account that created it, for good. Accepting a
// token is agreeing to that account's terms, so before a user accepts one
// the wallet names the issuer, says each right the issuer holds or gave
// up, and links to the issuer's own site, where its terms are.
import type { TokenInfo } from "./schemas";

export type IssuerRight = {
    /** Which right this is: stable, for tests and keys. */
    key: "take" | "freeze" | "holders" | "sees";
    /** The issuer holds the right now. */
    held: boolean;
    text: string;
};

/**
 * Each right of a token's issuer, as a sentence said to somebody who
 * holds or may hold the token. Always these four, in this order.
 */
export const issuerRights = (token: TokenInfo): IssuerRight[] => [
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
        key: "holders",
        held: !token.openToAll,
        text: token.openToAll
            ? "The issuer gave up choosing who may hold it, for good: anyone may accept this token."
            : token.approvesHolders
              ? "The issuer chooses who may hold it: you can accept this token only if the issuer approves your account."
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
 * The first page of the issuer's own site, `https://<issuer>.<network>/`,
 * on this network: this page's address with the app's name replaced by
 * the issuer's, the scheme and the port kept (what `siblingUrl` of the
 * common library gives; written out here so that this file needs no
 * page). `from` is this page's address. It is where the token's terms
 * are: a link the user opens; the wallet never loads it.
 */
export const issuerSite = (
    issuer: string,
    from: string = window.location.href,
) => {
    const url = new URL(from);
    const labels = url.hostname.split(".");
    labels[0] = issuer;
    url.hostname = labels.join(".");
    return `${url.origin}/`;
};
