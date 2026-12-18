// Passkeys that cannot produce a secret (no PRF extension).
//
// Some passkey providers sign but will not derive a secret: Chrome on Linux,
// and Chrome on macOS when Google's password manager holds the passkey. For
// those the page makes a PASSWORD: 64 random bytes, written as a secret key
// is written (128 hex characters; secret-key.ts), which the visitor's
// password manager saves and fills through an ordinary
// user-name-and-password form. The browser's own credential interfaces are
// not used: they reach only the browser's manager and collide with others.
//
//   root = the 64 bytes of the password, as they are
//
// (account-keys.ts: this network's root, what everything of the person here
// is made of). Nothing of the passkey is in it, and no network's id is put
// to it: the password is made on one network and is of that network. The
// passkey gives what it always gives besides a secret: that its holder is
// present, its id, and its notes. So the password typed as a secret key
// under "Other options", with no passkey at all, is the same account.
import { rememberPassword } from "./hints";
import { SECRET_KEY_BYTES, exportedSecretKey, secretKeyOf } from "./secret-key";

/** What a passkey without PRF gave the page. */
export interface NoPrfEvidence {
    credentialId: Uint8Array;
    /** Set when the passkey was just made: the name its password is saved under. */
    made?: { label: string };
}

/** The screens this needs; the page supplies them. */
export interface FallbackUi {
    /** Shows a new password and resolves once the holder has kept it. */
    keep: (key: { password: string; account: string }) => Promise<void>;
    /** Asks for the password; resolves with what was typed or filled in. */
    ask: () => Promise<string>;
}

/** Thrown where what was given for a passkey's password is not one. */
export class NotThePassword extends Error {
    constructor() {
        super("That is not the password this site made for this passkey.");
    }
}

/** A new password: 64 bytes of the browser's random source. */
export const newPassword = (): Uint8Array => crypto.getRandomValues(new Uint8Array(SECRET_KEY_BYTES));

/** Whether `text` is written as a passkey's password is (what a secret key is: secret-key.ts `secretKeyOf`). */
export const looksLikePassword = (text: string): boolean => {
    const bytes = secretKeyOf(text);
    bytes?.fill(0);
    return !!bytes;
};

/**
 * This network's root for a passkey without PRF: makes a password for a new
 * passkey and has it saved, or asks for the saved one of an existing passkey.
 */
export const secretWithoutPrf = async (ev: NoPrfEvidence, ui: FallbackUi): Promise<Uint8Array> => {
    if (ev.made) {
        const secret = newPassword();
        await ui.keep({ password: exportedSecretKey(secret), account: ev.made.label });
        rememberPassword(ev.credentialId);
        return secret;
    }
    const secret = secretKeyOf(await ui.ask());
    if (!secret) throw new NotThePassword();
    rememberPassword(ev.credentialId);
    return secret;
};
