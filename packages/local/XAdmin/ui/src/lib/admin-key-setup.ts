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
import { newKeyText, withKey } from "./admin-key.ts";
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

/**
 * The box that asks for the key at a change to the vault was closed: the
 * same kind of error as a passkey prompt that was closed (`wasCancelled`),
 * so that a page says of both that nothing was changed.
 */
export const keyNotGiven = (): Error =>
    Object.assign(new Error("The secret key was not given: nothing was changed."), {
        name: "AbortError",
    });
