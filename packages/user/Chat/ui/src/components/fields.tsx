// EVERY FIELD CHAT HAS THAT TAKES TEXT IS MADE HERE, and nowhere else (fields.test.tsx reads the sources and
// fails on an `<input>` or a `<textarea>` anywhere else, but the hidden file inputs).
//
// WHY ONE PLACE. Chat lives beside the vault, whose passkeys a browser's password manager knows. A manager
// decides by guessing: a text field whose type, `name`, `id`, placeholder or label says "user", "name", "account",
// "login" or "email" is taken for a sign-in's first field, and the manager lays its list of accounts over it
// (Safari's iCloud Passwords did exactly that over the people search: the owner, 2026-12-12). `autocomplete="off"`
// alone is often not obeyed. So NOTHING HERE LOOKS LIKE A SIGN-IN:
//
//   - no field has a `name` or an `id`;
//   - no placeholder and no label a manager reads has one of those words (`WORDS_A_MANAGER_READS`: checked here
//     as the field is made, and by the tests); what a person needs to be told at length is a helper line BESIDE
//     the field, never in it;
//   - `autocomplete="off"`, and the opt-outs the common managers honour (`data-1p-ignore`, `data-lpignore`,
//     `data-bwignore`, `data-form-type="other"`);
//   - the people search is `type="search"`, which no manager fills, with `enterkeyhint="search"`;
//   - no field is inside a `<form>`: a manager reads a form as a whole, and a form with one text field and a
//     button is what a sign-in looks like.
//
// What a headless browser cannot show (Safari's own list) is not claimed by any test: the tests hold the
// attributes, which are the reasons a manager has.
import { type ComponentPropsWithoutRef, forwardRef } from "react";

/** The words that make a password manager take a field for a sign-in's. */
export const WORDS_A_MANAGER_READS = /user|name|account|login|log-in|sign-?in|e-?mail|password|passkey/i;

/** What every text field says to a browser and its managers: this is nobody's sign-in. */
export const QUIET = {
    autoComplete: "off",
    "data-1p-ignore": "true",
    "data-lpignore": "true",
    "data-bwignore": "true",
    "data-form-type": "other",
} as const;

/** The words a manager reads of a field: they are the caller's, and they are refused here if they would mislead one. */
const said = (kind: string, ...words: (string | undefined)[]) => {
    for (const word of words) if (word && WORDS_A_MANAGER_READS.test(word)) throw new Error(`a ${kind} field's words would be read as a sign-in's by a password manager: "${word}"`);
};

type Own = "type" | "name" | "id" | "autoComplete" | "placeholder" | "aria-label";

/**
 * THE SEARCH FOR A PERSON (components/people-picker.tsx is its one caller): a search field that is a combobox over
 * the list of results `controls` names. Names are typed as they are: nothing is corrected, capitalised or spelt.
 */
export const SearchField = forwardRef<
    HTMLInputElement,
    Omit<ComponentPropsWithoutRef<"input">, Own | "role"> & {
        /** What the field is for, in a few words: its placeholder and what a screen reader says. */
        words: string;
        /** The id of the listbox the results are in, whether it has any, and the id of the result the keys are on. */
        controls: string;
        expanded: boolean;
        active?: string;
    }
>(({ words, controls, expanded, active, ...rest }, ref) => {
    said("search", words);
    return (
        <input
            {...rest}
            {...QUIET}
            ref={ref}
            type="search"
            role="combobox"
            aria-label={words}
            aria-autocomplete="list"
            aria-haspopup="listbox"
            aria-controls={controls}
            aria-expanded={expanded}
            aria-activedescendant={active}
            placeholder={words}
            autoCorrect="off"
            autoCapitalize="none"
            spellCheck={false}
            enterKeyHint="search"
            data-field="search"
        />
    );
});
SearchField.displayName = "SearchField";

/** ONE LINE OF TEXT a person gives a thing of theirs (a group's title): ordinary words, a capital at the start. */
export const LineField = forwardRef<HTMLInputElement, Omit<ComponentPropsWithoutRef<"input">, Own> & { words: string }>(({ words, ...rest }, ref) => {
    said("text", words);
    return <input {...rest} {...QUIET} ref={ref} type="text" aria-label={words} placeholder={words} autoCapitalize="sentences" enterKeyHint="done" data-field="line" />;
});
LineField.displayName = "LineField";

/**
 * A SEARCH OF WHAT A LIST HOLDS (the conversations, public rooms, a room's members): a search field and nothing
 * more; what it finds is drawn under it as the list it is.
 */
export const FindField = forwardRef<HTMLInputElement, Omit<ComponentPropsWithoutRef<"input">, Own> & { words: string }>(({ words, ...rest }, ref) => {
    said("search", words);
    return <input {...rest} {...QUIET} ref={ref} type="search" aria-label={words} placeholder={words} autoCorrect="off" autoCapitalize="none" spellCheck={false} enterKeyHint="search" data-field="find" />;
});
FindField.displayName = "FindField";

/** A ROOM'S HANDLE as it is typed: never corrected or capitalised by the device (the page makes it lower case itself). */
export const HandleField = forwardRef<HTMLInputElement, Omit<ComponentPropsWithoutRef<"input">, Own> & { words: string }>(({ words, ...rest }, ref) => {
    said("handle", words);
    return <input {...rest} {...QUIET} ref={ref} type="text" aria-label={words} placeholder={words} autoCorrect="off" autoCapitalize="none" spellCheck={false} enterKeyHint="done" data-field="handle" />;
});
HandleField.displayName = "HandleField";

/** A FEW LINES a person says of a thing of theirs (what a room is for). */
export const AboutField = forwardRef<HTMLTextAreaElement, Omit<ComponentPropsWithoutRef<"textarea">, Own> & { words: string }>(({ words, ...rest }, ref) => {
    said("text", words);
    return <textarea {...rest} {...QUIET} ref={ref} aria-label={words} placeholder={words} data-field="about" />;
});
AboutField.displayName = "AboutField";

/** WHAT IS WRITTEN TO SOMEBODY: a message. Spelt and corrected as the person's device does. */
export const MessageField = forwardRef<HTMLTextAreaElement, Omit<ComponentPropsWithoutRef<"textarea">, Own> & { words: string }>(({ words, ...rest }, ref) => {
    said("message", words);
    return <textarea {...rest} {...QUIET} ref={ref} aria-label={words} placeholder={words} data-field="message" />;
});
MessageField.displayName = "MessageField";
