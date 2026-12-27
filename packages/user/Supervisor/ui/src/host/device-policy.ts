import { record, u64, utf8 } from "../../../../../../external/psio/js/src/types";
import { accountNumberFromString } from "../../../../../shared-ui/lib/account-codec";
import { appNamePattern } from "../../../../../shared-ui/lib/account-form";

export const sharedPrefix = "shared/v1/";
export const handlerPrefix = "device-handler/v1/";
export const maxSharedKey = 512;
export const maxInlineValue = 40 * 1024;
export const maxSharedValue = 2 * 1024 * 1024;

export const isSharedTable = (app: string, table: string) =>
    appNamePattern.test(app) && table.startsWith(sharedPrefix) &&
    /^[A-Za-z][A-Za-z0-9_]{0,63}$/.test(table.slice(sharedPrefix.length));

export const sharedValueLimit = (app: string, table: string) => isSharedTable(app, table) ? maxSharedValue : maxInlineValue;

export const isLocalHandler = (app: string, table: string) =>
    table.startsWith(handlerPrefix) && isSharedTable(app, sharedPrefix + table.slice(handlerPrefix.length));

// Keep this wire schema and size checks in sync with Contacts' Kept and clean().
const Kept = record("Kept", { account: utf8, nickname: utf8, note: utf8, added_at: u64 });
const trimmed = (text: string) => !/^\p{White_Space}|\p{White_Space}$/u.test(text);

function contact(key: Uint8Array, value: Uint8Array | null): boolean {
    const name = utf8.decodeKey(key);
    if (!accountNumberFromString(name)) return false;
    if (value === null) return true;
    const kept = Kept.view(value);
    const account = kept.get("account"), nickname = kept.get("nickname"), note = kept.get("note");
    kept.get("added_at"); // Validate the remaining field before accepting the row.
    return account === name && trimmed(nickname) && trimmed(note) &&
        [...nickname].length <= 40 && !/\p{Cc}/u.test(nickname) &&
        nickname.toLowerCase() !== account && [...note].length <= 280;
}

type Validator = (key: Uint8Array, value: Uint8Array | null) => boolean;
// Closed by default. Only account-owned, independently mergeable data belongs
// here. Never replicate a plugin's grants, pending requests or device secrets.
const policy = new Map<string, Map<string, Validator>>([
    ["contacts", new Map([["Contact", contact]])],
]);

export const sharedTables: Readonly<Record<string, readonly string[]>> =
    Object.fromEntries(Array.from(policy, ([app, tables]) => [app, Array.from(tables.keys())]));

export function validateSharedRow(app: string, table: string, key: Uint8Array, value: Uint8Array | null): boolean {
    try {
        if (key.length > maxSharedKey || (value && value.length > sharedValueLimit(app, table))) return false;
        return policy.get(app)?.get(table)?.(key, value) ?? isSharedTable(app, table);
    } catch {
        return false;
    }
}
