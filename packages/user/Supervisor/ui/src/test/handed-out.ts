// FOR TESTS: A TRANSACTION AS THE BROKER HANDS ONE OUT, written by name, and what the host hands the broker back,
// read. No broker runs in most tests of ../host: they hand the host the broker's host calls as records and note what
// the host would answer. A transaction's host call (`submit`) is ONE PACKED RECORD and no JSON
// (rust/psibase_broker/src/wasm.rs), so a test that means "tokens' plugin sends a transfer for shop's page" writes
// that by name here and the host is handed the bytes.
//
// THE RECORDS ARE DECLARED HERE A SECOND TIME, ON PURPOSE: the writer of what a test hands the host's reader, and
// the reader of what the host packed, are not the host's own declarations (../host/transaction.ts), so a member
// the host reads at the wrong place, or packs at one, is not written and read back the same wrong way. Both
// declarations are held to the crates' own cases (../host/submit-record.test.ts).
import * as psio from "../../../../../../external/psio/js/src/index";
import { accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import type { HostCall } from "../host/broker";
import { actionMethod } from "../method-number";

const { record, list, optional, bool, bytes, fixedBytes, utf8, u8, u32, u64 } = psio;
const TxAction = record("TxAction", { service: u64, method: u64, data: bytes });
const Evidence = record("Evidence", { verifyService: u64, claim: bytes, proof: bytes });
const Submit = record("Submit", { actions: list(TxAction), evidence: optional(list(Evidence)), evidenceBy: optional(list(u64)), own: optional(list(u32)) });
const Joined = record("Joined", { service: u64, how: u8 });
const SubmitCall = record("SubmitCall", {
    from: u64,
    app: u64,
    origin: u64,
    root: u64,
    fuel: u32,
    ownView: bool,
    confirm: bool,
    joined: list(Joined),
    submit: Submit,
    permission: optional(utf8),
    under: optional(u64),
});
const Stamp = record("Stamp", { number: u32, id: utf8 });
const Applied = record("Applied", { id: optional(fixedBytes(32)), block: optional(Stamp), answers: optional(list(bytes)) });
const Verifiers = record("Verifiers", { list: optional(list(u64)) });

/**
 * An account as a test writes it: its NUMBER, or a text of it the tree's codec reads (a name; a name, `+` and a
 * sub-account's number; the `#` text of a number). A module's address `app/view` reads as its app, as the broker
 * numbers one. A text that is no account's is the test's mistake, and is thrown.
 */
export type Account = string | bigint;
const account = (written: Account): bigint => {
    if (typeof written === "bigint") return written;
    const number = accountNumberFromString(written.split("/")[0]);
    if (number === 0n) throw new Error(`a test wrote an account that is none: ${written}`);
    return number;
};
/** Bytes as a test writes them: hex text, a list of numbers, or the bytes. */
export type Bytes = string | readonly number[] | Uint8Array;
const some = (written: Bytes): Uint8Array => (typeof written === "string" ? psio.fromHex(written) : Uint8Array.from(written));

/** A send as a test writes it. A member left out, or `null`, is a member the record does not have. */
export type WrittenSend = {
    /** A method by its name, or by its number. */
    actions: readonly { service: Account; method: string | bigint; data: Bytes }[];
    evidence?: readonly { verify_service: Account; claim: Bytes; proof: Bytes }[] | null;
    evidence_by?: readonly Account[] | null;
    own?: readonly number[] | null;
};
/** How a joined service was allowed: the library's number for it, or one of the two ways by its word (1 once, 2 standing). */
export type How = number | "once" | "standing";
/** A transaction as a test writes it: every member of the broker's `SubmitCall`. */
export type WrittenCall = WrittenSend & {
    from: Account;
    app: Account;
    origin: Account;
    root: number | bigint;
    fuel?: number;
    ownView?: boolean;
    confirm?: boolean;
    joined?: readonly { service: Account; how: How }[] | null;
    permission?: string | null;
    under?: Account | null;
};

/** The packed `SubmitCall` of what a test wrote: the bytes the broker hands a host for it. */
export const packedCall = (call: WrittenCall): Uint8Array =>
    SubmitCall.encodeChecked({
        from: account(call.from),
        app: account(call.app),
        origin: account(call.origin),
        root: BigInt(call.root),
        fuel: call.fuel ?? 0,
        ownView: call.ownView ?? false,
        confirm: call.confirm ?? false,
        joined: (call.joined ?? []).map((j) => ({ service: account(j.service), how: j.how === "once" ? 1 : j.how === "standing" ? 2 : j.how })),
        submit: {
            actions: call.actions.map((a) => ({ service: account(a.service), method: typeof a.method === "bigint" ? a.method : actionMethod(a.method), data: some(a.data) })),
            evidence: call.evidence ? call.evidence.map((piece) => ({ verifyService: account(piece.verify_service), claim: some(piece.claim), proof: some(piece.proof) })) : null,
            evidenceBy: call.evidence_by ? call.evidence_by.map(account) : null,
            own: call.own ? [...call.own] : null,
        },
        permission: call.permission ?? null,
        under: call.under === undefined || call.under === null ? null : account(call.under),
    });

/**
 * A host call as a test writes it: the routing every call has, its arguments as JSON text, and, FOR A TRANSACTION,
 * the broker's own members of it by name (`confirm`, `under`, `joined`, `permission`, `fuel`), with the send as the
 * JSON text of a `WrittenSend`, or as `send` where it holds what JSON does not (a number of 64 bits). `record`:
 * members of the transaction's RECORD that are to differ from what the routing says (a test of what the host does
 * when they do).
 */
export type WrittenHostCall = {
    id: number;
    from: string;
    app: string;
    origin: string;
    root: number;
    own: boolean;
    method: string;
    json: string;
    notification: boolean;
    confirm?: boolean;
    under?: Account | null;
    joined?: readonly { service: Account; how: How }[] | null;
    permission?: string | null;
    fuel?: number;
    send?: WrittenSend;
    record?: Partial<Pick<WrittenCall, "from" | "app" | "origin" | "root">>;
};

/**
 * THE HOST CALL AS THE BROKER HANDS IT OUT (../host/broker.ts `HostCall`). For `submit`: `json` is the empty text and
 * `packed` the one packed record; nothing of the transaction stands beside it. For every other call: the routing
 * and the JSON as written, and no record.
 */
export const handedOut = (call: WrittenHostCall): HostCall => {
    const { confirm, under, joined, permission, fuel, send: written, record: differing, ...routing } = call;
    if (call.method !== "submit") return { ...routing, packed: null };
    const send = written ?? (JSON.parse(call.json) as WrittenSend);
    const packed = packedCall({ ...send, from: call.from, app: call.app, origin: call.origin, root: call.root, fuel, ownView: call.own, confirm, joined, permission, under, ...differing });
    return { ...routing, json: "", packed };
};

/** Exactly one packed record of `type`: bytes that read as one and are what packing it again gives. Thrown otherwise: the host packed what the broker would refuse. */
const one = <T>(type: { validate(packed: Uint8Array): { ok: boolean }; decode(packed: Uint8Array): T; encodeChecked(value: T): Uint8Array }, packed: Uint8Array, what: string): T => {
    if (!type.validate(packed).ok) throw new Error(`the host handed the broker what is no packed ${what}`);
    const value = type.decode(packed);
    const again = type.encodeChecked(value);
    if (again.length !== packed.length || again.some((b, i) => b !== packed[i])) throw new Error(`the host handed the broker a packed ${what} in another form than its one`);
    return value;
};

/** What a test reads of a packed `Applied`: only the members the record has. Bytes as hex text. */
export type ReadApplied = { id?: string; block?: { number: number; id: string }; answers?: string[] };
/** The packed `Applied` the host hands the broker for a transaction that was applied, read strictly. */
export const appliedOf = (packed: Uint8Array): ReadApplied => {
    const read = one(Applied, packed, "Applied") as { id?: Uint8Array | null; block?: { number: number; id: string } | null; answers?: Uint8Array[] | null };
    return {
        ...(read.id ? { id: psio.toHex(read.id) } : {}),
        ...(read.block ? { block: { number: read.block.number, id: read.block.id } } : {}),
        ...(read.answers ? { answers: read.answers.map((answer) => psio.toHex(answer)) } : {}),
    };
};

/** The packed `Verifiers` the host hands the broker, read strictly: the accounts' numbers in the list's order; `null`: the record says the list could not be read. */
export const verifiersOf = (packed: Uint8Array): bigint[] | null => {
    const read = one(Verifiers, packed, "Verifiers") as { list?: bigint[] | null };
    return read.list ? [...read.list] : null;
};
