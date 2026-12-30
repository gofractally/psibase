import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import type { Fuel, TokenInfo, TokenState, Wallet } from "./schemas";

import {
    MAX_ACCOUNT_NAME_LENGTH,
    MAX_SUBACCOUNT,
} from "@shared/lib/schemas/account";

import { type Tag, NO_TAG } from "./addresses";
import { formatAmount, fromUnits, sumAmounts } from "./decimal";

export const tokenOf = (wallet: Wallet, tokenId: number) =>
    wallet.tokens.find((t) => t.id === tokenId);

/** The user's balance of a token; `undefined` if they have no record of it. */
export const balanceOf = (wallet: Wallet, tokenId: number) =>
    wallet.balances.find((b) => b.tokenId === tokenId)?.amount;

/** What the user does with deposits of a token: asks, unless they said otherwise. */
export const stateOf = (wallet: Wallet, tokenId: number): TokenState =>
    wallet.balances.find((b) => b.tokenId === tokenId)?.state ?? "ask";

/**
 * Whether the user has accepted a token, as the live wallet holds it: it
 * has a balance of it, which may be empty. Without that nothing sent to
 * the user lands and nothing that waits can be claimed.
 */
export const acceptedIn = (wallet: Wallet, tokenId: number) =>
    wallet.balances.find((b) => b.tokenId === tokenId)?.accepted ?? false;

/**
 * WHETHER THE PAGE ASKS FOR A TOKEN'S ICON: the user has accepted the
 * token, or is its issuer. A token somebody sent that still waits to be
 * accepted, or one a link names, is drawn with the lettered disc: its
 * image is a file of its issuer's choosing, and nothing of it is fetched
 * for a user who has not taken the token.
 */
export const iconShownFor = (wallet: Wallet, user: string, tokenId: number) =>
    acceptedIn(wallet, tokenId) ||
    (user !== "" && tokenOf(wallet, tokenId)?.issuer === user);

/**
 * WHAT WAITS OF A TOKEN THE USER HAS NOT ACCEPTED, in one line: "100.0000
 * waiting from @genesis: accept psi's terms to claim it". Nothing of a
 * token is the user's own before they accept it (a new account's welcome
 * payment of the network's token is the first such case anybody meets:
 * gofractally/psibase#2404), so wherever a balance of 0 is shown or is in
 * the way, this says where the rest is and what the user must do.
 * `undefined`: nothing waits, or the token is accepted (then what waits is
 * claimed with a plain Accept).
 */
export const waitingToClaim = (
    wallet: Wallet,
    user: string,
    tokenId: number,
): string | undefined => {
    if (acceptedIn(wallet, tokenId)) return undefined;
    const waits = wallet.pending.filter(
        (p) => p.tokenId === tokenId && p.debitor === user,
    );
    if (waits.length === 0) return undefined;
    const total = sumAmounts(
        waits.map((p) => p.amount),
        tokenOf(wallet, tokenId)?.precision ?? 0,
    );
    const senders = new Set(waits.map((p) => p.creditor));
    // (The same words as the wallet's client plugin says on the token's
    // row and screen, `to_claim`: an account in a sentence is `@name`.)
    const from = senders.size === 1 ? ` from @${waits[0].creditor}` : "";
    return `${formatAmount(total)} waiting${from}: accept ${tokenName(tokenId)}'s terms to claim it`;
};

// What the tokens this page has been told about are called. THE RULE IS
// THE PLUGIN'S (`TokenInfo.label`): a token is called by its label
// ("psi", "mybank.usd-savings"; "alice.#7" while its issuer has not
// named it), shown exactly as the plugin gives it: in small letters.
// Every answer of the plugin that carries token details is noted here,
// so that a token can be named from its number alone. A token nothing
// was told of is "Token #3".
const labels = new Map<number, string>();

export const noteTokens = (tokens: readonly TokenInfo[]) => {
    for (const token of tokens) labels.set(token.id, token.label);
};

// The tokens the live wallet mentions. Their labels are kept current by
// the wallet's events; the label of any other token is only as fresh as
// the last time it was read.
let followed = new Set<number>();

/** Notes the tokens of a wallet as it arrives. */
export const noteWalletTokens = (tokens: readonly TokenInfo[]) => {
    followed = new Set(tokens.map((token) => token.id));
    noteTokens(tokens);
};

/** Whether the live wallet keeps this token's label current. */
export const followsToken = (tokenId: number) => followed.has(tokenId);

/**
 * The first letter of what the token is called, for its disc, as it is
 * written (nothing is put in capitals); empty for a token with no name.
 */
export const tokenInitial = (tokenId: number) => {
    // (Of the label, the token's own part: the last one.)
    const last = labels.get(tokenId)?.split(".").pop() ?? "";
    return /^[a-z]/.test(last) ? last.charAt(0) : "";
};

export const tokenName = (tokenId: number) =>
    labels.get(tokenId) || `Token #${tokenId}`;

/** The longest name of a token, in characters (the plugin's `tokens_core::name::MAX_NAME`). */
export const MAX_TOKEN_NAME_LENGTH = 18;
/**
 * THE LONGEST LABEL A TOKEN CAN HAVE, and so the longest text that can name
 * one (the plugin's `tokens_core::name::MAX_LABEL`): an account's spelling
 * (24), a sub-account's suffix ("+255": 4), the dot, and a token's name
 * (18): 47. `TOKEN_NAME_PATTERN` is made of the same parts.
 */
export const MAX_TOKEN_LABEL_LENGTH =
    MAX_ACCOUNT_NAME_LENGTH +
    `+${MAX_SUBACCOUNT}`.length +
    1 +
    MAX_TOKEN_NAME_LENGTH;

/**
 * WHAT MAY BE A TOKEN, as a person types one: its number ("3", "#3") or
 * what it is called: one word ("psi": the token of that name issued by
 * the account of that name), `issuer.name` ("mybank.usd-savings") or
 * `issuer.#number` ("alice.#7"). Capitals are let through: the plugin
 * reads them as small letters.
 *
 * THIS DECIDES NOTHING: it only keeps the page from asking the plugin
 * about a text that has none of the forms (`find_token` says whether
 * there is such a token, and the plugin's rule for a name is its own).
 */
const NUMBER_FORM = "[1-9]\\d{0,9}";
const NAME_FORM = `[a-z][a-z0-9-]{0,${MAX_TOKEN_NAME_LENGTH - 1}}`;
// (An account's name, and a sub-account's: `+1` to `+255`.)
const ISSUER_FORM = `[a-z0-9][a-z0-9-]{0,${MAX_ACCOUNT_NAME_LENGTH - 1}}(\\+(?:[1-9]\\d?|1\\d\\d|2[0-4]\\d|25[0-5]))?`;
export const TOKEN_NAME_PATTERN = new RegExp(
    `^(#?${NUMBER_FORM}|${NAME_FORM}|${ISSUER_FORM}\\.(${NAME_FORM}|#${NUMBER_FORM}))$`,
    "i",
);

/**
 * THE PLUGIN'S REFUSAL OF A NUMBER WRITTEN WITH AN ACCOUNT THAT IS NOT ITS
 * ISSUER (`find_token`: "bob.#3 is not a token: token 3 is alice.gold."),
 * out of what a failed lookup says; null: it failed for another reason.
 * The sentence is the plugin's own and is shown as it is: the page reads
 * no token out of it.
 */
export const notIssuersToken = (error: unknown): string | null => {
    const said = error instanceof Error ? error.message : String(error ?? "");
    return /\S+\.#[1-9]\d{0,9} is not a token: token [1-9]\d{0,9} is \S+\.$/.exec(said)?.[0] ?? null;
};

/**
 * THE TOKEN AN ADDRESS OF A TOKEN'S SCREEN NAMES BY WHAT IT IS CALLED:
 * `/token?token=alice.gold` (`asked`: the query's `token`). Empty where
 * the path has a name after `/token/` (`id`: a path names a token by its
 * NUMBER and by nothing else: a label has a dot wherever it is
 * `issuer.name`, and the site answers a path whose last name has a dot as
 * a file's, so such an address could never be opened), and where the
 * query's text has none of a token's forms.
 */
export const tokenCalled = (id: string, asked: string): string => {
    if (id !== "") return "";
    const text = asked.trim();
    return TOKEN_NAME_PATTERN.test(text) ? text : "";
};

const nonZero = (amount: string) => /[1-9]/.test(amount);

/**
 * The tokens shown as the user's: those they have some of, and those
 * they chose to accept. A record that exists only because something
 * waits, or only to refuse a token, is not one of the user's tokens.
 */
export const listedBalances = (wallet: Wallet) =>
    wallet.balances.filter((b) => nonZero(b.amount) || b.state === "accept");

/** The tokens the user has some of to send. */
export const spendable = (wallet: Wallet) =>
    wallet.balances.filter((b) => nonZero(b.amount));

// FUEL is not the token service's: it is the escrow the network's billing
// service holds for an account under a kind of its own
// (`psibase::services::virtual_server`: KIND_FUEL). The wallet tells that
// one escrow apart by both, to word it. WHICH ACCOUNT BILLS is the
// chain's to say (`transact`'s own setting, which the token service's
// query side answers as `billingService`): no account is named here, and
// each function below is given it (`bills`). Nothing, or an empty name:
// nobody bills, and no escrow is fuel.
export const FUEL_KIND = 31;

/**
 * Whether an escrow is the fuel the billing service (`bills`) holds for an
 * account.
 */
export const isFuel = (
    held: { custodian: string; kind: number },
    bills: string | null | undefined,
) => !!bills && held.custodian === bills && held.kind === FUEL_KIND;

/**
 * FUEL IS IN TWO PLACES (gofractally/psibase#2408). The billing service
 * charges an account's transactions to a CREDIT it keeps in its own table;
 * what is bought arrives in the account's fuel ESCROW at the token service
 * and waits there until the billing service takes it, all at once, into the
 * credit. The token service, and so the live wallet, knows only the escrow:
 * after it is taken that reads as nothing, while the account has all it
 * had.
 *
 * This puts the two together: the wallet as the pages are given it, in
 * which the fuel held for the user is its credit plus what waits, with
 * each said (`credit`, `waiting`). The escrow's amount is the live
 * wallet's, which is kept current; the credit is the billing service's
 * word, read when the wallet's page asked. With nothing from the billing
 * service the wallet is given as it is; and so it is where no account is
 * named as the one that bills (`bills`: the account that said `fuel`).
 */
export const withFuelCredit = (
    wallet: Wallet,
    fuel: Fuel | undefined,
    bills: string | null | undefined,
): Wallet => {
    if (!fuel || !bills) return wallet;
    const precision = fuel.credit.split(".")[1]?.length ?? 0;
    const isIt = (h: { custodian: string; kind: number; tag: Tag; tokenId: number }) =>
        isFuel(h, bills) && h.tag === NO_TAG && h.tokenId === fuel.token;
    const escrow = wallet.heldForMe.find(isIt);
    const waiting = escrow?.amount ?? fuel.waiting;
    const entry = {
        custodian: bills,
        account: wallet.user,
        tokenId: fuel.token,
        kind: FUEL_KIND,
        tag: NO_TAG,
        withdrawable: false,
        wholeOnly: false,
        frozen: false,
        ...escrow,
        amount: sumAmounts([fuel.credit, waiting], precision),
        credit: fuel.credit,
        waiting,
    };
    return {
        ...wallet,
        heldForMe: escrow
            ? wallet.heldForMe.map((h) => (h === escrow ? entry : h))
            : [...wallet.heldForMe, entry],
    };
};

/** Zero, written as this token writes amounts. */
export const zeroOf = (token: TokenInfo | undefined) =>
    fromUnits(0n, token?.precision ?? 0);

/** An account name as a person may type it; the plugin checks for real. */
export const ACCOUNT_PATTERN = accountNamePattern;
