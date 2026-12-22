// A TEXT FIELD THAT TAKES AN ACCOUNT'S NAME AND IS NOBODY'S SIGN-IN (who to send to, who to invite, the name a new
// account is to have): what it says to a browser and to a password manager.
//
// A manager decides by guessing. A text field whose `id`, `name`, placeholder or label says "name", "user",
// "account", "login" or "email" is taken for a sign-in's first field, and the manager lays its list of saved
// accounts over it (Safari's iCloud Passwords: over the Wallet's "To", over an invitation's new name, over Forum's
// "Invite"). `autocomplete="off"` alone is not obeyed. So a field made here:
//
//   - has no `name`, and an `id` only if the caller gives one that has none of those words;
//   - has a placeholder that is AN EXAMPLE of what is typed ("alice"), never a description ("account name");
//   - has `autocomplete="off"`, no correction, no capitals, no spelling, and the opt-outs the common managers
//     honour;
//   - is refused, as it is made, if a word a manager reads is among its words (`WORDS_A_MANAGER_READS`).
//
// What a person needs to be told at length (the rule a name follows, what is wrong with it) is a line ABOVE the
// field: a list a browser draws under a field then covers nothing the person has to read or press.
//
// A list already drawn stays drawn over the next view if its field is still focused or still in the page:
// `leaveField()` is called as a view changes.
//
// This file imports nothing: a plain page and a React page both carry it from its source.

/**
 * The words that make a password manager take a field for a sign-in's. "Log in" and "sign in" however they are
 * written: joined, with a hyphen, or as two words with a space between them.
 */
export const WORDS_A_MANAGER_READS = /user|name|account|log[\s-]?in|sign[\s-]?in|e-?mail|password|passkey/i;

/** What such a field says, as attributes of the element (a plain page sets them; `quietProps` gives React's names). */
export const QUIET_ATTRIBUTES = {
    autocomplete: "off",
    autocorrect: "off",
    autocapitalize: "none",
    spellcheck: "false",
    "data-1p-ignore": "true",
    "data-lpignore": "true",
    "data-bwignore": "true",
    "data-form-type": "other",
} as const;

/** The words of a field that a manager reads. */
export type FieldWords = {
    /** An example of what is typed: "alice". */
    example: string;
    /** What a screen reader says the field is for, where no visible label names it. */
    label?: string;
    /** The field's id, where a label points at it. */
    id?: string;
};

/** Refuses words a manager would read as a sign-in's. */
export const quietWords = (words: FieldWords): FieldWords => {
    for (const [what, word] of Object.entries(words))
        if (word && WORDS_A_MANAGER_READS.test(word)) throw new Error(`a field's ${what} would be read as a sign-in's by a password manager: "${word}"`);
    return words;
};

/** A plain page's field: every attribute set, `name` taken away. The field is returned. */
export const quietField = <T extends HTMLInputElement>(input: T, words: FieldWords): T => {
    quietWords(words);
    for (const [name, value] of Object.entries(QUIET_ATTRIBUTES)) input.setAttribute(name, value);
    input.removeAttribute("name");
    input.setAttribute("type", "text");
    input.setAttribute("placeholder", words.example);
    if (words.label) input.setAttribute("aria-label", words.label);
    else input.removeAttribute("aria-label");
    if (words.id) input.setAttribute("id", words.id);
    else input.removeAttribute("id");
    return input;
};

/** A React page's field: the same, as props (spread LAST on the element, so that nothing given before undoes them). */
export const quietProps = (words: FieldWords) => {
    quietWords(words);
    return {
        type: "text",
        name: undefined,
        id: words.id,
        placeholder: words.example,
        "aria-label": words.label,
        autoComplete: "off",
        autoCorrect: "off",
        autoCapitalize: "none",
        spellCheck: false,
        "data-1p-ignore": "true",
        "data-lpignore": "true",
        "data-bwignore": "true",
        "data-form-type": "other",
    } as const;
};

/** The two buttons Safari draws INSIDE a field it takes for a sign-in's or a contact's: not drawn in a quiet field. */
export const QUIET_FIELD_CSS =
    'input[data-form-type="other"]::-webkit-credentials-auto-fill-button, input[data-form-type="other"]::-webkit-contacts-auto-fill-button { visibility: hidden; display: none !important; pointer-events: none; position: absolute; right: 0; }';

/** What `leaveField` needs of a page. */
export type Leaving = { activeElement: unknown };

/**
 * A VIEW IS ABOUT TO CHANGE: the field the person was in is left (a browser takes its own list away with the focus).
 * Whether a field was left. The caller's view change then takes the field out of the page.
 */
export const leaveField = (page: Leaving = document): boolean => {
    const at = page.activeElement as { tagName?: string; isContentEditable?: boolean; blur?: () => void } | null;
    if (!at || typeof at.blur !== "function") return false;
    const tag = (at.tagName ?? "").toUpperCase();
    if (tag !== "INPUT" && tag !== "TEXTAREA" && tag !== "SELECT" && !at.isContentEditable) return false;
    at.blur();
    return true;
};
