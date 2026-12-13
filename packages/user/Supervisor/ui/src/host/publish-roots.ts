// THE PLATFORM PUBLISHES AN ACCOUNT'S KEY ROOTS, once, with no question
// (packages/user/Vault/README.md, "Key roots"; packages/user/KeyRoots).
//
// Every account has two key roots that its vault makes from the passkey's
// secret; the service `key-roots` holds their PUBLIC halves, from which
// anybody derives the account's public key in any app. An account with no
// row cannot be sealed to, so the row is written by the platform the first
// time it can be: by the `/host.html` frame of any page of a signed-in
// account, when the vault's frame beside it can derive the roots. No app
// publishes it and no app can.
//
// WHY NOTHING IS ASKED, and why that is safe. The transaction is made HERE,
// by this origin's own code, from two things only: the account (the frame's
// own knowledge of who is signed in) and the roots THE VAULT says are that
// account's (`ks/roots`). No page, plugin or message supplies a byte of it.
// It has one action, `key-roots::set(0, suite, enc, sig)`:
//   - it can only CREATE the row (`expectVersion` 0: the chain refuses it
//     where the account has one), so it never replaces a published root;
//   - what it publishes is public by design and is the account's own;
//   - it moves nothing and grants nothing.
// A root is CHANGED (a new version) by nothing here: that is the account
// owner's decision, on a screen of their own, which this tree does not
// have yet.
//
// EVERY OTHER WAY to send `key-roots::set` stays closed: the service is on
// the denylist of ./consent.ts, so a transaction a page or a plugin asks
// for is never signed with that action in it, under any permission.
//
// IDEMPOTENT, AND QUIET. What this device already learnt is read first: an
// account whose row was seen to hold this vault's roots is never asked
// about again here, and the vault's frame is not loaded for it (a page that
// only reads loads no vault). Otherwise the vault is asked (nothing leaves
// the device if it cannot answer), then the chain's row is read: the same
// roots are remembered; other roots (the account's roots were made with
// another passkey) publish NOTHING, and that is remembered for a day; no
// row is the one case that sends. A transaction that lost a race with
// another device's is refused by the chain and the next page finds the row.
import { failure } from "./failure";
import type { AppKeySaid } from "./app-keys";
import { accountNumber, packSignedTransaction, packTransaction } from "./transaction";
import * as psio from "../../../../../../external/psio/js/src/index";

/** The service that holds the roots. */
export const KEY_ROOTS = "key-roots";
/** The one suite there is (packages/user/Vault/ui/src/key-roots.ts `SUITE`). */
export const SUITE = 1;
const ROOT_HEX = /^0[23][0-9a-f]{128}$/;

/** `key-roots::set`'s arguments, as the service reads them (packages/user/KeyRoots/service/src/lib.rs). */
const SetArgs = psio.record("set", { expectVersion: psio.u32, suite: psio.u8, encRoot: psio.bytes, sigRoot: psio.bytes });
const fromHex = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (b) => parseInt(b, 16));
const toHex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

export type Roots = { enc: string; sig: string };

/** The packed arguments of the one action this module sends. */
export const packSet = (roots: Roots): Uint8Array => SetArgs.encodeChecked({ expectVersion: 0, suite: SUITE, encRoot: fromHex(roots.enc), sigRoot: fromHex(roots.sig) });

export type RootsDoors = {
    /** The chain's id, hex. */
    chain: string;
    /** The vault's frame beside this one, asked as Supervisor's own `host` (vault-client.ts). */
    vault(request: { op: "ks/roots"; account: string } | { op: "ks/sign"; digest: string; publicKey: string }): Promise<AppKeySaid>;
    /** The account's row in `key-roots`: its roots; null: it has none. Throws where that cannot be read (no such service, the node). */
    published(account: string): Promise<Roots | null>;
    /** The key the account signs with, as the chain has it: the verify service and the key (hex DER). */
    activeKey(account: string): Promise<{ verifier: string; der: string }>;
    /** The head block as a signer needs it (`/common/tapos/head`). */
    head(): Promise<{ refBlockIndex: number; refBlockSuffix: number; time: string }>;
    /** Sends the signed transaction and waits for its block. Throws with the node's reason. */
    push(signed: Uint8Array): Promise<void>;
    sha256(bytes: Uint8Array): Promise<Uint8Array>;
    /** What this device remembers (this origin's storage): nothing secret is kept in it. */
    kept: { get(key: string): string | null; set(key: string, value: string): void };
    /** Milliseconds. */
    now(): number;
};

/** How long "this account's roots are another passkey's" is believed on this device before the chain is read again. */
export const OTHER_FOR_MS = 24 * 60 * 60 * 1000;

/**
 * What became of it:
 * - `published`: the row was written now;
 * - `same`: the row has this vault's roots (now, or as this device remembers);
 * - `other-passkey`: the row has other roots than this vault makes. Nothing was sent;
 * - `no-vault`: the vault's frame could not say the roots (locked, not on this device, kept apart). Nothing was asked of the chain.
 */
export type RootsOutcome = "published" | "same" | "other-passkey" | "no-vault";

const keptName = (chain: string, account: string) => `psibase-key-roots:${chain}:${account}`;
/** A sequence signed in hash mode is good for this long after the head it names (common-lib tapos.ts, `HASH_SIGN_AHEAD_SECONDS`). */
const AHEAD_SECONDS = 8;

const rootsOf = (said: AppKeySaid): Roots | undefined => {
    const value = said.ok ? (said.value as { enc?: unknown; sig?: unknown } | undefined) : undefined;
    if (!value || typeof value.enc !== "string" || typeof value.sig !== "string") return undefined;
    // (Two roots, and two DIFFERENT ones: the chain refuses a pair that is one key twice, and so does this.)
    return ROOT_HEX.test(value.enc) && ROOT_HEX.test(value.sig) && value.enc !== value.sig ? { enc: value.enc, sig: value.sig } : undefined;
};

/** Makes sure `account`'s key roots are published, if this device's vault can say them. Throws where the chain could not be read or the transaction was not applied: the next page tries again. */
export const ensureRoots = async (account: string, doors: RootsDoors): Promise<RootsOutcome> => {
    if (accountNumber(account) === undefined) throw new Error(failure("host", "not an account"));
    const name = keptName(doors.chain, account);
    const known = doors.kept.get(name) ?? "";
    if (known === "same") return "same";
    const since = /^other:([0-9]{1,16})$/.exec(known);
    if (since && doors.now() - Number(since[1]) < OTHER_FOR_MS && doors.now() >= Number(since[1])) return "other-passkey";
    const mine = rootsOf(await doors.vault({ op: "ks/roots", account }));
    if (!mine) return "no-vault";
    const theirs = await doors.published(account);
    if (theirs) {
        if (theirs.enc !== mine.enc || theirs.sig !== mine.sig) {
            doors.kept.set(name, `other:${doors.now()}`);
            return "other-passkey";
        }
        doors.kept.set(name, "same");
        return "same";
    }
    // No row: the one transaction. Hash mode (signed and sent at once; nobody is asked).
    const [key, head] = await Promise.all([doors.activeKey(account), doors.head()]);
    const verifier = accountNumber(key.verifier);
    const seconds = Math.floor(Date.parse(head.time) / 1000);
    if (verifier === undefined || !/^(?:[0-9a-f]{2})+$/.test(key.der) || !Number.isSafeInteger(seconds)) throw new Error(failure("host", "the account's key or the chain's head could not be read"));
    const transaction = packTransaction(
        [{ sender: account, service: KEY_ROOTS, method: "set", data: packSet(mine) }],
        { expiration: BigInt(seconds + AHEAD_SECONDS), refBlockSuffix: head.refBlockSuffix, flags: 0, refBlockIndex: head.refBlockIndex },
        [{ service: verifier, data: fromHex(key.der) }],
    );
    const signed = await doors.vault({ op: "ks/sign", digest: toHex(await doors.sha256(transaction)), publicKey: key.der });
    const signature = signed.ok ? (signed.value as { signature?: unknown } | undefined)?.signature : undefined;
    // (The vault keeps no key for the one the chain has: the account's sign-in on this device is not good for a transaction. Nothing was sent.)
    if (typeof signature !== "string" || !/^[0-9a-f]{128}$/.test(signature)) return "no-vault";
    await doors.push(packSignedTransaction(transaction, [fromHex(signature)]));
    doors.kept.set(name, "same");
    return "published";
};
