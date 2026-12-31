// A psibase transaction as its PACKED BYTES (pssz), for the one check made
// before a client plugin's transaction is signed (./consent.ts): what is
// checked is what is signed, read from the bytes, not a description of it.
//
// These mirror rust/psibase/src/block.rs (`Tapos`, `Action`, `Claim`,
// `Transaction`, `SignedTransaction`). The transaction's records are
// held to doc/consensus/vectors/signed-transaction.json, the file of
// doc/consensus/claims.md (transaction-vectors.test.ts); the arguments to
// bytes the Rust types packed (transaction.test.ts). Reading is STRICT:
// bytes that are not exactly one such record are an error, never a part.
import { accountNumber as encodeAccount } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import * as psio from "../../../../../../external/psio/js/src/index";
import { actionMethod, methodNumber } from "../method-number";
import { listed } from "./origin";

const { record, list, optional, nested, variant } = psio;
const { bool, bytes, fixedBytes, utf8, u8, u16, u32, u64, i64 } = psio;

/** An AccountNumber and a MethodNumber are their u64. */
const account = u64;
const method = u64;
/** The hash of a claim's code: 32 bytes, in line. */
const HASH_BYTES = 32;
const hash = fixedBytes(HASH_BYTES);

// The header is 13 bytes (so a `Transaction` begins `15000000`): it names a block by its place in the chain's list
// alone, and states the budget for the proofs of the transaction's claims. Which block that place names, and the id
// that is signed with the transaction's, are the head's (./signing-head.ts), never worked out here.
const Tapos = record("Tapos", { expiration: i64, flags: u16, refBlockIndex: u8, claimBudget: u16 }, { fixed: true });
const Action = record("Action", { sender: account, service: account, method, rawData: bytes });
// A claim names the code that checks it by the 32 bytes of that code's hash (doc/consensus/claims.md; the vector
// file's `claim`). THIS HOST FORMS THE PLAIN FORM ONLY, and reads no other (`read`): the fixed part is the hash and
// the place of `rawData`, 36, with `rawData` at once after it. A claim with a longer fixed part, which a node takes
// (the vector file's `takenLonger`), is not what packing it again gives, and is refused HERE: what is read here is
// what a key is asked to sign, and a signer signs only bytes it can show.
const Claim = record("Claim", { verifier: hash, rawData: bytes });
const Transaction = record("Transaction", { tapos: Tapos, actions: list(Action), claims: list(Claim) });
const SignedTransaction = record("SignedTransaction", {
    transaction: nested(Transaction, { deferred: true }),
    proofs: list(bytes),
    subjectiveData: optional(list(bytes)),
});

/** One action as the chain reads it: the sender, the service and the method by their NUMBERS (compare with `accountNumber`, `methodNumber`). */
export type PackedAction = { sender: bigint; service: bigint; method: bigint; data: Uint8Array };
/** One claim as the chain reads it: the code that checks it by THE 32 BYTES OF ITS HASH, and the claim's bytes. Never an account's number, and no part of the hash by itself. */
export type PackedClaim = { verifier: Uint8Array; data: Uint8Array };
/** The header. `flags`: 1 do not broadcast, 2 sequenced; the chain refuses any other bit. `claimBudget`: the 16-bit pattern of the budget for the proofs of the transaction's claims, 0 with no claim. */
export type Tapos = { /** Seconds since the epoch; of a sequenced transaction, its sequence. */ expiration: bigint; flags: number; refBlockIndex: number; claimBudget: number };

const KNOWN_FLAGS = 1 | 2;

/** Signing accepts a literal account name, never a debug ID. */
export const accountNumber = (name: string): bigint | undefined => encodeAccount(name) || undefined;

/** A method's name as its number (the chain's MethodNumber). */
export { methodNumber };

/** An account's literal name as its number; thrown (`not an account: <name>`) where it is none. */
export const numberOf = (name: string): bigint => {
    const n = accountNumber(name);
    if (n === undefined) throw new Error(`not an account: ${name}`);
    return n;
};

/**
 * An action's service and method GIVEN BY NAME, as the numbers the chain reads them by: THE ONE PLACE OF THIS HOST
 * THAT NUMBERS AN ACTION'S NAMES, by the tree's one codec (`accountNumber` above; ../method-number.ts
 * `actionMethod`). Whoever holds an action by name (the dock's wire, this origin's own two senders) comes here once;
 * from then on the action is its numbers. Throws `not an account: <name>` on a service that is no account's literal
 * name, and the method codec's words on a method that is none.
 */
export const numbered = (a: { service: string; method: string; data: Uint8Array }): { service: bigint; method: bigint; data: Uint8Array } => ({
    service: numberOf(a.service),
    method: actionMethod(a.method),
    data: a.data,
});

/** These actions as `sender` sends them: the sender's NAME is numbered here, once for the list. Throws `not an account: <name>` where it is none. */
export const sentBy = (sender: string, actions: readonly { service: bigint; method: bigint; data: Uint8Array }[]): PackedAction[] => {
    const number = numberOf(sender);
    return actions.map((a) => ({ sender: number, service: a.service, method: a.method, data: a.data }));
};

/**
 * The packed `Transaction` of these actions, EACH BY ITS NUMBERS: no name is numbered here (`numbered`, `sentBy`).
 * The header and the claims are the signer's to fill (the key store's, later the vault's); a check made before they
 * are known packs none, and the check reads neither. Throws on a method that is none (0, or a number no method
 * has), on flags the chain refuses, and on a claim whose verifier is not the 32 bytes of a hash.
 */
export const packTransaction = (
    actions: readonly PackedAction[],
    tapos: Tapos = { expiration: 0n, flags: 0, refBlockIndex: 0, claimBudget: 0 },
    claims: PackedClaim[] = [],
): Uint8Array => {
    if (tapos.flags & ~KNOWN_FLAGS) throw new Error("flags with a bit the chain refuses");
    if (claims.some((c) => !(c.verifier instanceof Uint8Array) || c.verifier.length !== HASH_BYTES)) throw new Error("a claim's verifier is the 32 bytes of its code's hash");
    return Transaction.encodeChecked({
        tapos,
        actions: actions.map((a) => ({ sender: a.sender, service: a.service, method: actionMethod(a.method), rawData: a.data })),
        claims: claims.map((c) => ({ verifier: c.verifier, rawData: c.data })),
    });
};

/** A packed `Transaction`, read strictly. Throws on bytes that are not exactly one, in its one form, and on flags the chain refuses. */
const read = (packed: Uint8Array) => {
    if (!Transaction.validate(packed).ok) throw new Error("not a packed transaction");
    const tx = Transaction.decode(packed);
    // Canonical only: bytes that read as a transaction but are not what packing it gives are refused.
    const again = Transaction.encodeChecked(tx);
    if (again.length !== packed.length || again.some((b: number, i: number) => b !== packed[i])) throw new Error("not a packed transaction in its one form");
    if (tx.tapos.flags & ~KNOWN_FLAGS) throw new Error("a transaction whose flags have a bit the chain refuses");
    return tx;
};

/** The header of a packed `Transaction`. Throws on bytes that are not exactly one. */
export const taposOf = (packed: Uint8Array): Tapos => {
    const { tapos } = read(packed);
    return { expiration: tapos.expiration, flags: tapos.flags, refBlockIndex: tapos.refBlockIndex, claimBudget: tapos.claimBudget };
};

/** The actions of a packed `Transaction`, in order. Throws as `taposOf` does. */
export const actionsOf = (packed: Uint8Array): PackedAction[] => {
    const tx = read(packed);
    return tx.actions.map((a: { sender: bigint; service: bigint; method: bigint; rawData: Uint8Array }) => ({
        sender: a.sender,
        service: a.service,
        method: a.method,
        data: a.rawData,
    }));
};

/** The claims of a packed `Transaction`, in order (the signer's key claim, then any evidence's). Throws as `taposOf` does. */
export const claimsOf = (packed: Uint8Array): PackedClaim[] =>
    read(packed).claims.map((c: { verifier: Uint8Array; rawData: Uint8Array }) => ({ verifier: Uint8Array.from(c.verifier), data: c.rawData }));

/**
 * A packed `SignedTransaction`, read strictly: the packed `Transaction` and
 * the proofs. Throws on bytes that are not exactly one IN ITS ONE FORM:
 *   - `subjectiveData` is ABSENT (this host packs none, and no signer of a
 *     client plugin's transaction adds any: bytes that carry some are not
 *     what was checked, whatever they hold);
 *   - the outer record is canonical: packing the same transaction and
 *     proofs again gives the same bytes (so nothing rides in the record
 *     beside what is read: no unknown field, no spare bytes, no second way
 *     of writing "absent").
 * The inner `Transaction` is read strictly by `actionsOf` / `claimsOf`.
 */
const readSigned = (packed: Uint8Array): { transaction: Uint8Array; proofs: Uint8Array[] } => {
    if (!SignedTransaction.validate(packed).ok) throw new Error("not a packed signed transaction");
    const signed = SignedTransaction.decode(packed);
    if (signed.subjectiveData !== null && signed.subjectiveData !== undefined) throw new Error("a signed transaction with subjective data");
    const transaction = signed.transaction as Uint8Array;
    const proofs = [...(signed.proofs as Uint8Array[])];
    const again = SignedTransaction.encodeChecked({ transaction, proofs, subjectiveData: null });
    if (again.length !== packed.length || again.some((b: number, i: number) => b !== packed[i])) throw new Error("not a packed signed transaction in its one form");
    return { transaction, proofs };
};

/**
 * A packed `SignedTransaction` as what was signed and what proves its
 * claims: the packed `Transaction` and the proofs, in the claims' order.
 * Throws on bytes that are not exactly one in its one form (`readSigned`).
 */
export const signedOf = (packed: Uint8Array): { transaction: Uint8Array; proofs: Uint8Array[] } => readSigned(packed);

/** The packed `Transaction` inside a packed `SignedTransaction` (what was hashed and signed). Throws as `signedOf` does. */
export const transactionOfSigned = (packed: Uint8Array): Uint8Array => readSigned(packed).transaction;

/** A packed `SignedTransaction` of a packed `Transaction` and its proofs. */
export const packSignedTransaction = (transaction: Uint8Array, proofs: Uint8Array[]): Uint8Array =>
    SignedTransaction.encodeChecked({ transaction, proofs, subjectiveData: null });

// WHAT THE MAKER OF TRANSACTIONS IS ASKED AND WHAT IT ANSWERS (./maker.ts drives the module): the records of
// packages/user/Supervisor/transaction-maker/src/lib.rs (`Sequenced`, `ToSign`, `Made`, `MadeOrNot`, `ToPush`,
// `SignedOrNot`), member for member in that crate's order. An action and a claim in them are the chain's own records
// above, so a number crosses as its eight bytes and bytes as they are: nothing is written as decimal text or as hex.
const Sequenced = record("Sequenced", { kept: optional(u32) });
const ToSign = record("ToSign", { head: bytes, actions: list(Action), claims: list(Claim), sequenced: optional(Sequenced) });
const Made = record("Made", { packed: bytes, id: hash, signedHash: hash, sequence: optional(u32) });
const MadeOrNot = variant({ Made, Refused: utf8 });
const ToPush = record("ToPush", { packed: bytes, proofs: list(bytes) });
const SignedOrNot = variant({ Signed: bytes, Refused: utf8 });

/** What `exactly` needs of a record's codec. */
type Codec<T> = { validate(packed: Uint8Array): { ok: boolean }; decode(packed: Uint8Array): T; encodeChecked(value: T): Uint8Array };
/**
 * Exactly one packed record of `type`: bytes that read as one AND are what packing it again gives. The second half
 * is what refuses a record with a member more than this reader knows: such bytes read as one, with the member
 * passed over. Throws otherwise, in words that begin `not <what>`. What is read is the reader's own: its bytes are
 * copies, so `packed` may be written over afterwards (./maker.ts hands in a view of the module's memory).
 */
const exactly = <T>(type: Codec<T>, packed: Uint8Array, what: string): T => {
    if (!type.validate(packed).ok) throw new Error(`not ${what}`);
    const value = type.decode(packed);
    const again = type.encodeChecked(value);
    if (again.length !== packed.length || again.some((b, i) => b !== packed[i])) throw new Error(`not ${what} in its one form`);
    return value;
};
const MAKERS_ANSWER = "an answer of the transaction maker";

/**
 * The packed `ToSign`: the head as the node answered it, exactly these actions and claims, and `sequenced`: a
 * sequenced transaction of the first sender, `kept` being the last sequence this host signed for that account
 * (null: none); null: a hash-mode transaction. Throws on a claim whose verifier is not 32 bytes.
 */
export const packToSign = (head: Uint8Array, actions: readonly PackedAction[], claims: readonly PackedClaim[], sequenced: { kept: number | null } | null): Uint8Array =>
    ToSign.encodeChecked({
        head,
        actions: actions.map((a) => ({ sender: a.sender, service: a.service, method: a.method, rawData: a.data })),
        claims: claims.map((c) => ({ verifier: c.verifier, rawData: c.data })),
        sequenced: sequenced && { kept: sequenced.kept },
    });

/** A transaction as the maker made it for signing. */
export type MadeToSign = {
    /** The packed transaction: what is sent, and what the id is of. */
    packed: Uint8Array;
    id: Uint8Array;
    /** What a key signs: handed to the vault as it is. */
    signedHash: Uint8Array;
    /** The sequence its header holds; null in hash mode. */
    sequence: number | null;
};
/** The maker's packed `MadeOrNot`, read strictly: the transaction, or the maker's words why it made none. Throws on bytes that are not exactly one (`exactly`). */
export const madeOf = (packed: Uint8Array): { ok: MadeToSign } | { refused: string } => {
    const said = exactly(MadeOrNot, packed, MAKERS_ANSWER) as { type: "Made"; value: { packed: Uint8Array; id: Uint8Array; signedHash: Uint8Array; sequence: number | null } } | { type: "Refused"; value: string };
    if (said.type === "Refused") return { refused: said.value };
    const made = said.value;
    return { ok: { packed: made.packed, id: made.id, signedHash: made.signedHash, sequence: made.sequence } };
};

/** The packed `ToPush`: a packed transaction and one proof for each of its claims, in the claims' order. */
export const packToPush = (packed: Uint8Array, proofs: readonly Uint8Array[]): Uint8Array => ToPush.encodeChecked({ packed, proofs: [...proofs] });

/** The maker's packed `SignedOrNot`, read strictly: the record that is pushed, or the maker's words why there is none. Throws as `madeOf` does. */
export const pushedOf = (packed: Uint8Array): { ok: Uint8Array } | { refused: string } => {
    const said = exactly(SignedOrNot, packed, MAKERS_ANSWER) as { type: "Signed"; value: Uint8Array } | { type: "Refused"; value: string };
    return said.type === "Refused" ? { refused: said.value } : { ok: said.value };
};

// WHAT THE BROKER HANDS THIS HOST FOR A TRANSACTION, AND WHAT THIS HOST HANDS THE BROKER BACK, PACKED: the records of
// rust/psibase_broker/src/broker.rs (`TxAction`, `Joined`, `Submit`, `SubmitCall`, `Verifiers`) and of
// rust/psibase_client_plugin (`Evidence` and `Applied` of src/host.rs, `Stamp` of src/stamp.rs), member for member in
// those crates' order, held to the crates' own cases (rust/psibase_broker/tests/data/packed-submits.json, `calls`,
// `submits` and `verifiers`; rust/psibase_client_plugin/tests/data/packed-actions.json, `applied`;
// submit-record.test.ts). Every account and every method in them is a NUMBER, the eight bytes the chain reads it by:
// no name stands in a record, and none is turned into one here.
// ABSENT IS NOT EMPTY: the three members after a send's `actions`, a call's `permission` and `under`, a list of verify
// services and each member of a result are optionals. `own` absent is a broker that does not say which actions are
// the submitting plugin's own, `own` empty is its word that none is; a list of verify services that is absent could
// not be read, and an empty one says the app has none.
const SubmitAction = record("TxAction", { service: account, method, data: bytes });
const SubmitEvidence = record("Evidence", { verifyService: account, claim: bytes, proof: bytes });
const Submit = record("Submit", { actions: list(SubmitAction), evidence: optional(list(SubmitEvidence)), evidenceBy: optional(list(account)), own: optional(list(u32)) });
const Joined = record("Joined", { service: account, how: u8 });
const SubmitCall = record("SubmitCall", {
    from: account,
    app: account,
    origin: account,
    root: u64,
    fuel: u32,
    ownView: bool,
    confirm: bool,
    joined: list(Joined),
    submit: Submit,
    permission: optional(utf8),
    under: optional(account),
});
const Verifiers = record("Verifiers", { list: optional(list(account)) });
const Stamp = record("Stamp", { number: u32, id: utf8 });
const Applied = record("Applied", { id: optional(hash), block: optional(Stamp), answers: optional(list(bytes)) });

/** One send as the broker packed it. `null`: the record has no such member (which is not the member, empty). */
export type Submit = {
    /** In order. Each service and method by its number. */
    actions: { service: bigint; method: bigint; data: Uint8Array }[];
    /** The pieces of evidence, in order: each verify service by its account's number. */
    evidence: { verifyService: bigint; claim: Uint8Array; proof: Uint8Array }[] | null;
    /** For each piece, the app whose plugin attached it, by its number. */
    evidenceBy: bigint[] | null;
    /** The places in `actions` of the submitting plugin's own actions. */
    own: number[] | null;
};
/**
 * ONE TRANSACTION AS THE BROKER HANDS IT OUT (the host call `submit`): all a host decides a transaction by, each
 * member the broker's own word. `null`: the record has no such member.
 */
export type SubmitCall = {
    /** The app whose module asked the host, the app whose plugin submitted, and the app whose view started the chain of requests: each by its number. */
    from: bigint;
    app: bigint;
    origin: bigint;
    /** The view's request at the root of that chain; 0: none. ALL ITS 64 BITS: it is compared whole, never as a number of less. */
    root: bigint;
    /** How many of the send's actions lead, added for fuel. */
    fuel: number;
    /** The submitting plugin's own app's view asked it for the transaction, directly. */
    ownView: boolean;
    /** The user is asked before it is signed. */
    confirm: boolean;
    /** The services whose plugins added actions with their word that the user allowed them, each by its number, and how (the library's number for it: 1 once, 2 standing). Empty: nobody joined. */
    joined: { service: bigint; how: number }[];
    /** The transaction. */
    submit: Submit;
    /** The words of a `submit_under`: the plugin's text. */
    permission: string | null;
    /** The service whose plugin submitted under a standing permission it keeps, by its number. */
    under: bigint | null;
};
type ReadSubmit = {
    actions: { service: bigint; method: bigint; data: Uint8Array }[];
    evidence?: { verifyService: bigint; claim: Uint8Array; proof: Uint8Array }[] | null;
    evidenceBy?: bigint[] | null;
    own?: number[] | null;
};
type ReadSubmitCall = Omit<SubmitCall, "submit" | "permission" | "under"> & { submit: ReadSubmit; permission?: string | null; under?: bigint | null };
/**
 * THE ONE READER OF WHAT THE BROKER HANDS THIS HOST FOR A TRANSACTION: its packed `SubmitCall`, read strictly. Throws
 * on bytes that are not exactly one (`exactly`), in words that begin `not a transaction as the broker hands it out`.
 * Nothing is judged here: which numbers may stand where is the check's (./consent.ts).
 */
export const callOf = (packed: Uint8Array): SubmitCall => {
    const read = exactly(SubmitCall, packed, "a transaction as the broker hands it out") as ReadSubmitCall;
    const sent = read.submit;
    return {
        from: read.from,
        app: read.app,
        origin: read.origin,
        root: read.root,
        fuel: read.fuel,
        ownView: read.ownView,
        confirm: read.confirm,
        joined: read.joined.map((j) => ({ service: j.service, how: j.how })),
        submit: {
            actions: sent.actions.map((a) => ({ service: a.service, method: a.method, data: a.data })),
            evidence: sent.evidence?.map((piece) => ({ verifyService: piece.verifyService, claim: piece.claim, proof: piece.proof })) ?? null,
            evidenceBy: sent.evidenceBy ? [...sent.evidenceBy] : null,
            own: sent.own ? [...sent.own] : null,
        },
        permission: read.permission ?? null,
        under: read.under ?? null,
    };
};

/**
 * WHAT BECAME OF A TRANSACTION THAT WAS APPLIED, as this host says it to the plugin that submitted (the broker's
 * `host_applied`). Each member is there or not: `id`, the transaction's id (32 bytes; none: this host was not told
 * it, and it makes none up); `block`, the block it was applied in where the node said, by its number and its id as
 * text (64 hex digits, or "" where only the number is known); `answers`, what the submitting plugin's own actions
 * answered, in the order it added them.
 */
export type Applied = { id?: Uint8Array; block?: { number: number; id: string }; answers?: readonly Uint8Array[] };
/** `said` where it is a transaction's id (32 bytes, as bytes); undefined for anything else: what is no id is none. */
export const transactionIdOf = (said: unknown): Uint8Array | undefined => (said instanceof Uint8Array && said.length === HASH_BYTES ? said : undefined);
/** The packed `Applied`. Throws on an id that is not 32 bytes. */
export const packApplied = (applied: Applied): Uint8Array => {
    if (applied.id !== undefined && transactionIdOf(applied.id) === undefined) throw new Error("a transaction's id is 32 bytes");
    return Applied.encodeChecked({
        id: applied.id ?? null,
        block: applied.block ? { number: applied.block.number, id: applied.block.id } : null,
        answers: applied.answers ? [...applied.answers] : null,
    });
};

/**
 * The packed `Verifiers`: the verify services an app's plugin may name in evidence, each by its account's number
 * (the broker's `set_verifiers`). `undefined`: the list could not be read, which is another answer than the empty
 * list (the app has none).
 */
export const packVerifiers = (services: readonly bigint[] | undefined): Uint8Array => Verifiers.encodeChecked({ list: services ? [...services] : null });

/**
 * The file store's `setAppPath(app, path, id)` (packages/user/Ipfs/service/src/lib.rs): a write into the folder
 * `apps/<app>` of the sender's files, which the chain holds to the sender's grant for that app and its quota.
 */
const SetAppPathArgs = record("setAppPath", { app: account, path: utf8, id: utf8 });
export type SetAppPath = { app: bigint; path: string; id: string };
/** The file store's `setAppPath` arguments from their bytes; undefined: not exactly those. */
export const setAppPathOf = (data: Uint8Array): SetAppPath | undefined => {
    try {
        if (!SetAppPathArgs.validate(data).ok) return undefined;
        const a = SetAppPathArgs.decode(data);
        // Canonical only: bytes that read as these arguments but are not what packing them gives are refused.
        const again = SetAppPathArgs.encodeChecked(a);
        if (again.length !== data.length || again.some((b: number, i: number) => b !== data[i])) return undefined;
        return { app: a.app, path: a.path, id: a.id };
    } catch {
        return undefined;
    }
};
/** The same arguments packed (what `setAppPathOf` reads). */
export const packSetAppPath = (a: SetAppPath): Uint8Array => SetAppPathArgs.encodeChecked({ app: a.app, path: a.path, id: a.id });

/**
 * The file store's `setAppPathIf(app, path, id, was)` (packages/user/Ipfs/service/src/lib.rs): `setAppPath`, which the
 * chain also refuses where what is at the path is not what the writer read (`was`: a content id, or null where it read
 * that nothing was there). The same write into `apps/<app>`, held to the same grant and quota.
 */
const SetAppPathIfArgs = record("setAppPathIf", { app: account, path: utf8, id: utf8, was: optional(utf8) });
export type SetAppPathIf = SetAppPath & { was: string | null };
/** The file store's `setAppPathIf` arguments from their bytes; undefined: not exactly those. */
export const setAppPathIfOf = (data: Uint8Array): SetAppPathIf | undefined => {
    try {
        if (!SetAppPathIfArgs.validate(data).ok) return undefined;
        const a = SetAppPathIfArgs.decode(data);
        // Canonical only, as for `setAppPath`.
        const again = SetAppPathIfArgs.encodeChecked(a);
        if (again.length !== data.length || again.some((b: number, i: number) => b !== data[i])) return undefined;
        return { app: a.app, path: a.path, id: a.id, was: a.was ?? null };
    } catch {
        return undefined;
    }
};
/** The same arguments packed (what `setAppPathIfOf` reads). */
export const packSetAppPathIf = (a: SetAppPathIf): Uint8Array => SetAppPathIfArgs.encodeChecked({ app: a.app, path: a.path, id: a.id, was: a.was });

/**
 * `key-roots`' two CREATE-ONLY actions (packages/user/KeyRoots/service/src/lib.rs), as the service reads them:
 * `publishAccount(suite, firstContact)` and `publishAppKey(app, kind, key)`. They are packed HERE and nowhere
 * parsed: whoever checks one builds the bytes it expects and compares (./consent.ts, the publication suffix).
 */
export const KEY_ROOTS_APP = "key-roots";
export const PUBLISH_ACCOUNT = "publishAccount";
export const PUBLISH_APP_KEY = "publishAppKey";
/** The suite of an app's keys and of first contact (rust/psibase_app_keys `APP_KEYS_SUITE`). */
export const APP_KEYS_SUITE = 2;
export const KEY_PLAIN = 1;
export const KEY_EXTENDED = 2;
const PublishAccountArgs = record(PUBLISH_ACCOUNT, { suite: u8, firstContact: bytes });
const PublishAppKeyArgs = record(PUBLISH_APP_KEY, { app: account, kind: u8, key: bytes });
/**
 * `key-roots::set`, as the host adds it (./publications.ts) and the check builds it (./consent.ts): THE ACCOUNT'S TWO
 * OLDER KEY ROOTS, CREATED ONLY (`expectVersion` 0: where the account has a pair the service does nothing and the
 * action succeeds, so it never replaces one and never fails the transaction it ends), of the one suite there is (packages/user/Vault/ui/src/key-roots.ts `SUITE`). Each root is 65 bytes.
 * It is the one form of `set` this origin sends, and it goes away whole when signing moves to the statement key
 * (packages/user/KeyRoots/APP-KEYS-DESIGN.md, section 9A).
 */
export const SET_ROOTS = "set";
export const ROOTS_SUITE = 1;
/**
 * `key-roots` and the three methods of a publication AS THE CHAIN READS THEM: each of the names above numbered once,
 * here, when this module loads (a name that gave no number stops it loading; and so does `key-roots` if its number
 * did not give the name back: ./origin.ts `listed`). What adds a publication (./publications.ts) and what finds one
 * (./consent.ts) hold these numbers, and compare no name.
 */
export const KEY_ROOTS_NUMBER = listed(KEY_ROOTS_APP).number;
export const SET_ROOTS_METHOD = actionMethod(SET_ROOTS);
export const PUBLISH_ACCOUNT_METHOD = actionMethod(PUBLISH_ACCOUNT);
export const PUBLISH_APP_KEY_METHOD = actionMethod(PUBLISH_APP_KEY);
const SetRootsArgs = record(SET_ROOTS, { expectVersion: u32, suite: u8, encRoot: bytes, sigRoot: bytes });
export const packSetRoots = (enc: Uint8Array, sig: Uint8Array): Uint8Array => SetRootsArgs.encodeChecked({ expectVersion: 0, suite: ROOTS_SUITE, encRoot: enc, sigRoot: sig });
/** `publishAccount`'s arguments for a first-contact key (65 bytes). */
export const packPublishAccount = (firstContact: Uint8Array): Uint8Array => PublishAccountArgs.encodeChecked({ suite: APP_KEYS_SUITE, firstContact });
/** `publishAppKey`'s arguments: the app by its number, 1 with a plain key (33 bytes) or 2 with an extended one (65). */
export const packPublishAppKey = (app: bigint, kind: typeof KEY_PLAIN | typeof KEY_EXTENDED, key: Uint8Array): Uint8Array => PublishAppKeyArgs.encodeChecked({ app, kind, key });
