import type { TokenInfo, TokenState, Wallet } from "./schemas";

import { fromUnits } from "./decimal";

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

// The symbols of the tokens this page has been told about. A token is
// called by its symbol where it has one ("CFE") and by its number where
// it has not ("Token #3"); a symbol is never all digits, so the two never
// look alike. Every answer of the plugin that carries token details is
// noted here, so that a token can be named from its number alone.
const symbols = new Map<number, string>();

export const noteTokens = (tokens: readonly TokenInfo[]) => {
    for (const token of tokens) symbols.set(token.id, token.symbol);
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

export const tokenName = (tokenId: number) => {
    const symbol = symbols.get(tokenId);
    return symbol ? symbol.toUpperCase() : `Token #${tokenId}`;
};

/** A token as a person may name it: its symbol, or its number ("3", "#3"). */
export const TOKEN_NAME_PATTERN = /^(#?[1-9]\d{0,9}|[A-Za-z]{3,7})$/;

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

/** Zero, written as this token writes amounts. */
export const zeroOf = (token: TokenInfo | undefined) =>
    fromUnits(0n, token?.precision ?? 0);

/** An account name as a person may type it; the plugin checks for real. */
export const ACCOUNT_PATTERN = /^[a-z0-9][a-z0-9-]{0,17}$/;
