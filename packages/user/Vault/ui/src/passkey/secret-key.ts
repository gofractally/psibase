// A SECRET KEY TYPED IN PLACE OF A PASSKEY (the vault's passkey page, behind "Other options").
//
// A person's keys on one network all come from 64 secret bytes, the network's ROOT (account-keys.ts: what a
// passkey's answer is made into, for each network). Here a person, or a script that tests the network, gives those
// 64 bytes directly, as 128 hex characters, and everything below the root is made exactly as it is from a passkey:
// the same owner, active and guest keys, the same vault. Nothing changes for someone who uses a passkey: this is
// not on their way.
//
// WHICH 64 BYTES: THE ROOT OF THIS NETWORK ITSELF (account-keys.ts `rootFromSecretKey`): not hashed, not shortened,
// and no network's id put to it. So the root a passkey has here, written out (`exportedSecretKey`) and typed here,
// is that passkey's accounts on this network, with no passkey; and so is the password of a passkey that works with
// one (fallback.ts), typed here with no passkey. A SECRET KEY IS OF ONE NETWORK: a passkey's root is another on
// every network, so the key shown on one opens nothing of that person's on another, and a key that leaks leaks one
// network. (The same 64 bytes typed on another network are a root there too, of accounts nobody has made.)
//
// WHAT A PASSKEY SAYS BESIDES ITS SECRET, and what stands in for it here:
//   - its id (`credentialId`), by which this browser's vault names the wrapper it made and the sign-in page
//     remembers which passkey opened an account: `standInId`, a labelled one-way hash of the secret. The same
//     secret gives the same id on every device; the id says nothing of the secret.
//   - its user id, the label a passkey is made with (`name@chain`, labels.ts): where a key is typed for an account
//     that is being made, the label a passkey made for it would have had; where one is typed to sign in, none (an
//     authenticator reports it; a typed key says nothing of whose it is, and the test of whose it is was always the
//     key it makes for the account on the chain: whose.ts).
//   - its notes (the accounts it was used with, kept inside the authenticator): there is no authenticator to keep
//     them. None are read and none are written, so the sign-in page keeps the account list where it keeps it for a
//     passkey that cannot carry notes: sealed, with the node, under a locator and a key made from the root.
//
// NOTHING OF THE SECRET IS STORED. The bytes are wiped when the root is made of them (passkey.ts `unlockWith`), the
// field is emptied as it is read, and what is kept between pages is what is kept for a passkey (held.ts).
//
// ONLY ON THE VAULT'S OWN PAGE, the one place a passkey is presented: the field is made by script, here, and is not
// made where this code runs in a frame (`secretKeyForm`).
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex, concatBytes, utf8ToBytes } from "@noble/hashes/utils";

import type { Place } from "../place";
import { quietField } from "./common-lib";
import type { PrfResult } from "./passkey";

/** What the screen says. Plain words: nothing of how keys are made. */
export const WORDS = {
    link: "Other options",
    title: "Use a secret key instead",
    lede: (host: string) => `This key is the account: anyone who has it can use the account. Only ${host} ever asks for it. If any other site asks, do not give it.`,
    label: "Secret key",
    go: "Continue",
    back: "Use a passkey instead",
    /** An example of what is typed, never a description (a password manager reads descriptions). */
    example: "4be1 09c7 a2d3 …",
} as const;

/**
 * THE KEY SCREEN'S TITLE AND ITS WAY BACK TO A PASSKEY, on the vault's passkey page. `askedFirst`: the key is what
 * this visit asks for first (the sender said so, or the record of the account's vault says the key opens it:
 * way-asked.ts), so nothing was asked for in its stead and nothing is said to be "instead". Otherwise the person
 * chose the key from a screen that waited for a passkey, and the words are the ones that screen's link leads to.
 */
export const keyScreenWords = (askedFirst: boolean): { title: string; back: string } =>
    askedFirst ? { title: "Use your secret key", back: "Use a passkey" } : { title: WORDS.title, back: WORDS.back };

/** A secret key is 64 bytes: 128 hex characters. */
export const SECRET_KEY_BYTES = 64;
const HEX_LENGTH = 2 * SECRET_KEY_BYTES;

/**
 * What was typed or pasted, as a key is written: small letters and digits of hex, nothing else. Spaces, line ends,
 * a leading `0x` and anything that is no hex digit are not taken; capitals become small. The person is never asked
 * to put it right.
 */
export const asTyped = (text: string): string =>
    text
        .replace(/^\s*0x/i, "")
        .toLowerCase()
        .replace(/[^0-9a-f]/g, "");

/** The 64 bytes of what the field holds, if it holds exactly a key; nothing otherwise. The caller wipes them. */
export const secretKeyOf = (text: string): Uint8Array | undefined => {
    const hex = asTyped(text);
    if (hex.length !== HEX_LENGTH) return undefined;
    return Uint8Array.from(hex.match(/../g)!, (pair) => parseInt(pair, 16));
};

/**
 * THIS NETWORK'S ROOT AS A SECRET KEY IS WRITTEN: 128 small hex characters, the text `secretKeyOf` reads back to the
 * same 64 bytes. `root`: what was unlocked (passkey.ts `Unlocked.root`), never a passkey's W. What "show my secret
 * key" shows, and what a passkey's password is (fallback.ts).
 */
export const exportedSecretKey = (root: Uint8Array): string => {
    if (!(root instanceof Uint8Array) || root.length !== SECRET_KEY_BYTES) throw new Error("a secret key is 64 bytes");
    return bytesToHex(root);
};

const ID_LABEL = utf8ToBytes("psibase/vault/secret-key/stand-in-id/v1\n");

/** What stands in for a passkey's id: one-way, labelled, the same wherever the same key is typed. */
export const standInId = (secret: Uint8Array): Uint8Array => {
    if (!(secret instanceof Uint8Array) || secret.length !== SECRET_KEY_BYTES) throw new Error("a secret key is 64 bytes");
    return sha256(concatBytes(ID_LABEL, secret));
};

/**
 * The typed key as what a passkey's use gives (passkey.ts `PrfResult`), for `unlockWith`, which wipes `secret`:
 * the 64 bytes, said to be the root. `userId`: the label a passkey made for the account would carry, where an
 * account is being made.
 */
export const inPlaceOfPasskey = (secret: Uint8Array, userId?: Uint8Array): PrfResult => ({
    credentialId: standInId(secret),
    secret,
    secretIs: "root",
    userId,
});

/** What `secretKeyForm` needs of a page. */
export type Maker = { createElement(tag: string): HTMLElement };

/**
 * THE FORM: one field and one primary button, and under them the way back to the passkey. Made here by script and
 * NOT MADE IN A FRAME (`place.own`: this code's page is the top-level page, the vault's own): nothing is created,
 * and nothing is returned.
 *
 * The field is a quiet one (common-lib quiet-field.ts): no `name`, an example for a placeholder, no completion,
 * and plain text, not `type="password"`: a password field is what makes a browser offer to save what was typed
 * and lay its list of saved passwords over it, and this key must be in no such list.
 *
 * The button is enabled only while the field holds exactly a key. `onKey` is given the 64 bytes, once, and the
 * field is emptied as they are read.
 *
 * `backWords`: what the way back says, where it is not the words of a key chosen after a passkey was asked for: the
 * key asked for first (`keyScreenWords`), or a page that does something else on it than ask for a passkey (the
 * terminal sign-in page goes back to its first screen: cli-login/page.ts).
 */
export const secretKeyForm = (place: Pick<Place, "own">, page: Maker, onKey: (secret: Uint8Array) => void, onBack: () => void, backWords: string = WORDS.back): HTMLFormElement | undefined => {
    if (!place.own) return undefined;
    const form = page.createElement("form") as HTMLFormElement;
    form.noValidate = true;
    form.setAttribute("autocomplete", "off");
    const label = page.createElement("label") as HTMLLabelElement;
    label.textContent = WORDS.label;
    label.htmlFor = "sk-field";
    const field = quietField(page.createElement("input") as HTMLInputElement, { example: WORDS.example, id: "sk-field" });
    field.setAttribute("inputmode", "text");
    const go = page.createElement("button") as HTMLButtonElement;
    go.type = "submit";
    go.id = "sk-go";
    go.className = "primary";
    go.textContent = WORDS.go;
    go.disabled = true;
    const back = page.createElement("button") as HTMLButtonElement;
    back.type = "button";
    back.id = "sk-back";
    back.textContent = backWords;
    let given = false;
    field.addEventListener("input", () => {
        const typed = asTyped(field.value);
        if (typed !== field.value) field.value = typed;
        go.disabled = given || typed.length !== HEX_LENGTH;
    });
    form.addEventListener("submit", (event) => {
        event.preventDefault();
        if (given) return;
        const secret = secretKeyOf(field.value);
        if (!secret) return;
        given = true;
        field.value = "";
        go.disabled = true;
        onKey(secret);
    });
    back.addEventListener("click", () => {
        if (given) return;
        field.value = "";
        onBack();
    });
    form.append(label, field, go, back);
    return form;
};

/** What the page does for `passkeyOrKey`. */
export interface Ways {
    /** Asks for the passkey, as the page always did; `ask`: from a button first. `signal` ends the request. */
    passkey(signal: AbortSignal, ask: boolean): Promise<PrfResult>;
    /** Draws the link; `onPress` is the visitor's press of it, once. Draws nothing where it may not be. */
    offer(onPress: () => void): void;
    /** Takes the link away: the passkey was used. */
    withdraw(): void;
    /** The screen that asks for the key: its 64 bytes, or nothing where the visitor goes back to the passkey. */
    key(): Promise<Uint8Array | undefined>;
    /** Whoever sent the visitor says they chose the key there: it is asked for at once, and no passkey is. */
    keyFirst: boolean;
    /** The passkey is asked for from a button (the page's own rule for this visit). */
    askFirst: boolean;
    /** The label a passkey made here would carry (`inPlaceOfPasskey`). */
    userId?: Uint8Array;
}

/**
 * A PASSKEY, OR THE KEY TYPED IN ITS PLACE: which of the two the visitor gave, and what it gave.
 *
 * A visitor who never presses the link is asked for their passkey at once and exactly as before: one request,
 * its answer or its refusal handed on untouched. A press of the link while the request waits ENDS the request;
 * whatever it gives after that is wiped and not used, and its refusal is nobody's. From the key's screen the
 * visitor may go back, and the passkey is then asked for from a button.
 */
export const passkeyOrKey = (ways: Ways): Promise<{ by: "passkey" | "key"; prf: PrfResult }> =>
    new Promise((resolve, reject) => {
        const byKey = () =>
            ways.key().then((secret) => {
                if (!secret) return byPasskey(true);
                resolve({ by: "key", prf: inPlaceOfPasskey(secret, ways.userId) });
            }, reject);
        const byPasskey = (ask: boolean) => {
            const stop = new AbortController();
            let left = false;
            ways.passkey(stop.signal, ask).then(
                (prf) => {
                    if (left) return void prf.secret.fill(0);
                    ways.withdraw();
                    resolve({ by: "passkey", prf });
                },
                (e) => {
                    if (!left) reject(e);
                },
            );
            ways.offer(() => {
                if (left) return;
                left = true;
                stop.abort();
                void byKey();
            });
        };
        if (ways.keyFirst) void byKey();
        else byPasskey(ways.askFirst);
    });
