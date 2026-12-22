// Passkeys that cannot produce a secret (no PRF extension).
//
// Some passkey providers sign but will not derive a secret: Chrome on Linux,
// and Chrome on macOS when Google's password manager holds the passkey. For
// those the page makes a PASSWORD: 32 random bytes, written as a secret key
// is written (52 characters that start with K or L; secret-key.ts), which
// the visitor's password manager saves and fills through an ordinary
// user-name-and-password form. The browser's own credential interfaces are
// not used: they reach only the browser's manager and collide with others.
//
//   seed = the 32 bytes the password holds
//
// (account-keys.ts: this network's seed, what everything of the person here
// is made of). Nothing of the passkey is in it, and no network's id is put
// to it: the password is made on one network and is of that network. The
// passkey gives what it always gives besides a secret: that its holder is
// present, its id, and its notes. So the password typed as a secret key
// under "Other options", with no passkey at all, is the same account.
import { asSeed } from "./account-keys";
import { rememberPassword } from "./hints";
import { SECRET_KEY_BYTES, asTyped, exportedSecretKey, secretKeyOf, typedSoFar } from "./secret-key";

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

/**
 * A new password: 32 bytes of the browser's random source, as a seed (account-keys.ts `asSeed`: themselves, but for
 * the 1 in 2^128 that are no key number and could not be written).
 */
export const newPassword = (): Uint8Array => {
    const drawn = crypto.getRandomValues(new Uint8Array(SECRET_KEY_BYTES));
    try {
        return asSeed(drawn);
    } finally {
        drawn.fill(0);
    }
};

/**
 * WHY A PASSWORD SCREEN'S BUTTON IS OFF, IN WORDS, beside it. Nothing for an empty field, and nothing for a
 * password. While it is not whole, how many characters there are of how many. Anything else is a slip (a wrong
 * entry filled in, a character changed in a copy): what it is, and where the right one is. `madeFor`: whose
 * password is asked for; `entry`: what its entry in a password manager is under.
 */
export const whyNotPassword = (text: string, madeFor: string, entry: string): string => {
    const so = typedSoFar(text);
    if (so.key || so.why === "empty") return "";
    if (so.why === "too-short") return so.words;
    const where = `Check the entry for ${entry} in your password manager.`;
    return so.why === "check" ? `${so.words} ${where}` : `That is not the password this site made for ${madeFor}. ${where}`;
};

/** A password screen's own elements: its form, the password's field, its one button, and the line beside the button. */
export interface PasswordFormParts {
    form: HTMLFormElement;
    field: HTMLInputElement;
    go: HTMLElement;
    why: HTMLElement;
}

/**
 * A PASSWORD SCREEN'S FORM (the passkey page's and the terminal sign-in page's): THE BUTTON IS OFF, WITH THE REASON
 * BESIDE IT (`words`), WHILE THE FIELD DOES NOT HOLD A PASSWORD. Nothing is refused after a press. What is typed or
 * filled in is put right as a key is written (secret-key.ts `asTyped`). `onPassword` is given the text once.
 *
 * The field is one a password manager fills, and the page hears of that as a typed character is heard of
 * (`input`, `change`). The button is off for a person (`aria-disabled`, drawn as a disabled one) and is still a
 * button that can be pressed: A PRESS READS THE FIELD AGAIN, so a manager that fills a field and tells the page
 * nothing leaves nobody with a filled field and a button that does nothing. A press with no password in the field
 * changes nothing: why is already beside the button.
 */
export const passwordForm = (parts: PasswordFormParts, words: (text: string) => string, onPassword: (text: string) => void): void => {
    const { form, field, go, why } = parts;
    let given = false;
    const look = (): boolean => {
        const typed = asTyped(field.value);
        if (typed !== field.value) field.value = typed;
        const so = typedSoFar(typed);
        const reason = so.key ? "" : words(typed);
        why.textContent = reason;
        why.className = !so.key && so.why !== "too-short" ? "small notice" : "small";
        why.hidden = !reason;
        go.setAttribute("aria-disabled", so.key && !given ? "false" : "true");
        return so.key;
    };
    field.oninput = () => void look();
    field.onchange = () => void look();
    form.onsubmit = (event) => {
        event.preventDefault();
        if (given) return;
        if (!look()) return field.focus();
        given = true;
        go.setAttribute("aria-disabled", "true");
        onPassword(field.value);
    };
    look();
};

/**
 * This network's seed for a passkey without PRF: makes a password for a new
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
