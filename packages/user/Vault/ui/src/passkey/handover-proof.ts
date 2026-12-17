// PROOF OF POSSESSION, for an account handed to this passkey's keys by a node's admin page (Supervisor sign-in,
// handover-request.ts): with the account's two public keys the vault gives a signature by EACH of the two secrets
// over one digest, so that whoever sets the keys on the chain knows somebody holds them, and that they were given
// for this request and no other.
//
//   digest = SHA-256( utf8("psibase handover v1") || 0x00 || chain id (32 bytes)
//                     || u8(len(account)) || utf8(account) || u8(len(state)) || utf8(state) )
//
// `state` is the admin page's own value for the request, as its text: 16 to 64 characters of A-Z a-z 0-9 _ -.
// A signature is secp256k1 ECDSA over those 32 bytes as they are (nothing is hashed again), deterministic (RFC 6979),
// low-s, written as r then s, 64 bytes, in lowercase hex. The keys are the account's at sequence 0 and 0.
//
// THE VAULT BUILDS THE DIGEST ITSELF, from the chain id it knows and the account and the value it is given: it signs
// no digest handed to it here. And it signs only with what THE PASSKEY THE BROWSER IS SIGNED IN WITH unlocked: the
// page says whose session it is (the guest key), and what was unlocked must be that one's.
import { sha256 } from "@noble/hashes/sha256";
import { concatBytes, utf8ToBytes } from "@noble/hashes/utils";

import { accountNumber, activeSecret, ownerSecret, publicKeyHex, signDigest } from "./account-keys";

export const HANDOVER_DOMAIN = "psibase handover v1";
/** The admin page's value for a request (Supervisor sign-in, handover-request.ts `STATE`). */
export const HANDOVER_STATE = /^[A-Za-z0-9_-]{16,64}$/;

export class HandoverProofRefused extends Error {}

export const handoverDigest = (chainId: Uint8Array, account: string, state: string): Uint8Array => {
    if (chainId.length !== 32) throw new HandoverProofRefused("a chain id is 32 bytes");
    if (accountNumber(account) === 0n) throw new HandoverProofRefused(`${account} is not a valid account name.`);
    if (!HANDOVER_STATE.test(state)) throw new HandoverProofRefused("not a request's value");
    const name = utf8ToBytes(account);
    const value = utf8ToBytes(state);
    return sha256(concatBytes(utf8ToBytes(HANDOVER_DOMAIN), Uint8Array.of(0), chainId, Uint8Array.of(name.length), name, Uint8Array.of(value.length), value));
};

export interface HandoverKeys {
    owner: { key: string; seq: string };
    active: { key: string; seq: string };
    proof: { owner: string; active: string };
}

/**
 * The account's two public keys at 0/0 under what `kept` holds, and each secret's signature over the request's
 * digest. `session`: the guest key the browser is signed in with; refused unless `kept` is that passkey's.
 */
export const handoverKeys = (
    kept: { chainId: Uint8Array; root: Uint8Array; guest: { publicKey: string } },
    account: string,
    state: string,
    session: string,
): HandoverKeys => {
    if (!session || kept.guest.publicKey !== session) throw new HandoverProofRefused("this is not the passkey this browser is signed in with");
    const digest = handoverDigest(kept.chainId, account, state);
    const n = accountNumber(account);
    const owner = ownerSecret(kept.chainId, kept.root, n, 0n);
    const active = activeSecret(kept.chainId, kept.root, n, 0n, 0n);
    try {
        return {
            owner: { key: publicKeyHex(owner), seq: "0" },
            active: { key: publicKeyHex(active), seq: "0" },
            proof: { owner: signDigest(digest, owner), active: signDigest(digest, active) },
        };
    } finally {
        owner.fill(0);
        active.fill(0);
    }
};
