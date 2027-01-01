import { bytesToHex } from "@noble/hashes/utils";

import { VaultError } from "../core";
import { type BytesField, KS_FIELDS, WireRefusal, bytesAs, isBytes } from "../keystore-wire";
import { MAX_INPUT, MAX_LIBRARIES, MAX_MODULE, MAX_RECORDS, isMethod, pack, unpack } from "./module";
import { RECORD_OVERHEAD, openRecord, recordKey, sealRecord } from "./records";
import { runModule } from "./runner-client";
import type { Offered } from "./runner-core";

export interface SealedRunAsked {
    hash: Uint8Array;
    module?: Uint8Array;
    libraries: Uint8Array[];
    method: string;
    records: Uint8Array[];
    args: Uint8Array;
}

const refused = (message: string, detail?: Record<string, unknown>) => new VaultError("invalid-input", message, detail);
/** The members of the request that are bytes (../keystore-wire.ts): the hash, each record, the arguments. */
const FIELDS = KS_FIELDS["ks/sealed-run"].request;
/** A member that is bytes, as bytes, in a new array of its own. Text is refused in words and never converted: no hex is read here. */
const bytesOf = (field: BytesField, value: unknown): Uint8Array => {
    try {
        return bytesAs(field, value);
    } catch (e) {
        throw e instanceof WireRefusal ? refused(e.message) : e;
    }
};

/**
 * A MODULE'S BYTES ARE READ BY THE READER OF EVERY OTHER BYTE MEMBER (`bytesOf`): by what the value is, into a new
 * array of its own, and text or a bare buffer is refused in the reader's words. (The table has no row for them: it
 * names what another protocol writes as text, and a module is bytes on every road.) Its bound, 1 to `MAX_MODULE`, is
 * held first: bytes beyond it are not copied to be refused.
 */
const moduleOf = (what: string, value: unknown, bound: string): Uint8Array => {
    if (isBytes(value) && (value.length === 0 || value.length > MAX_MODULE)) throw refused(bound);
    return bytesOf({ is: "bytes", what }, value);
};

export const sealedRunAsked = (request: { hash?: unknown; module?: unknown; libraries?: unknown; method?: unknown; records?: unknown; args?: unknown }): SealedRunAsked => {
    // (32 bytes: the table says so, and the reader holds it.)
    const hash = bytesOf(FIELDS.hash, request.hash);
    const module = request.module === undefined ? undefined : moduleOf("a module", request.module, `a module is 1 to ${MAX_MODULE} bytes`);
    const offered = request.libraries ?? [];
    const manyLibraries = `the libraries are at most ${MAX_LIBRARIES} modules of 1 to ${MAX_MODULE} bytes`;
    if (!Array.isArray(offered) || offered.length > MAX_LIBRARIES) throw refused(manyLibraries);
    const libraries = offered.map((library) => moduleOf("a library", library, manyLibraries));
    if (!isMethod(request.method)) throw refused("a method is 1 to 64 of a-z, 0-9 and '_', and starts with a letter");
    if (!Array.isArray(request.records) || request.records.length > MAX_RECORDS) throw refused(`at most ${MAX_RECORDS} records a call`);
    const records = request.records.map((record) => bytesOf(FIELDS.records.of, record));
    const args = bytesOf(FIELDS.args, request.args);
    const opened = records.reduce((sum, record) => sum + 4 + Math.max(0, record.length - RECORD_OVERHEAD), 4 + args.length);
    if (opened > MAX_INPUT) throw refused(`the opened records and the arguments are at most ${MAX_INPUT} bytes a call`);
    return { hash, module, libraries, method: request.method, records, args };
};

/** Safety: a library is kept under the hash of its bytes made here, whatever it was offered for. */
export const librariesOffered = (asked: SealedRunAsked): Promise<Offered[]> =>
    Promise.all(asked.libraries.map(async (module) => ({ hash: bytesToHex(new Uint8Array(await crypto.subtle.digest("SHA-256", module as BufferSource))), module })));

/** Safety: the bytes run are the bytes named, by a hash made here; a hash somebody states is taken for no bytes but these. */
export const moduleIsTheOneNamed = async (asked: SealedRunAsked) => {
    if (!asked.module) return;
    const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", asked.module as BufferSource));
    if (hash.some((byte, i) => byte !== asked.hash[i])) throw refused("the bytes are not the module that was named", { reason: "not-this-module" });
};

/** Safety: every record is opened and sealed here under `key`; the module sees opened bytes and never the key. */
export const sealedRun = async (key: Uint8Array, asked: SealedRunAsked): Promise<{ result: Uint8Array; sealed: Uint8Array[] }> => {
    const aes = await recordKey(key);
    const opened = await Promise.all(asked.records.map((record) => openRecord(aes, record)));
    let output: Uint8Array | undefined;
    try {
        const index = opened.findIndex((plain) => !plain);
        if (index >= 0) throw refused("a record was not sealed by this module for this app and account on this network, or was changed", { reason: "not-sealed-here", index });
        output = await runModule(bytesToHex(asked.hash), asked.method, pack(opened as Uint8Array[], asked.args));
        const said = unpack(output);
        if (!said) throw refused("the module's answer is not records to seal and a result", { reason: "module-failed" });
        try {
            const sealed = await Promise.all(said.records.map((record) => sealRecord(aes, record)));
            // (`rest` is an array of its own, cut by `unpack` with a copy: what is wiped below is not it.)
            return { result: said.rest, sealed };
        } finally {
            said.records.forEach((record) => record.fill(0));
        }
    } finally {
        opened.forEach((plain) => plain?.fill(0));
        output?.fill(0);
    }
};
