// HOW A PAGE PROVES A CHANGE TO THE NODE'S VAULT ON THIS NODE
// (gofractally/psibase#3019). An admin whose way in is a passkey touches it;
// one whose way in is a secret key is asked for the key, in the box
// "Secret key to confirm" (src/admin-login/key-screens.tsx), at EVERY
// change: nothing of an earlier answer is kept. Which it is, is the node's
// word (`keyAdmin` in its state). A page that changes the vault takes its
// touch and its two sentences about it from here
// (src/admin-login/use-vault-touch.ts), and is otherwise the same for both.
import type { Passkeys } from "./admin-login.ts";
import type { AskKey } from "./vault-admin.ts";

/** What `vaultAdmin().change` is given beside `development` and `value`: the key's asker, or the browser's passkeys. */
export type VaultProof = { key: AskKey } | { passkeys: Passkeys };

/** What one touch gives: the nonce of the node's challenge and the box to it. */
export interface Touched {
    nonce: string;
    box: string;
}

export const TOUCH_WORDS = Object.freeze({
    passkey: Object.freeze({
        before: "You will be asked to touch your passkey.",
        notGiven: "The passkey was not touched: nothing was changed.",
    }),
    key: Object.freeze({
        before: "You will be asked for your secret key.",
        notGiven: "The secret key was not given: nothing was changed.",
    }),
});

/** The proof and the words for a node whose admin is a key (`byKey`) or a passkey. */
export const vaultTouchFor = (byKey: boolean, askKey: AskKey, passkeys: Passkeys) => ({
    byKey,
    how: (byKey ? { key: askKey } : { passkeys }) as VaultProof,
    /** One touch by itself, for what sends it on its own: `vault` is `vaultAdmin()`. */
    touch: (vault: {
        touch(passkeys: Passkeys): Promise<Touched>;
        touchByKey(askKey: AskKey): Promise<Touched>;
    }): Promise<Touched> => (byKey ? vault.touchByKey(askKey) : vault.touch(passkeys)),
    words: byKey ? TOUCH_WORDS.key : TOUCH_WORDS.passkey,
});

export type VaultTouch = ReturnType<typeof vaultTouchFor>;
