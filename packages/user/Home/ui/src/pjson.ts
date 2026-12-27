// A PJSON DOCUMENT AS PLAIN VALUES. The dock reads two documents that are pjson, as every document of a psibase app
// is: the network's profile (Branding's PROFILE.md) and the list of the desktop app's downloads (downloads-core.ts).
// THE DECODER IS PSIO'S OWN (the source the build fetches to external/psio, as the supervisor's `live/psio.ts` takes
// psio's pssz): no byte is read by hand here. This file only turns what it gives into objects, lists, text and numbers.
import { PjsonObject, PjsonRows, PjsonString, pjsonDecode } from "../../../../../external/psio/js/src/pjson";

const text = new TextDecoder();
const key = (name: string | PjsonString) => (typeof name === "string" ? name : text.decode(name.bytes));

/** What psio decoded, as plain values: an object for an object (a later member of the same name wins), a list for a list or rows, a number for an integer that fits one. */
export const plain = (value: unknown): unknown => {
    if (value instanceof PjsonObject) return Object.fromEntries(value.entries.map(([name, member]) => [key(name), plain(member)]));
    if (value instanceof PjsonRows) return value.records.map(plain);
    if (value instanceof Map) return Object.fromEntries([...value].map(([name, member]) => [String(name), plain(member)]));
    if (value instanceof PjsonString) return text.decode(value.bytes);
    if (Array.isArray(value)) return value.map(plain);
    if (typeof value === "bigint") return value >= BigInt(Number.MIN_SAFE_INTEGER) && value <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(value) : value.toString();
    return value;
};

/** The document's value; undefined: these bytes are not pjson. */
export const readPjson = (bytes: Uint8Array): unknown => {
    try {
        return plain(pjsonDecode(bytes));
    } catch {
        return undefined;
    }
};
