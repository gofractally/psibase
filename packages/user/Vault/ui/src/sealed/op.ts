import { bytesToHex, hexToBytes } from "@noble/hashes/utils";

import { VaultError } from "../core";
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

const HEX = /^(?:[0-9a-f]{2})*$/;
const refused = (message: string, detail?: Record<string, unknown>) => new VaultError("invalid-input", message, detail);
const hex = (value: unknown, what: string): Uint8Array => {
    if (typeof value !== "string" || !HEX.test(value)) throw refused(`${what} is not bytes in hex`);
    return hexToBytes(value);
};

const isModule = (value: unknown): value is Uint8Array => value instanceof Uint8Array && value.length > 0 && value.length <= MAX_MODULE;

export const sealedRunAsked = (request: { hash?: unknown; module?: unknown; libraries?: unknown; method?: unknown; records?: unknown; args?: unknown }): SealedRunAsked => {
    const hash = hex(request.hash, "the module's hash");
    if (hash.length !== 32) throw refused("the module's hash is 32 bytes");
    const module = request.module;
    if (module !== undefined && !isModule(module)) throw refused(`a module is 1 to ${MAX_MODULE} bytes`);
    const libraries = request.libraries ?? [];
    if (!Array.isArray(libraries) || libraries.length > MAX_LIBRARIES || !libraries.every(isModule)) throw refused(`the libraries are at most ${MAX_LIBRARIES} modules of 1 to ${MAX_MODULE} bytes`);
    if (!isMethod(request.method)) throw refused("a method is 1 to 64 of a-z, 0-9 and '_', and starts with a letter");
    if (!Array.isArray(request.records) || request.records.length > MAX_RECORDS) throw refused(`at most ${MAX_RECORDS} records a call`);
    const records = request.records.map((record) => hex(record, "a record"));
    const args = hex(request.args, "the arguments");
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
export const sealedRun = async (key: Uint8Array, asked: SealedRunAsked): Promise<{ result: string; sealed: string[] }> => {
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
            return { result: bytesToHex(said.rest), sealed: sealed.map(bytesToHex) };
        } finally {
            said.records.forEach((record) => record.fill(0));
        }
    } finally {
        opened.forEach((plain) => plain?.fill(0));
        output?.fill(0);
    }
};
