// A SECRET KEY TYPED IN PLACE OF A PASSKEY (the vault's passkey page, behind "Other options").
//
// A person's keys on one network all come from 32 secret bytes, the network's SEED (account-keys.ts: what a
// passkey's answer is made into, for each network). Here a person, or a script that tests the network, gives those
// 32 bytes directly, and everything below the seed is made exactly as it is from a passkey: the same root, the same
// owner, active and guest keys, the same vault. Nothing changes for someone who uses a passkey: this is not on their
// way.
//
// HOW A SECRET KEY IS WRITTEN: as Bitcoin's wallet import format (WIF), which is no more than 32 bytes that are a
// secp256k1 key number, a check of them, and as few printable characters as hold both: 52 characters that start
// with K or L. That is the one form written here (`exportedSecretKey`). It is read in that form and in the older
// one of 51 characters that start with 5 (`readSecretKey`); a key written for a test network is not taken. The
// codec is the platform's own (common-lib `wif.ts`).
//
// WHICH 32 BYTES: THE SEED OF THIS NETWORK ITSELF, with no network's id put to it. So the seed a passkey has here,
// written out and typed here, is that passkey's accounts on this network, with no passkey; and so is the password
// of a passkey that works with one (fallback.ts), typed here with no passkey. A SECRET KEY IS OF ONE NETWORK: a
// passkey's seed is another on every network, so the key shown on one opens nothing of that person's on another,
// and a key that leaks leaks one network. (The same key typed on another network is a seed there too, of accounts
// nobody has made.)
//
// WHAT A PASSKEY SAYS BESIDES ITS SECRET, and what stands in for it here:
//   - its id (`credentialId`), by which this browser's vault names the wrapper it made and the sign-in page
//     remembers which passkey opened an account: `standInId`, a labelled one-way hash of the seed. The same
//     key gives the same id on every device; the id says nothing of the key.
//   - its user id, the label a passkey is made with (`name@chain`, labels.ts): where a key is typed for an account
//     that is being made, the label a passkey made for it would have had; where one is typed to sign in, none (an
//     authenticator reports it; a typed key says nothing of whose it is, and the test of whose it is was always the
//     key it makes for the account on the chain: whose.ts).
//   - its notes (the accounts it was used with, kept inside the authenticator): there is no authenticator to keep
//     them. None are read and none are written, so the sign-in page keeps the account list where it keeps it for a
//     passkey that cannot carry notes: sealed, with the node, under a locator and a key made from the root.
//
// THE VAULT STORES NOTHING OF THE SECRET. The bytes are wiped when the root is made of them (passkey.ts
// `unlockWith`), the field is emptied once the form is out of view, and what is kept between pages is what is kept
// for a passkey (held.ts). WHO KEEPS THE KEY IS THE PERSON, AS A PASSWORD IS KEPT: it is typed into a password field
// with the account's name for its username, so that their password manager offers to fill it in and to save it.
//
// ONLY ON THE VAULT'S OWN PAGE, the one place a passkey is presented: the fields are made by script, here, and are
// not made where this code runs in a frame (`secretKeyForm`).
import { sha256 } from "@noble/hashes/sha256";
import { concatBytes, utf8ToBytes } from "@noble/hashes/utils";

import type { Place } from "../place";
import { WifError, wifDecode, wifEncode } from "./common-lib";
import type { PrfResult } from "./passkey";

/** What the screen says. Plain words: nothing of how keys are made. */
export const WORDS = {
    link: "Other options",
    title: "Use a secret key instead",
    lede: (host: string) => `This key is the account: anyone who has it can use the account. Only ${host} ever asks for it. If any other site asks, do not give it.`,
    /** The account's name, as every sign-in calls it: a password manager keeps the key under it. */
    name: "Username",
    label: "Secret key",
    show: "Show",
    hide: "Hide",
    go: "Continue",
    back: "Use a passkey instead",
    /** What a key looks like: the start of one. */
    example: "KwdMAjGmerYanjeui5SH…",
} as const;

/**
 * THE KEY SCREEN'S TITLE AND ITS WAY BACK TO A PASSKEY, on the vault's passkey page. `askedFirst`: the key is what
 * this visit asks for first (the sender said so, or the record of the account's vault says the key opens it:
 * way-asked.ts), so nothing was asked for in its stead and nothing is said to be "instead". Otherwise the person
 * chose the key from a screen that waited for a passkey, and the words are the ones that screen's link leads to.
 */
export const keyScreenWords = (askedFirst: boolean): { title: string; back: string } =>
    askedFirst ? { title: "Use your secret key", back: "Use a passkey" } : { title: WORDS.title, back: WORDS.back };

/**
 * WHY THE BUTTON IS OFF, IN WORDS, for each reason what is typed is not a secret key (`NotAKey`): what a person can
 * act on, and nothing of how a key is checked. `typed`: how many characters of a key are typed; `whole`: how many
 * a key has. Nothing for nothing typed: the label and the field's example say what goes there. A text that starts
 * as no key starts is no key, and is said so as any other text that is none.
 */
export const REASON: Record<NotAKey, (typed: number, whole: number) => string> = {
    empty: () => "",
    "test-network": () => "This key is for a test network. It cannot be used here.",
    start: () => "This is not a secret key.",
    "too-short": (typed, whole) => `Too short: ${typed} of ${whole} characters.`,
    "too-long": (typed, whole) => `Too long: ${typed} of ${whole} characters.`,
    check: () => "There is a typo in this key.",
    "not-a-key": () => "This is not a secret key.",
};

/** A secret key holds 32 bytes: a network's seed. */
export const SECRET_KEY_BYTES = 32;
/** How many characters a secret key is as it is written, and in the older form that starts with 5. */
const LENGTH = 52;
const OLDER_LENGTH = 51;

/**
 * What was typed or pasted, as a key is written: the characters of its alphabet (base58: digits and letters without
 * 0, O, I and l), nothing else. Spaces, line ends and anything else are not taken. Capitals and small letters are
 * different characters of a key, so neither is changed. The person is never asked to put it right.
 */
export const asTyped = (text: string): string => text.replace(/[^1-9A-HJ-NP-Za-km-z]/g, "");

/**
 * WHY WHAT IS TYPED IS NOT (YET) A SECRET KEY. The same names in the terminal's vault (`psibase_vault::derivation`)
 * and in the vectors both are held to.
 *   `empty`        nothing of a key is typed
 *   `test-network` it starts as a key written for a test network does (c, or 9 in the older form)
 *   `start`        it starts with a character no secret key starts with (a key starts with K or L; 5, the older form)
 *   `too-short`    fewer characters than a key has
 *   `too-long`     more
 *   `check`        a key's length, and its check does not match: a typo
 *   `not-a-key`    its check matches, and what it holds is no key (written by something else than a wallet)
 */
export type NotAKey = "empty" | "test-network" | "start" | "too-short" | "too-long" | "check" | "not-a-key";

/**
 * WHAT IS TYPED, READ: the seed it holds (32 bytes; the caller wipes them), or why it is not a secret key. The
 * reasons are found in the order of `NotAKey`, so while a key is being typed the answer is `too-short` until its
 * last character.
 */
export const readSecretKey = (text: string): { seed: Uint8Array } | { why: NotAKey } => {
    const typed = asTyped(text);
    if (typed.length === 0) return { why: "empty" };
    const first = typed[0];
    if (first === "c" || first === "9") return { why: "test-network" };
    if (first !== "K" && first !== "L" && first !== "5") return { why: "start" };
    const whole = first === "5" ? OLDER_LENGTH : LENGTH;
    if (typed.length < whole) return { why: "too-short" };
    if (typed.length > whole) return { why: "too-long" };
    try {
        return { seed: wifDecode(typed).secret };
    } catch (e) {
        return { why: e instanceof WifError && e.reason === "bad-checksum" ? "check" : "not-a-key" };
    }
};

/** The 32 bytes of what the field holds, if it holds exactly a key; nothing otherwise. The caller wipes them. */
export const secretKeyOf = (text: string): Uint8Array | undefined => {
    const read = readSecretKey(text);
    return "seed" in read ? read.seed : undefined;
};

/**
 * WHAT IS TYPED, AS THE FORM SHOWS IT: whether it is a key (the button is on), and if it is not, why (`why`, and
 * `words`: what is said beside the dead button; a count of characters where the key is not whole yet). Nothing of
 * the key is given.
 */
export const typedSoFar = (text: string): { key: true } | { key: false; why: NotAKey; words: string } => {
    const typed = asTyped(text);
    const read = readSecretKey(typed);
    if ("seed" in read) {
        read.seed.fill(0);
        return { key: true };
    }
    return { key: false, why: read.why, words: REASON[read.why](typed.length, typed[0] === "5" ? OLDER_LENGTH : LENGTH) };
};

/**
 * THIS NETWORK'S SEED AS A SECRET KEY IS WRITTEN: 52 characters that start with K or L, the text `secretKeyOf` reads
 * back to the same 32 bytes. `seed`: a network's seed (account-keys.ts), never a root and never W. What a passkey's
 * password is (fallback.ts), and what a person's secret key is shown as.
 */
export const exportedSecretKey = (seed: Uint8Array): string => {
    if (!(seed instanceof Uint8Array) || seed.length !== SECRET_KEY_BYTES) throw new Error("a secret key holds 32 bytes");
    return wifEncode(seed, true, "mainnet");
};

const ID_LABEL = utf8ToBytes("psibase/vault/secret-key/stand-in-id/v1\n");

/** What stands in for a passkey's id: one-way, labelled, the same wherever the same key is typed. */
export const standInId = (secret: Uint8Array): Uint8Array => {
    if (!(secret instanceof Uint8Array) || secret.length !== SECRET_KEY_BYTES) throw new Error("a secret key holds 32 bytes");
    return sha256(concatBytes(ID_LABEL, secret));
};

/**
 * The typed key as what a passkey's use gives (passkey.ts `PrfResult`), for `unlockWith`, which wipes `secret`:
 * the 32 bytes, said to be the seed. `userId`: the label a passkey made for the account would carry, where an
 * account is being made.
 */
export const inPlaceOfPasskey = (secret: Uint8Array, userId?: Uint8Array): PrfResult => ({
    credentialId: standInId(secret),
    secret,
    secretIs: "seed",
    userId,
});

/** A form's own elements: the form, the field a key is typed or filled into, its one button, and the line beside the button. */
export interface GatedParts {
    form: HTMLFormElement;
    field: HTMLInputElement;
    go: HTMLElement;
    why: HTMLElement;
}

/**
 * A FORM THAT TAKES A SECRET KEY, or a passkey's password, which is written as one (fallback.ts): THE BUTTON IS OFF,
 * WITH THE REASON BESIDE IT (`words`), WHILE THE FIELD DOES NOT HOLD A KEY. Nothing is refused after a press. What is
 * typed or filled in is put right as a key is written (`asTyped`): nobody is asked to take a space out. `onText` is
 * given the text once.
 *
 * The field is one a password manager fills, and the page hears of that as a typed character is heard of (`input`,
 * `change`). The button is off for a person (`aria-disabled`, drawn as a disabled one) and is still a button that
 * can be pressed: A PRESS READS THE FIELD AGAIN, so a manager that fills a field and tells the page nothing leaves
 * nobody with a filled field and a button that does nothing. A press with no key in the field changes nothing: why
 * is already beside the button.
 *
 * A key that is not whole yet is said quietly; what more typing cannot put right is said as a fault (`notice`).
 *
 * RETURN IN THE FIELD IS THE BUTTON'S PRESS: a browser submits a form from its field, and the form's submit is what
 * is set here. So the keyboard's own key says so (`enterkeyhint`): on a phone the keyboard can stand over the button,
 * and its key is then the way on.
 */
export const gatedForm = (parts: GatedParts, words: (text: string) => string, onText: (text: string) => void): void => {
    const { form, field, go, why } = parts;
    let given = false;
    field.setAttribute("enterkeyhint", "go");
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
        onText(field.value);
    };
    look();
};

/** What `secretKeyForm` needs of a page. */
export type Maker = { createElement(tag: string): HTMLElement };

/**
 * THE FORM: the account's name and its secret key AS A USERNAME AND A PASSWORD, one primary button, and under them
 * the way back to the passkey. Made here by script and NOT MADE IN A FRAME (`place.own`: this code's page is the
 * top-level page, the vault's own): nothing is created, and nothing is returned.
 *
 * A SECRET KEY IS KEPT AS A PASSWORD IS. The two fields are marked as every sign-in's are (`username`,
 * `current-password`), the pair a passkey's password has on its screen (passkey.html), so that a person's password
 * manager offers to fill the key in and to save it. The key is hidden as a password is, with "Show" beside it, and
 * is hidden again as it is sent. `account`: the name the key is typed for, where the page knows it, so that a
 * manager matches its entry and saves no key without a name.
 *
 * What a key looks like is the field's example. The button, and why it is off, beside it: `gatedForm`, with the
 * count of characters as they are typed, hidden or shown.
 *
 * THE BUTTON IS THE FIRST THING UNDER THE KEY'S FIELD WHENEVER IT CAN BE PRESSED, and with nothing typed: a phone's
 * keyboard leaves little room under a field. "Show" is in the field's own line, at its right end (`key-line`,
 * vault.css), and only the reason's line is ever between the field and the button, while the button is off for what
 * is typed. A keyboard walks them as the document has them: the name, the key, "Show", the button, the way back.
 * The keyboard's own key is the way on as well: in the key's field it is the button's press (`gatedForm`), and in the
 * name's field it says what return does there with no key typed, which is to put the caret in the key's field.
 *
 * `onKey` is given the 32 bytes, once. THE FIELD IS NOT EMPTIED HERE: the page empties it a little after the form
 * is out of view, for a manager that reads a form late (page.ts). Going back to the passkey empties it at once.
 *
 * `backWords`: what the way back says, where it is not the words of a key chosen after a passkey was asked for: the
 * key asked for first (`keyScreenWords`), or a page that does something else on it than ask for a passkey (the
 * terminal sign-in page goes back to its first screen: cli-login/page.ts).
 */
export const secretKeyForm = (
    place: Pick<Place, "own">,
    page: Maker,
    account: string,
    onKey: (secret: Uint8Array) => void,
    onBack: () => void,
    backWords: string = WORDS.back,
): HTMLFormElement | undefined => {
    if (!place.own) return undefined;
    const form = page.createElement("form") as HTMLFormElement;
    form.noValidate = true;
    form.setAttribute("autocomplete", "on");
    const nameLabel = page.createElement("label") as HTMLLabelElement;
    nameLabel.textContent = WORDS.name;
    nameLabel.htmlFor = "sk-name";
    const name = page.createElement("input") as HTMLInputElement;
    for (const [mark, value] of Object.entries({ id: "sk-name", name: "username", type: "text", autocomplete: "username", autocapitalize: "none", spellcheck: "false", enterkeyhint: "next" })) name.setAttribute(mark, value);
    name.value = account;
    const label = page.createElement("label") as HTMLLabelElement;
    label.textContent = WORDS.label;
    label.htmlFor = "sk-field";
    const field = page.createElement("input") as HTMLInputElement;
    for (const [mark, value] of Object.entries({
        id: "sk-field",
        name: "password",
        type: "password",
        autocomplete: "current-password",
        autocapitalize: "none",
        autocorrect: "off",
        spellcheck: "false",
        placeholder: WORDS.example,
        "aria-describedby": "sk-why",
    }))
        field.setAttribute(mark, value);
    const line = page.createElement("div");
    line.className = "key-line";
    const show = page.createElement("button") as HTMLButtonElement;
    show.type = "button";
    show.id = "sk-show";
    show.className = "link";
    show.textContent = WORDS.show;
    line.append(field, show);
    const why = page.createElement("p");
    why.id = "sk-why";
    why.setAttribute("role", "status");
    const go = page.createElement("button") as HTMLButtonElement;
    go.type = "submit";
    go.id = "sk-go";
    go.className = "primary";
    go.textContent = WORDS.go;
    const back = page.createElement("button") as HTMLButtonElement;
    back.type = "button";
    back.id = "sk-back";
    back.textContent = backWords;
    let given = false;
    const hide = (hidden: boolean) => {
        field.setAttribute("type", hidden ? "password" : "text");
        show.textContent = hidden ? WORDS.show : WORDS.hide;
    };
    show.addEventListener("click", () => hide(field.getAttribute("type") !== "password"));
    gatedForm(
        { form, field, go, why },
        (text) => {
            const so = typedSoFar(text);
            return so.key ? "" : so.words;
        },
        (text) => {
            const secret = secretKeyOf(text);
            if (!secret) return;
            given = true;
            hide(true);
            onKey(secret);
        },
    );
    back.addEventListener("click", () => {
        if (given) return;
        field.value = "";
        onBack();
    });
    form.append(nameLabel, name, label, line, why, go, back);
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
    /** The screen that asks for the key: its 32 bytes, or nothing where the visitor goes back to the passkey. */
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
