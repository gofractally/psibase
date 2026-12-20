// Small choices remembered in this browser: which account type is open and
// whether amounts are shown in BTC or sats. Nothing here is secret.
import { type AccountType, isAccountType } from "./bitcoin/accounts";
import type { NetworkId } from "./bitcoin/networks";

export type Unit = "btc" | "sats";

const get = (key: string) => {
    try {
        return localStorage.getItem(key);
    } catch {
        return null;
    }
};
const set = (key: string, value: string) => {
    try {
        localStorage.setItem(key, value);
    } catch {
        // Without storage the choice lasts for this visit only.
    }
};

export const loadAccountType = (): AccountType => {
    const v = get("btcwallet.accountType");
    return isAccountType(v) ? v : "segwit";
};
export const saveAccountType = (t: AccountType) =>
    set("btcwallet.accountType", t);

export const loadUnit = (): Unit =>
    get("btcwallet.unit") === "sats" ? "sats" : "btc";
export const saveUnit = (u: Unit) => set("btcwallet.unit", u);

/**
 * How far past the first unused address the user has asked to go ("new
 * address"), per account. Stored as an absolute index so that it stops
 * mattering once the scan has moved beyond it.
 */
const receiveKey = (network: NetworkId, type: AccountType, xpub: string) =>
    `btcwallet.receive.${network}.${type}.${xpub.slice(-12)}`;

export const loadReceiveIndex = (
    network: NetworkId,
    type: AccountType,
    xpub: string,
): number => {
    const n = Number(get(receiveKey(network, type, xpub)));
    return Number.isInteger(n) && n >= 0 ? n : 0;
};
export const saveReceiveIndex = (
    network: NetworkId,
    type: AccountType,
    xpub: string,
    index: number,
) => set(receiveKey(network, type, xpub), String(index));

/**
 * Whether this page sends the account's own proofs to the bridge (a
 * deposit's or a payment out's, with the Bitcoin headers the relay lacks)
 * as soon as each can be made, WITHOUT ASKING EACH TIME. OFF UNLESS THE
 * PERSON SWITCHED IT ON: each is a transaction signed as them, on their
 * fuel, and one nobody pressed for is not the page's to send by default.
 * Off, each waits for a press on the Bridge screen.
 */
export const loadOwnProofs = (): boolean => get("btcwallet.ownProofs") === "on";
export const saveOwnProofs = (on: boolean) => set("btcwallet.ownProofs", on ? "on" : "off");
