// A psibase transaction as its PACKED BYTES (pssz), for the one check made
// before a client plugin's transaction is signed (./consent.ts): what is
// checked is what is signed, read from the bytes, not a description of it.
//
// These mirror rust/psibase/src/block.rs (`Tapos`, `Action`, `Claim`,
// `Transaction`, `SignedTransaction`) and the two actions that keep a
// payer's fuel up (see FUEL in ./consent.ts). They are verified against
// bytes the Rust types packed (transaction.test.ts). Reading is STRICT:
// bytes that are not exactly one such record are an error, never a part.
import { accountNumber as encodeAccount } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import * as psio from "../../../../../../external/psio/js/src/index";
import { actionMethod } from "../method-number";

const { record, field, list, optional, nested } = psio;
const { bytes, fixedBytes, utf8, u8, u16, u32, u64, i64, bool } = psio;

/** An AccountNumber and a MethodNumber are their u64. */
const account = u64;
const method = u64;

const Tapos = record("Tapos", { expiration: i64, refBlockSuffix: u32, flags: u16, refBlockIndex: u8 }, { fixed: true });
const Action = record("Action", { sender: account, service: account, method, rawData: bytes });
const Claim = record("Claim", { service: account, rawData: bytes });
const Transaction = record("Transaction", { tapos: Tapos, actions: list(Action), claims: list(Claim) });
const SignedTransaction = record("SignedTransaction", {
    transaction: nested(Transaction, { deferred: true }),
    proofs: list(bytes),
    subjectiveData: optional(list(bytes)),
});

/** One action as the chain reads it: the sender, the service and the method by their NUMBERS (compare with `accountNumber`, `methodNumber`). */
export type PackedAction = { sender: bigint; service: bigint; method: bigint; data: Uint8Array };
/** One claim as the chain reads it: the verify service by its NUMBER, and the claim's bytes. */
export type PackedClaim = { service: bigint; data: Uint8Array };
export type Tapos = { /** Seconds since the epoch. */ expiration: bigint; refBlockSuffix: number; flags: number; refBlockIndex: number };


/** Signing accepts a literal account name, never a debug ID. */
export const accountNumber = (name: string): bigint | undefined => encodeAccount(name) || undefined;

/** A method's name as its number (the chain's MethodNumber). */
export { methodNumber } from "../method-number";

/**
 * The packed `Transaction` of these actions. `tapos` and the claims are
 * the signer's to fill (the key store's, later the vault's); a check made
 * before they are known packs none, and the check reads neither.
 */
export const packTransaction = (
    actions: { sender: string | bigint; service: string | bigint; method: string | bigint; data: Uint8Array }[],
    tapos: Tapos = { expiration: 0n, refBlockSuffix: 0, flags: 0, refBlockIndex: 0 },
    claims: PackedClaim[] = [],
): Uint8Array => {
    const number = (account: string | bigint) => {
        const n = typeof account === "bigint" ? account : accountNumber(account);
        if (n === undefined) throw new Error(`not an account: ${account}`);
        return n;
    };
    return Transaction.encodeChecked({
        tapos,
        actions: actions.map((a) => ({
            sender: number(a.sender),
            service: number(a.service),
            method: actionMethod(a.method),
            rawData: a.data,
        })),
        claims: claims.map((c) => ({ service: c.service, rawData: c.data })),
    });
};

/** A packed `Transaction`, read strictly. Throws on bytes that are not exactly one, in its one form. */
const read = (packed: Uint8Array) => {
    if (!Transaction.validate(packed).ok) throw new Error("not a packed transaction");
    const tx = Transaction.decode(packed);
    // Canonical only: bytes that read as a transaction but are not what packing it gives are refused.
    const again = Transaction.encodeChecked(tx);
    if (again.length !== packed.length || again.some((b: number, i: number) => b !== packed[i])) throw new Error("not a packed transaction in its one form");
    return tx;
};

/** The actions of a packed `Transaction`, in order. Throws on bytes that are not exactly one. */
export const actionsOf = (packed: Uint8Array): PackedAction[] => {
    const tx = read(packed);
    return tx.actions.map((a: { sender: bigint; service: bigint; method: bigint; rawData: Uint8Array }) => ({
        sender: a.sender,
        service: a.service,
        method: a.method,
        data: a.rawData,
    }));
};

/** The claims of a packed `Transaction`, in order (the signer's key claim, then any evidence's). Throws as `actionsOf` does. */
export const claimsOf = (packed: Uint8Array): PackedClaim[] =>
    read(packed).claims.map((c: { service: bigint; rawData: Uint8Array }) => ({ service: c.service, data: c.rawData }));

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

// ---- THE NEXT FORM (doc/consensus/claims.md; gofractally/psibase#3275, #3274) ----
//
// The header loses the 4 bytes of the named block's id and gains the 2 of the budget for the transaction's proofs
// (13 bytes, so a `Transaction` begins `15000000`); a claim names its checker by the 8 bytes of its code's id, not
// by an account. `Action` and `SignedTransaction` are what they were: the outer record does not look inside the
// transaction it carries, so `signedOf`, `transactionOfSigned` and `packSignedTransaction` above serve both forms.
//
// NO NODE SPEAKS THESE BYTES YET, and nothing of the host calls what follows: the records stand beside the present
// ones, held to doc/consensus/vectors/signed-transaction.json (transaction-next.test.ts), until every caller moves
// in one change and the present form leaves.

const NextTapos = record("Tapos", { expiration: i64, flags: u16, refBlockIndex: u8, claimBudget: u16 }, { fixed: true });
const NextClaim = record("Claim", { verifier: fixedBytes(8), rawData: bytes });
const NextTransaction = record("Transaction", { tapos: NextTapos, actions: list(Action), claims: list(NextClaim) });

/** The next form's header. `flags`: 1 do not broadcast, 2 sequenced; the chain refuses any other bit. `claimBudget`: the 16-bit pattern of the budget for the proofs of the transaction's claims, 0 with no claim. */
export type NextTapos = { /** Seconds since the epoch; of a sequenced transaction, its sequence. */ expiration: bigint; flags: number; refBlockIndex: number; claimBudget: number };
/** One claim of the next form as the chain reads it: the 8 bytes of the id of the code that checks it, and the claim's bytes. */
export type NextClaim = { verifier: Uint8Array; data: Uint8Array };

const KNOWN_FLAGS = 1 | 2;

/** The packed `Transaction` of the next form, as `packTransaction` packs the present one. Throws on flags the chain refuses and on a verifier that is not 8 bytes. */
export const packNextTransaction = (
    actions: { sender: string | bigint; service: string | bigint; method: string | bigint; data: Uint8Array }[],
    tapos: NextTapos = { expiration: 0n, flags: 0, refBlockIndex: 0, claimBudget: 0 },
    claims: NextClaim[] = [],
): Uint8Array => {
    const number = (account: string | bigint) => {
        const n = typeof account === "bigint" ? account : accountNumber(account);
        if (n === undefined) throw new Error(`not an account: ${account}`);
        return n;
    };
    if (tapos.flags & ~KNOWN_FLAGS) throw new Error("flags with a bit the chain refuses");
    if (claims.some((c) => c.verifier.length !== 8)) throw new Error("a claim's verifier is 8 bytes");
    return NextTransaction.encodeChecked({
        tapos,
        actions: actions.map((a) => ({
            sender: number(a.sender),
            service: number(a.service),
            method: actionMethod(a.method),
            rawData: a.data,
        })),
        claims: claims.map((c) => ({ verifier: c.verifier, rawData: c.data })),
    });
};

/** A packed `Transaction` of the next form, read strictly, as `read` reads the present one: its one form only, and no flags the chain refuses. The present form's bytes are not one. */
const readNext = (packed: Uint8Array) => {
    if (!NextTransaction.validate(packed).ok) throw new Error("not a packed transaction");
    const tx = NextTransaction.decode(packed);
    const again = NextTransaction.encodeChecked(tx);
    if (again.length !== packed.length || again.some((b: number, i: number) => b !== packed[i])) throw new Error("not a packed transaction in its one form");
    if (tx.tapos.flags & ~KNOWN_FLAGS) throw new Error("a transaction whose flags have a bit the chain refuses");
    return tx;
};

/** The header of a packed `Transaction` of the next form. Throws on bytes that are not exactly one. */
export const nextTaposOf = (packed: Uint8Array): NextTapos => {
    const { tapos } = readNext(packed);
    return { expiration: tapos.expiration, flags: tapos.flags, refBlockIndex: tapos.refBlockIndex, claimBudget: tapos.claimBudget };
};

/** The actions of a packed `Transaction` of the next form, in order. Throws as `nextTaposOf` does. */
export const nextActionsOf = (packed: Uint8Array): PackedAction[] =>
    readNext(packed).actions.map((a: { sender: bigint; service: bigint; method: bigint; rawData: Uint8Array }) => ({
        sender: a.sender,
        service: a.service,
        method: a.method,
        data: a.rawData,
    }));

/** The claims of a packed `Transaction` of the next form, in order. Throws as `nextTaposOf` does. */
export const nextClaimsOf = (packed: Uint8Array): NextClaim[] =>
    readNext(packed).claims.map((c: { verifier: Uint8Array; rawData: Uint8Array }) => ({ verifier: c.verifier, data: c.rawData }));

// ---- the arguments of the two fuel actions ----

// tokens's `Address` is FIXED AND FINAL (`definition_will_not_change`): 25 bytes, in line. The tag is a 64-bit
// number, 0 for none.
const Address = record("Address", { trustee: account, beneficiary: account, kind: u8, tag: u64 }, { fixed: true });
const Quantity = record("Quantity", { value: u64 });
/**
 * tokens `transfer(token_id, from, to, amount, memo, data, flags, terms)` (packages/user/Tokens/service/src/lib.rs).
 * `flags`: 1 a merkle event is asked for, 2 the transfer waits to be accepted.
 * `terms`: the terms the sender expects of the escrow it pays into; 0 states nothing.
 */
const TransferArgs = record("transfer", {
    token_id: u32,
    from: Address,
    to: Address,
    amount: Quantity,
    memo: field(utf8, { max: 80 }),
    data: bytes,
    flags: u8,
    terms: u8,
});

export type Transfer = {
    token: number;
    from: { trustee: bigint; beneficiary: bigint; kind: number; tag: bigint };
    to: { trustee: bigint; beneficiary: bigint; kind: number; tag: bigint };
    amount: bigint;
    memo: string;
    data: Uint8Array;
    flags: number;
    terms: number;
};

/** tokens's `transfer` arguments from their bytes; undefined: not exactly those. */
export const transferOf = (data: Uint8Array): Transfer | undefined => {
    try {
        if (!TransferArgs.validate(data).ok) return undefined;
        const a = TransferArgs.decode(data);
        // Canonical only: bytes that read as these arguments but are not what packing them gives are refused.
        const again = TransferArgs.encodeChecked(a);
        if (again.length !== data.length || again.some((b: number, i: number) => b !== data[i])) return undefined;
        const address = (x: { trustee: bigint; beneficiary: bigint; kind: number; tag: bigint }) => ({
            trustee: x.trustee,
            beneficiary: x.beneficiary,
            kind: x.kind,
            tag: x.tag,
        });
        return { token: a.token_id, from: address(a.from), to: address(a.to), amount: a.amount.value, memo: a.memo, data: a.data, flags: a.flags, terms: a.terms };
    } catch {
        return undefined;
    }
};

// ---- the user's auto-fill setting, as the resource app's client plugin keeps it on the device ----

/**
 * The plugin's `AutoFill` row (packages/system/VirtualServer/client-plugin/src/lib.rs): the ONE row of its
 * persistent table `AutoFill`, under the key of the number 0. The plugin's own test pins these bytes
 * (`the_devices_row_is_these_bytes_under_this_key`), and transaction.test.ts reads them from there.
 */
const AutoFillRow = record("AutoFill", { id: u8, on: bool, threshold_percent: u8, top_up: u64, at: u64 });
export const AUTO_FILL_TABLE = "AutoFill";
export const AUTO_FILL_KEY = "00";
/** What the device keeps: whether auto-fill is on, below what percent, and the top-up level in the smallest unit (0: the account's first fuel). */
export type AutoFillKept = { on: boolean; thresholdPercent: number; topUp: bigint };
/**
 * The row from its bytes as hex, as the host's tables hold a row: the plugin's runtime writes the digits A to F
 * as capitals (seen on a chain, 2026-12-11: a reader that took small letters only refused every transaction
 * that carried a fill), and hex is read in either case. Undefined: not exactly that row.
 */
export const autoFillRowOf = (hex: string): AutoFillKept | undefined => {
    try {
        if (hex.length % 2 !== 0 || !/^[0-9a-fA-F]*$/.test(hex)) return undefined;
        const data = Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));
        if (!AutoFillRow.validate(data).ok) return undefined;
        const row = AutoFillRow.decode(data);
        const again = AutoFillRow.encodeChecked(row);
        if (again.length !== data.length || again.some((b: number, i: number) => b !== data[i])) return undefined;
        if (row.id !== 0 || row.threshold_percent < 1 || row.threshold_percent > 100) return undefined;
        return { on: row.on, thresholdPercent: row.threshold_percent, topUp: row.top_up };
    } catch {
        return undefined;
    }
};

/** The arguments of an action that has none, as `psio::to_pssz(&())` packs them: one zero byte. */
export const NO_ARGUMENTS = Uint8Array.of(0);

/** tokens's `transfer` arguments packed (what `transferOf` reads). */
export const packTransfer = (t: Transfer): Uint8Array =>
    TransferArgs.encodeChecked({
        token_id: t.token,
        from: t.from,
        to: t.to,
        amount: { value: t.amount },
        memo: t.memo,
        data: t.data,
        flags: t.flags,
        terms: t.terms,
    });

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
        // Canonical only, as for a transfer.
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
        // Canonical only, as for a transfer.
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
const SetRootsArgs = record(SET_ROOTS, { expectVersion: u32, suite: u8, encRoot: bytes, sigRoot: bytes });
export const packSetRoots = (enc: Uint8Array, sig: Uint8Array): Uint8Array => SetRootsArgs.encodeChecked({ expectVersion: 0, suite: ROOTS_SUITE, encRoot: enc, sigRoot: sig });
/** `publishAccount`'s arguments for a first-contact key (65 bytes). */
export const packPublishAccount = (firstContact: Uint8Array): Uint8Array => PublishAccountArgs.encodeChecked({ suite: APP_KEYS_SUITE, firstContact });
/** `publishAppKey`'s arguments: the app by its number, 1 with a plain key (33 bytes) or 2 with an extended one (65). */
export const packPublishAppKey = (app: bigint, kind: typeof KEY_PLAIN | typeof KEY_EXTENDED, key: Uint8Array): Uint8Array => PublishAppKeyArgs.encodeChecked({ app, kind, key });
