// How a token is written, kept on THIS DEVICE once an account's view
// learned it from the wallet: a visitor's view is not told (the wallet's
// plugin answers an account only: SPEC-PROBLEMS P16), so a visitor who
// was here before sees the names and decimal places this device saw
// last. A token's decimal places never change; its name can, and is put
// right the next time an account's view reads it.
import type { TokenInfo } from "./plugin";

const KEY = "trade:tokens";

type Kept = Record<string, { precision: number; label: string }>;

const read = (storage: Pick<Storage, "getItem">): Kept => {
    try {
        const kept = JSON.parse(storage.getItem(KEY) ?? "{}");
        return kept && typeof kept === "object" ? (kept as Kept) : {};
    } catch {
        return {};
    }
};

/** The tokens as the page shows them: what the plugin said where it knows; else what this device kept; else as given. Keeps what is known. */
export const withKept = (tokens: TokenInfo[], storage: Pick<Storage, "getItem" | "setItem"> | undefined = globalThis.localStorage): TokenInfo[] => {
    if (!storage) return tokens;
    const kept = read(storage);
    let learned = false;
    const out = tokens.map((t) => {
        if (t.known) {
            const had = kept[t.id];
            if (!had || had.precision !== t.precision || had.label !== t.label) {
                kept[t.id] = { precision: t.precision, label: t.label };
                learned = true;
            }
            return t;
        }
        const had = kept[t.id];
        return had && Number.isInteger(had.precision) && typeof had.label === "string" ? { id: t.id, precision: had.precision, label: had.label, known: true } : t;
    });
    if (learned) {
        try {
            storage.setItem(KEY, JSON.stringify(kept));
        } catch {
            // No room, or no storage: nothing is kept.
        }
    }
    return out;
};
