// THE GUEST LOGIN THE VAULT'S PAGE LEAVES FOR THE SUPERVISOR WHEN AN ACCOUNT IS MADE (page.ts `signUp` writes it;
// transit.ts `putOwnLogin` leaves it with the node; the vault's frame under the supervisor's arriving frame takes it,
// once: keystore.ts `ks/arrived`).
//
// ONE TEXT OF SIX WORDS, joined by dots:
//
//   <account>.<guest key, hex DER>.<when it ends, seconds>.<signature, hex r || s>.<id>.<kind>
//
// `id`: what opened the account here, as the supervisor's record of the account names it: a passkey's id, or what
// stands in for one where the account's secret key was typed in a passkey's place (secret-key.ts `standInId`).
// `kind` SAYS WHICH OF THE TWO THE ID BESIDE IT IS, "passkey" or "key", AND NOTHING ELSE. An id alone does not say
// what kind of id it is: the supervisor's pages took a stand-in for a passkey's id and asked the device for a passkey
// that no device has (gofractally/psibase#3310). Nothing made of the key travels here that did not travel before.
//
// A TEXT OF ANY OTHER SHAPE IS REFUSED WHOLE (`readOwnLogin` answers nothing of it): not exactly six words, a kind that
// is neither of the two, a word that is not of its form, another account's. Five words are never read as "a
// passkey's". The arriving frame is then answered the account and its sign-in for the app and no guest login, as
// where none was left: the app is entered, and the supervisor's record lists the account with no id and no kind.

/** Which of the two opened the account: a passkey, or the account's secret key typed in its place. */
export type OpenedBy = "passkey" | "key";

/** What the vault's page signed and knows when the account exists. None of it is secret. */
export interface OwnLogin {
    account: string;
    /** The guest key's public key, hex DER. */
    key: string;
    /** When the login ends, seconds since 1970. */
    exp: number;
    /** The guest key's signature, hex r || s. */
    sig: string;
    /** Base64url id of what opened the account. */
    credentialId: string;
}

/** What `ks/arrived` adds to its answer from the text: the guest login as the node takes it, the id, and its kind. */
export interface OwnLoginSaid {
    guest: { key: string; exp: number; sig: string };
    credentialId: string;
    /** The id stands in for a passkey's: the account's secret key was typed. */
    byKey: boolean;
}

const FORMS = [/^[0-9a-f]{40,400}$/, /^\d{9,12}$/, /^[0-9a-f]{128}$/, /^[A-Za-z0-9_-]{1,200}$/, /^(passkey|key)$/] as const;

/** The text the vault's page leaves. `by`: what the visitor gave on that page (secret-key.ts `passkeyOrKey`). */
export const ownLoginText = (login: OwnLogin, by: OpenedBy): string => [login.account, login.key, login.exp, login.sig, login.credentialId, by].join(".");

/** What the text says, where it is `account`'s and of the one shape; nothing otherwise. */
export const readOwnLogin = (text: string | undefined, account: string): OwnLoginSaid | undefined => {
    const [whose, ...words] = (text ?? "").split(".");
    if (whose !== account || words.length !== FORMS.length || !FORMS.every((form, at) => form.test(words[at]))) return undefined;
    const [key, exp, sig, credentialId, kind] = words;
    return { guest: { key, exp: Number(exp), sig }, credentialId, byKey: kind === "key" };
};
