import type { TokenInfo, Wallet } from "./schemas";

import { fromUnits } from "./decimal";

export const tokenOf = (wallet: Wallet, tokenId: number) =>
    wallet.tokens.find((t) => t.id === tokenId);

/** The user's balance of a token; `undefined` if they hold none. */
export const balanceOf = (wallet: Wallet, tokenId: number) =>
    wallet.balances.find((b) => b.tokenId === tokenId)?.amount;

/** There are no symbols in this app: a token is known by its number. */
export const tokenName = (tokenId: number) => `Token #${tokenId}`;

/** Zero, written as this token writes amounts. */
export const zeroOf = (token: TokenInfo | undefined) =>
    fromUnits(0n, token?.precision ?? 0);

/** An account name as a person may type it; the plugin checks for real. */
export const ACCOUNT_PATTERN = /^[a-z0-9][a-z0-9-]{0,17}$/;
