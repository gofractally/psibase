// The wallet's keys, as the wallet sees them (gofractally/psibase#2334,
// #2335). The wallet never holds a private key. It asks for extended public
// keys, from which it derives every address itself, and for signatures over
// digests it computed itself. Who answers is decided in keys-vault.ts (the
// vault, through this app's own client plugin) or keys-mock.ts (tests and
// development).
//
// Paths are BIP32 paths as numbers; a hardened step has bit 31 set
// (HARDENED | n). All paths are below the wallet's one hierarchy, a BIP39
// seed whose BIP32 master is on secp256k1.

export const HARDENED = 0x80000000;

export type SignRequest =
    | {
          /** ECDSA over a 32-byte digest, signed as it is (no further hashing). */
          kind: "ecdsa";
          path: number[];
          digest: Uint8Array;
      }
    | {
          /** BIP340 Schnorr over a 32-byte message. */
          kind: "schnorr";
          path: number[];
          message: Uint8Array;
          /**
           * An x-only tweak to add to the key first (BIP341 key-path
           * spends: the taproot tweak, which the wallet computes).
           */
          tweak?: Uint8Array;
      };

export interface KeysStatus {
    /** The account the wallet is signed in as; none when signed out. */
    account: string | null;
    /** The keys can be used now. */
    unlocked: boolean;
    /** A vault exists for this account on this browser. */
    exists: boolean;
    /** Where to send the browser (top level) to create or unlock the vault; it returns to `returnTo`. */
    unlockUrl: (returnTo: string) => string;
}

export interface WalletKeys {
    status(): Promise<KeysStatus>;
    /**
     * The extended public key at a hardened account path, e.g.
     * [HARDENED | 84, HARDENED | coinType, HARDENED | account], in the
     * standard BIP32 serialization with the mainnet `xpub` version bytes
     * whatever the network (the wallet derives addresses from the key and
     * chain code, not from the prefix).
     */
    xpub(path: number[]): Promise<string>;
    /**
     * Signatures, in the order asked. ECDSA: 64 bytes, r || s, low-S.
     * Schnorr: 64 bytes. The wallet verifies each against the public key it
     * expects before using it.
     */
    sign(requests: SignRequest[]): Promise<Uint8Array[]>;
}
