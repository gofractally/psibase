// Accounts and their addresses, derived from an extended public key alone.
// The wallet asks the keys for the xpub at the account path once and then
// derives every receive and change key itself (BIP32 public derivation).
import { schnorr } from "@noble/curves/secp256k1.js";
import { HDKey } from "@scure/bip32";
import { Address, OutScript, utils as btcUtils } from "@scure/btc-signer";
import { hash160 } from "@scure/btc-signer/utils.js";

import { HARDENED } from "../keys";
import type { Network } from "./networks";

export type AccountType = "segwit" | "taproot";

export const ACCOUNT_TYPES: Record<
    AccountType,
    { label: string; purpose: number; scriptType: "p2wpkh" | "p2tr"; hint: string }
> = {
    segwit: {
        label: "Standard",
        purpose: 84,
        scriptType: "p2wpkh",
        hint: "Addresses start with bc1q (SegWit). Every wallet and exchange can pay to them.",
    },
    taproot: {
        label: "Taproot",
        purpose: 86,
        scriptType: "p2tr",
        hint: "Addresses start with bc1p. Newer and slightly cheaper to spend from; a few older services cannot pay to them yet.",
    },
};

export const isAccountType = (v: unknown): v is AccountType =>
    v === "segwit" || v === "taproot";

/** m/purpose'/coin'/account' */
export const accountPath = (
    type: AccountType,
    network: Pick<Network, "coinType">,
    account = 0,
): number[] => [
    (HARDENED | ACCOUNT_TYPES[type].purpose) >>> 0,
    (HARDENED | network.coinType) >>> 0,
    (HARDENED | account) >>> 0,
];

export const formatPath = (path: number[]) =>
    `m/${path.map((n) => (n >= HARDENED ? `${n - HARDENED}'` : `${n}`)).join("/")}`;

/** 0 is the receive chain, 1 the change chain. */
export type Chain = 0 | 1;

export interface WalletAddress {
    type: AccountType;
    chain: Chain;
    index: number;
    /** The full path from the master key, as the keys are asked to sign. */
    path: number[];
    /** The compressed public key at the path. */
    publicKey: Uint8Array;
    address: string;
    /** The scriptPubKey that pays this address. */
    script: Uint8Array;
    /**
     * Taproot only. `tweak` is tagged_hash("TapTweak", internalKey), the
     * BIP341 tweak for a key with no script tree; the signer adds it to the
     * (even-Y) private key. `outputKey` is the key that ends up on chain.
     */
    taproot?: { internalKey: Uint8Array; tweak: Uint8Array; outputKey: Uint8Array };
}

export interface Account {
    type: AccountType;
    network: Network;
    path: number[];
    xpub: string;
    /** The first `count` addresses of a chain; derived once and kept. */
    address(chain: Chain, index: number): WalletAddress;
}

const EMPTY = new Uint8Array(0);

/**
 * The BIP341 output key and tweak for an internal key that commits to no
 * scripts: t = H_TapTweak(P), Q = P + t·G.
 */
export const taprootKeyPath = (internalKey: Uint8Array) => {
    const tweak = schnorr.utils.taggedHash("TapTweak", internalKey);
    const [outputKey] = btcUtils.taprootTweakPubkey(internalKey, EMPTY);
    return { internalKey, tweak, outputKey };
};

export const accountFromXpub = (
    type: AccountType,
    network: Network,
    xpub: string,
    path = accountPath(type, network),
): Account => {
    // The keys always answer with the mainnet version bytes (see keys.ts).
    const root = HDKey.fromExtendedKey(xpub);
    if (root.privateKey) throw new Error("Expected a public key only.");
    const chains = [root.deriveChild(0), root.deriveChild(1)];
    const cache = new Map<string, WalletAddress>();
    const encode = Address(network.address).encode;

    const derive = (chain: Chain, index: number): WalletAddress => {
        const publicKey = chains[chain].deriveChild(index).publicKey;
        if (!publicKey) throw new Error("Derivation failed.");
        const base = {
            type,
            chain,
            index,
            path: [...path, chain, index],
            publicKey,
        };
        if (type === "segwit") {
            const out = { type: "wpkh" as const, hash: hash160(publicKey) };
            return {
                ...base,
                address: encode(out),
                script: OutScript.encode(out),
            };
        }
        const taproot = taprootKeyPath(publicKey.subarray(1));
        const out = { type: "tr" as const, pubkey: taproot.outputKey };
        return {
            ...base,
            address: encode(out),
            script: OutScript.encode(out),
            taproot,
        };
    };

    return {
        type,
        network,
        path,
        xpub,
        address(chain, index) {
            if (!Number.isInteger(index) || index < 0 || index >= HARDENED)
                throw new Error("Address index out of range.");
            const key = `${chain}/${index}`;
            let a = cache.get(key);
            if (!a) cache.set(key, (a = derive(chain, index)));
            return a;
        },
    };
};
