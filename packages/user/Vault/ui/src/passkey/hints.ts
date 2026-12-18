// What this browser remembers about a passkey that gives no secret
// (fallback.ts): that it is one. Not secret. Kept in a module of its own so
// that asking costs nothing but this file.
import { bytesToHex } from "@noble/hashes/utils";

const HINT_KEY = "psibase.passkey-fallback.v1";

const all = (): Record<string, unknown> => {
    try {
        return JSON.parse(window.localStorage.getItem(HINT_KEY) ?? "{}") as Record<string, unknown>;
    } catch {
        return {};
    }
};

/** Whether this browser knows the passkey to be one that works with a password. */
export const worksWithPassword = (credentialId: Uint8Array) => !!all()[bytesToHex(credentialId)];

/** Remembers that the passkey works with a password. */
export const rememberPassword = (credentialId: Uint8Array) => {
    try {
        window.localStorage.setItem(HINT_KEY, JSON.stringify({ ...all(), [bytesToHex(credentialId)]: true }));
    } catch {
        // Only a convenience.
    }
};
