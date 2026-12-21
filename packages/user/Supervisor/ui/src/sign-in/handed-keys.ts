// AN ACCOUNT THAT IS BEING HANDED TO THIS PASSKEY ("Recover an account", account.ts).
//
// An account can exist with no key controlling it: its authority is something else (a node's own key, a group), and
// the key service has no record of it. Such an account is not recovered: there is nothing of it this passkey could
// already hold. It can be HANDED OVER: the page shows this passkey's public keys for the account, the account's own
// authority sets them, and the same "Recover" press then signs the person in.
//
// Nothing here makes a key or changes an account. What is shown is public, and nothing changes until the account's own
// authority acts.
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex } from "@noble/hashes/utils";

import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";

/** A public key as the vault gives it (hex of its DER SubjectPublicKeyInfo), and its sequence number. */
export interface HandedKey {
    key: string;
    seq: string;
}

/** What "Recover" finds for a name: no such account; an account no key controls; an account a key controls. */
export type Standing = "none" | "unkeyed" | "keyed";
/** `record`: whether the key service has a record of the name. `exists`: whether the name is an account at all. */
export const standingOf = (record: boolean, exists: boolean): Standing => (record ? "keyed" : exists ? "unkeyed" : "none");

const HEX = /^(?:[0-9a-f]{2})+$/;
/** The key as it is copied and compared: lowercase hex of the DER bytes. Anything else is refused, never mended. */
const hexOf = (key: string): string => {
    const hex = key.toLowerCase();
    if (!HEX.test(hex)) throw new Error("This passkey's key is not in the form it is shown in.");
    return hex;
};
/** A sequence number as it is copied: a decimal string with no sign, space or leading zero. */
const seqOf = (seq: string): string => {
    if (!/^(0|[1-9][0-9]*)$/.test(seq)) throw new Error("This passkey's key has no sequence number that can be shown.");
    return seq;
};

/**
 * A KEY'S SHORT ID, for two people to compare by eye: the first 8 hex characters of SHA-256 over the key's DER
 * SubjectPublicKeyInfo bytes, lowercase, as two groups of four ("3fa9 c17e"). The node's admin page shows the same.
 */
export const shortIdOf = (key: string): string => {
    const hex = hexOf(key);
    const id = bytesToHex(sha256(Uint8Array.from(hex.match(/.{2}/g)!, (byte) => parseInt(byte, 16)))).slice(0, 8);
    return `${id.slice(0, 4)} ${id.slice(4)}`;
};

/**
 * A key as the page lists it, in the form the node's admin page lists the same key ("owner #0: 3fa9 c17e"): which
 * key, its sequence number, its short id. The two screens are compared at a glance.
 */
export const idLine = (which: "owner" | "active", key: HandedKey): string => `${which} #${seqOf(key.seq)}: ${shortIdOf(key.key)}`;

/**
 * WHAT "Copy" PUTS ON THE CLIPBOARD, to the character: one line, no space in it, the account, then owner, then active,
 * each a key (lowercase hex of its DER SubjectPublicKeyInfo) and its sequence number as a decimal string. Whoever
 * holds the account's authority pastes it where the keys are set; a block of another shape is not this one.
 */
export const keysBlock = (account: string, owner: HandedKey, active: HandedKey): string =>
    JSON.stringify({
        account,
        owner: { key: hexOf(owner.key), seq: seqOf(owner.seq) },
        active: { key: hexOf(active.key), seq: seqOf(active.seq) },
    });

/** A signature as the block carries it: r then s, 64 bytes, lowercase hex. Anything else is refused, never mended. */
const SIGNATURE = /^[0-9a-f]{128}$/;
/**
 * THE BLOCK THAT GOES BACK TO A NODE'S ADMIN PAGE THAT ASKED (handover-request.ts): the same three members, to the
 * character, and a fourth, `proof`: each key's signature over the request's digest, which the vault made (Vault
 * passkey/handover-proof.ts). Whoever sets the keys verifies the two before anything is set: they are keys somebody
 * holds, given for that request. Both keys are the account's at sequence 0: another is not sent.
 */
export const provenBlock = (account: string, owner: HandedKey, active: HandedKey, proof: { owner: string; active: string }): string => {
    if (owner.seq !== "0" || active.seq !== "0") throw new Error("The keys that are handed over are the account's first.");
    if (!SIGNATURE.test(proof.owner) || !SIGNATURE.test(proof.active)) throw new Error("This passkey's keys came without their proof.");
    return JSON.stringify({ ...(JSON.parse(keysBlock(account, owner, active)) as object), proof: { owner: proof.owner, active: proof.active } });
};

/**
 * A PRESS THAT NEEDS THE PASSKEY IS CARRIED ACROSS THE VISIT TO THE VAULT'S PAGE. The passkey is used on the vault's
 * own page, and the person comes back to this one: what they pressed is done then, without a second press. `what`
 * names the press (kept with the visit, in this tab; no link brings one): the keys being shown, or Recover itself.
 */
export const SHOW_KEYS = "handed-keys";
export const RECOVER = "recover";
export const carryOf = (what: typeof SHOW_KEYS | typeof RECOVER, account: string) => ({ what, account });
/**
 * What a press carried back asks of the Recover step: nothing, unless it is one of its two presses for a real name
 * (an account's, by the tree's one rule, as the step's own field takes it: it may begin with a digit).
 */
export const carriedPress = (carried: { what: string; account: string } | undefined): { press: "keys" | "recover"; account: string } | undefined =>
    carried && accountNamePattern.test(carried.account) && (carried.what === SHOW_KEYS || carried.what === RECOVER)
        ? { press: carried.what === SHOW_KEYS ? "keys" : "recover", account: carried.account }
        : undefined;

/** The words of the two screens. `name`: the account. */
export const handedWords = (name: string) => ({
    title: `No key controls ${name}`,
    lede: `${name} is an account, but no key controls it, so there is nothing of it to recover. If ${name} is being handed to you, this passkey's keys for it can be shown here, for whoever runs ${name} now to set.`,
    show: `Show this passkey's keys for ${name}`,
    shownTitle: `This passkey's keys for ${name}`,
    shownLede: `These are this passkey's keys for ${name}. Nothing changes until ${name}'s own authority sets them. This is for an account you are being handed, not one you are trying to take.`,
    copy: "Copy the keys",
    copied: "Copied",
    paste: "Copy them, and paste them into the node's admin page, under Producer account.",
    after: "When they have been set, press Recover again.",
    again: `Recover ${name}`,
    raw: "What Copy copies",
});
