// What a passkey prompt unlocked, kept across the provider check.
//
// A new account is created a page later than the passkey was made; the
// provider check in between is a round trip to another site, and the
// page's memory does not survive it. What the passkey unlocked is kept
// meanwhile ON THE VAULT'S ORIGIN, under a key the browser will not export
// and for at most ten minutes (Vault passkey/held.ts: the stated exception
// of gofractally/psibase#2275, section 4, and where it now lives). This
// page keeps only the handle it is asked for by, for this tab.
//
// It is used for one thing: creating the account the visitor asked for.
// Every other owner action still takes a passkey prompt.
import { type Unlocked, releaseHandle, unlockedByHandle } from "./passkey";

const KEY = "psibase.sign-in.held.v1";

interface Kept {
    handle: string;
    credentialId: string;
}

const read = (): Kept | undefined => {
    try {
        const kept = JSON.parse(window.sessionStorage.getItem(KEY) ?? "null") as Kept | null;
        return kept && typeof kept.handle === "string" ? kept : undefined;
    } catch {
        return undefined;
    }
};

/** Removes anything kept. */
export const dropHeld = async (): Promise<void> => {
    const kept = read();
    window.sessionStorage.removeItem(KEY);
    if (kept) await releaseHandle(kept.handle);
};

/** Keeps what `unlocked` holds until the account step asks for it. */
export const holdRoot = async (unlocked: Unlocked): Promise<void> => {
    const before = read();
    if (before && before.handle !== unlocked.handle) await releaseHandle(before.handle);
    unlocked.kept = true;
    window.sessionStorage.setItem(
        KEY,
        JSON.stringify({ handle: unlocked.handle, credentialId: unlocked.credentialId } satisfies Kept),
    );
};

/**
 * What was kept for this passkey, once: this page forgets it before it is
 * returned, and the vault forgets it when the caller wipes it. Nothing if
 * there is none, it is too old, or it belongs to another passkey.
 */
export const takeHeldRoot = async (credentialId: string): Promise<Unlocked | undefined> => {
    const kept = read();
    window.sessionStorage.removeItem(KEY);
    if (!kept) return undefined;
    if (kept.credentialId !== credentialId) {
        await releaseHandle(kept.handle);
        return undefined;
    }
    return unlockedByHandle(kept.handle);
};

/**
 * The handle of what is held, without taking it: for the vault's own page
 * on the way into an app, which reads the same thing from its own storage
 * (main.ts `submitSession`). A handle means nothing outside the vault.
 */
export const heldHandle = (): string | undefined => read()?.handle;
