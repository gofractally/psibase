// The public output descriptors BDK watches an account through. An account
// is an extended public key at m/84'/coin'/0' (P2WPKH) or m/86'/coin'/0'
// (P2TR, key path only); its receive addresses are /0/* and its change /1/*.
// Nothing here is private: a wallet made from these can find coins and lay
// out transactions, and cannot sign.
import { sha256 } from "@noble/hashes/sha2.js";
import { base58check } from "@scure/base";

import { ACCOUNT_TYPES, type AccountType, formatPath } from "./accounts";
import type { Network, NetworkId } from "./networks";

/** BDK's names for the networks. */
export const BDK_NETWORK = {
    mainnet: "bitcoin",
    testnet4: "testnet4",
    signet: "signet",
    regtest: "regtest",
} as const satisfies Record<NetworkId, string>;

const b58 = base58check(sha256);
const XPUB = 0x0488b21e;
const TPUB = 0x043587cf;

/**
 * The key as a descriptor wants it. The keys always answer with mainnet
 * version bytes (see keys.ts); BDK refuses a mainnet-versioned key on a test
 * network, so there the same key and chain code are written as a `tpub`.
 */
export const descriptorKey = (xpub: string, network: Pick<Network, "isTest">): string => {
    const raw = b58.decode(xpub);
    const view = new DataView(raw.buffer, raw.byteOffset, raw.byteLength);
    if (raw.length !== 78 || view.getUint32(0) !== XPUB)
        throw new Error("Expected an extended public key.");
    if (!network.isTest) return xpub;
    const out = raw.slice();
    new DataView(out.buffer).setUint32(0, TPUB);
    return b58.encode(out);
};

export interface AccountDescriptors {
    /** Receive addresses. */
    external: string;
    /** Change addresses. */
    internal: string;
}

/**
 * `wpkh(KEY/0/*)` and `wpkh(KEY/1/*)`, or `tr(…)`. With the master key's
 * fingerprint the key is written with its origin, `[fp/84'/c'/0']KEY`; the
 * vault does not tell the fingerprint today, and the origin changes no
 * address, so without one the key stands alone.
 */
export const accountDescriptors = (
    type: AccountType,
    network: Pick<Network, "isTest">,
    xpub: string,
    origin?: { fingerprint: string; path: number[] },
): AccountDescriptors => {
    if (origin && !/^[0-9a-f]{8}$/.test(origin.fingerprint))
        throw new Error("A key fingerprint is eight hex digits.");
    const fn = ACCOUNT_TYPES[type].scriptType === "p2wpkh" ? "wpkh" : "tr";
    const key = `${origin ? `[${origin.fingerprint}${formatPath(origin.path).slice(1)}]` : ""}${descriptorKey(xpub, network)}`;
    return { external: `${fn}(${key}/0/*)`, internal: `${fn}(${key}/1/*)` };
};
