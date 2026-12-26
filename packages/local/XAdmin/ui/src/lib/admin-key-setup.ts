// THE STEPS OF THE SECRET KEY'S SCREENS (gofractally/psibase#3019;
// src/admin-login/key-screens.tsx draws them): what each button asks of
// the node, and in which order. They are here, and not in the screens, so
// that they can be run by themselves (test/admin-key-screens.test.mjs).
//
//   "Continue", a new key     the node is asked whether the one-time
//                             password is right (it is not spent), and only
//                             then is a key made and shown;
//   "Finish set-up"           refused until the person has said they kept
//                             the key; then the key and the password go to
//                             the node, which spends the password;
//   "Continue", my own key    the text is read first: a text that is no
//                             key is refused here and the node is asked
//                             nothing; a key goes with the password;
//   "Sign in"                 the same: read first, then sent.
//
// A key's bytes exist from the moment its text is read until the node has
// answered, and are wiped then (`withKey`). Nothing is kept here: this
// file has no variable at module level.
//
// A TYPED KEY DOES NOT STAY IN ITS FIELD. The screens hand the field itself
// to the steps named `…Typed`, which take the text out of it
// (`takeKeyText`): the field is empty before the node is asked anything,
// and so whatever comes of it. A sign-in that keeps its screen up (a key
// that is not the admin's, a vault that does not unlock, a node that does
// not answer) leaves no key in the document; neither does a text that is
// no key, which may be the key but for one character.
import { newKeyText, readKey, withKey } from "./admin-key.ts";
import type { KeyRoute, VaultOutcome } from "./admin-login.ts";

export const KEEP_FIRST =
    "Tick the box to say you have kept the key: this page cannot show it again.";

/**
 * "Continue" with "Make a new secret key for me": the text of a new key,
 * for the screen that shows it once. The node is asked first whether the
 * one-time password is right, so that a wrong one is said where it was
 * typed and no key is shown for it; the password is not spent by this.
 */
export const makeAdminKey = async (
    node: Pick<KeyRoute, "keyPassword">,
    password: string,
): Promise<string> => {
    await node.keyPassword(password);
    return newKeyText();
};

/**
 * "Finish set-up": the key that was shown becomes the node's admin, and
 * the one-time password is spent. `kept`: the box "I have kept this key"
 * is ticked; anything but `true` is refused here and the node is asked
 * nothing.
 */
export const finishMadeKey = async (
    node: Pick<KeyRoute, "enrollKey">,
    password: string,
    text: string,
    kept: boolean,
): Promise<VaultOutcome | undefined> => {
    if (kept !== true) throw new Error(KEEP_FIRST);
    return withKey(text, (key) => node.enrollKey(password, key));
};

/** "Continue" with "Use a secret key I already have": a well-formed key and the password, in one request; anything else is refused before it. */
export const setUpOwnKey = (
    node: Pick<KeyRoute, "enrollKey">,
    password: string,
    text: unknown,
): Promise<VaultOutcome | undefined> =>
    withKey(text, (key) => node.enrollKey(password, key));

/** "Sign in" on a node whose admin is a key. */
export const signInByKey = (
    node: Pick<KeyRoute, "signInKey">,
    text: unknown,
): Promise<VaultOutcome | undefined> => withKey(text, (key) => node.signInKey(key));

/** All these steps need of a field a key is typed or pasted into: what it holds. */
export interface KeyField {
    value: string;
}

export const NO_KEY_TYPED = "Paste or type the secret key first.";

/**
 * The text of a key's field, TAKEN OUT OF IT: the field is emptied as it is
 * read, on every path. Nothing typed (or no field): said so, and nothing
 * is asked of anybody.
 */
export const takeKeyText = (field: KeyField | null | undefined): string => {
    const text = field?.value ?? "";
    if (field) field.value = "";
    if (!text.trim()) throw new Error(NO_KEY_TYPED);
    return text;
};

/** "Continue" with "Use a secret key I already have", from the key's field, which is empty from here on. */
export const setUpOwnKeyTyped = async (
    node: Pick<KeyRoute, "enrollKey">,
    password: string,
    field: KeyField | null | undefined,
): Promise<VaultOutcome | undefined> => setUpOwnKey(node, password, takeKeyText(field));

/** "Sign in", from the key's field, which is empty from here on. */
export const signInByKeyTyped = async (
    node: Pick<KeyRoute, "signInKey">,
    field: KeyField | null | undefined,
): Promise<VaultOutcome | undefined> => signInByKey(node, takeKeyText(field));

/**
 * "Confirm" in the box that asks for the key at a change to the vault: the
 * key's 32 bytes, for whoever asked (who wipes them), from the box's
 * field, which is empty from here on.
 */
export const confirmKeyTyped = async (
    field: KeyField | null | undefined,
): Promise<Uint8Array> => readKey(takeKeyText(field));

/**
 * The box that asks for the key at a change to the vault was closed: the
 * same kind of error as a passkey prompt that was closed (`wasCancelled`),
 * so that a page says of both that nothing was changed.
 */
export const keyNotGiven = (): Error =>
    Object.assign(new Error("The secret key was not given: nothing was changed."), {
        name: "AbortError",
    });
