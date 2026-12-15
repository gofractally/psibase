import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import type { Fuel, TokenInfo, TokenState, Wallet } from "./schemas";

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
 * WHAT WAITS OF A TOKEN THE USER HAS NOT ACCEPTED, in one line: "100.0000
 * waiting from @genesis: accept PSI's terms to claim it". Nothing of a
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
// THE PLUGIN'S (`TokenInfo.label`): a token is called by the symbol this
// network registered for it ("PSI"), or else by its issuer's name of it
// ("bridge.open.PSI"; "alice.#7" while its issuer has not named it).
// Every answer of the plugin that carries token details is noted here,
// so that a token can be named from its number alone. A token nothing
// was told of is "Token #3".
const symbols = new Map<number, string>();
const labels = new Map<number, { label: string; issuerName: string }>();

export const noteTokens = (tokens: readonly TokenInfo[]) => {
    for (const token of tokens) {
        symbols.set(token.id, token.symbol);
        labels.set(token.id, {
            label: token.label,
            issuerName: token.issuerName,
        });
    }
};

// The tokens the live wallet mentions. Their symbols are kept current by
// the wallet's events; the symbol of any other token is only as fresh as
// the last time it was read.
let followed = new Set<number>();

/** Notes the tokens of a wallet as it arrives. */
export const noteWalletTokens = (tokens: readonly TokenInfo[]) => {
    followed = new Set(tokens.map((token) => token.id));
    noteTokens(tokens);
};

/** Whether the live wallet keeps this token's symbol current. */
export const followsToken = (tokenId: number) => followed.has(tokenId);

/** The token's symbol as this page knows it; empty if it has none. */
export const tokenSymbol = (tokenId: number) => symbols.get(tokenId) ?? "";

/** The first letter of what the token is called, for its disc; empty for a token with no name. */
export const tokenInitial = (tokenId: number) => {
    const symbol = symbols.get(tokenId);
    if (symbol) return symbol.charAt(0).toUpperCase();
    // (Of the issuer's name, the token's own part: the last one.)
    const last = labels.get(tokenId)?.label.split(".").pop() ?? "";
    return /^[A-Za-z]/.test(last) ? last.charAt(0).toUpperCase() : "";
};

export const tokenName = (tokenId: number) =>
    labels.get(tokenId)?.label || `Token #${tokenId}`;

/**
 * What stands behind the (i) beside a token's name: its issuer's name of
 * it, where the token is called by a symbol. Empty where the name shown
 * already is the issuer's.
 */
export const tokenIssuerName = (tokenId: number) => {
    const known = labels.get(tokenId);
    return known && known.issuerName !== known.label ? known.issuerName : "";
};

/**
 * A token as a person may name it: its symbol, its number ("3", "#3"),
 * or its issuer's name of it ("alice.GOLD", "bridge.open.PSI").
 */
export const TOKEN_NAME_PATTERN =
    /^(#?[1-9]\d{0,9}|[A-Za-z]{3,7}|[a-z0-9][a-z0-9.-]{0,30}\.([A-Za-z][A-Za-z0-9]{0,5}|#[1-9]\d{0,9}))$/;

/** What an issuer may call its token: 1 to 6 letters and digits, a letter first. */
export const ISSUER_NAME_PATTERN = /^[A-Za-z][A-Za-z0-9]{0,5}$/;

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
// (`psibase::services::virtual_server`: SERVICE, KIND_FUEL). The wallet
// tells that one escrow apart by both, to word it.
export const BILLING_SERVICE = "vserver";
export const FUEL_KIND = 31;

/** Whether an escrow is the fuel the billing service holds for an account. */
export const isFuel = (held: { custodian: string; kind: number }) =>
    held.custodian === BILLING_SERVICE && held.kind === FUEL_KIND;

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
 * service the wallet is given as it is.
 */
export const withFuelCredit = (wallet: Wallet, fuel: Fuel | undefined): Wallet => {
    if (!fuel) return wallet;
    const precision = fuel.credit.split(".")[1]?.length ?? 0;
    const isIt = (h: { custodian: string; kind: number; tag: string; tokenId: number }) =>
        isFuel(h) && h.tag === "" && h.tokenId === fuel.token;
    const escrow = wallet.heldForMe.find(isIt);
    const waiting = escrow?.amount ?? fuel.waiting;
    const entry = {
        custodian: BILLING_SERVICE,
        account: wallet.user,
        tokenId: fuel.token,
        kind: FUEL_KIND,
        tag: "",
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
