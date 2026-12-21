// THE BYTE VALUES OF A CALL AND OF ITS RESULT, as this host carries them (the same shape and limits as common-lib's
// messaging/client-plugin.ts `Beside`): a `Uint8Array` among a page's arguments, or in a result, travels BESIDE the
// JSON as bytes, at every hop here (frame, port, host, broker), and is never text or a list of numbers. The JSON
// holds its marker at its place: `marker` (32 upper-case hex digits the sender chose for this one message) and the
// value's number in `bytes` (8 hex digits). Nothing in this directory reads the JSON or the bytes: where a marker
// may stand is said by the plugin's schema, in the broker (rust/psibase_broker/src/reflect.rs).
export type Beside = { marker: string; bytes: Uint8Array[] };

/** The most the byte values of one message may be together, and how many there may be. */
export const CALL_BYTES_MAX = 8 * 1024 * 1024;
export const CALL_BYTES_MAX_VALUES = 64;

/** Whether `value` is byte values as they are carried: a marker, and at most `CALL_BYTES_MAX_VALUES` `Uint8Array` (of whichever window or worker made them) of at most `CALL_BYTES_MAX` together. */
export const isBeside = (value: unknown): value is Beside => {
    const v = value as { marker?: unknown; bytes?: unknown } | null;
    if (!v || typeof v.marker !== "string" || !/^[0-9A-F]{32}$/.test(v.marker) || !Array.isArray(v.bytes) || v.bytes.length > CALL_BYTES_MAX_VALUES) return false;
    let total = 0;
    for (const bytes of v.bytes as unknown[]) {
        if (Object.prototype.toString.call(bytes) !== "[object Uint8Array]") return false;
        total += (bytes as Uint8Array).byteLength;
        if (total > CALL_BYTES_MAX) return false;
    }
    return true;
};

/** What of `beside` is handed over to the next window or worker, not copied. */
export const transferOfBeside = (beside: Beside | undefined): Transferable[] => [...new Set((beside?.bytes ?? []).map((bytes) => bytes.buffer as ArrayBuffer))];
