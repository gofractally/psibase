// What this browser remembers about a passkey that gives no secret
// (fallback.ts): that it is one, and which of a signature's candidate keys
// is its real key. Not secret. Kept in a module of its own so that asking
// costs nothing but this file.
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex } from "@noble/hashes/utils";

export type FallbackKind = "es256" | "credential-id";

// This device also remembers the real key by 16 bits of its hash, which
// saves the tie-break prompt for a key made before keys carried the mark.
export const fingerprint = (key: Uint8Array) => bytesToHex(sha256(key)).slice(0, 4);

const HINT_KEY = "psibase.passkey-fallback.v1";

interface Hint {
    kind: FallbackKind;
    /** Fingerprint of the passkey's real key, for an es256 passkey. */
    mark?: string;
}

export const loadHint = (credentialId: Uint8Array): Hint | undefined => {
    try {
        const all = JSON.parse(window.localStorage.getItem(HINT_KEY) ?? "{}") as Record<string, Hint>;
        return all[bytesToHex(credentialId)];
    } catch {
        return undefined;
    }
};

/** Whether this browser knows the passkey to be one that works with a password. */
export const worksWithPassword = (credentialId: Uint8Array) => !!loadHint(credentialId);

export const saveHint = (credentialId: Uint8Array, hint: Hint) => {
    try {
        const all = JSON.parse(window.localStorage.getItem(HINT_KEY) ?? "{}") as Record<string, Hint>;
        all[bytesToHex(credentialId)] = hint;
        window.localStorage.setItem(HINT_KEY, JSON.stringify(all));
    } catch {
        // Only a convenience.
    }
};
