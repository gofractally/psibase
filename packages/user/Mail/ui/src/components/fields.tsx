// EVERY FIELD CHAINMAIL HAS THAT TAKES TEXT IS MADE HERE, and nowhere else (fields.test.ts reads the sources and
// fails on an `<input>`, a `<textarea>` or a `<form>` anywhere else, but for checkboxes and the hidden file input).
//
// WHY ONE PLACE. ChainMail lives beside the vault, whose passkeys a browser's password manager knows. A manager
// guesses: a text field whose type, `name`, `id`, placeholder or label says "user", "name", "account", "login" or
// "email" is taken for a sign-in's first field, and the manager lays its list of accounts over it (Safari did
// exactly that over another app's people search). A mail app is where this bites hardest: "To", "Email",
// "Address" are its natural words. So NOTHING HERE LOOKS LIKE A SIGN-IN:
//
//   - no field has a `name` or an `id`;
//   - what a manager reads of a field (its placeholder and its label) is checked here, as the field is made,
//     against the words a manager goes by (`MANAGER_WORDS`); what a person needs explained is written BESIDE the
//     field, never in it;
//   - `autocomplete="off"` and the opt-outs the common managers honour;
//   - the fields for people and for searching are `type="search"`, which no manager fills;
//   - no field is inside a `<form>`: a form with one text field and a button is what a sign-in looks like.
//
// What a headless browser cannot show (Safari's own list) no test claims: the tests hold the attributes.
import { type ComponentPropsWithoutRef, forwardRef } from "react";

/** The words that make a password manager take a field for a sign-in's. */
export const MANAGER_WORDS = /user|name|account|log[- ]?in|sign[- ]?in|e-?mail|address|password|passkey/i;

const QUIET = { autoComplete: "off", "data-1p-ignore": "true", "data-lpignore": "true", "data-bwignore": "true", "data-form-type": "other" } as const;

const said = (kind: string, words: string) => {
    if (MANAGER_WORDS.test(words)) throw new Error(`a ${kind} field's words would be read as a sign-in's by a password manager: "${words}"`);
};

type Own = "type" | "name" | "id" | "autoComplete" | "placeholder" | "aria-label";

/** SEARCHING THE MAIL: one line, sent with Enter. */
export const SearchField = forwardRef<HTMLInputElement, Omit<ComponentPropsWithoutRef<"input">, Own> & { words: string }>(({ words, ...rest }, ref) => {
    said("search", words);
    return <input {...rest} {...QUIET} ref={ref} type="search" aria-label={words} placeholder={words} autoCorrect="off" autoCapitalize="none" spellCheck={false} enterKeyHint="search" data-field="search" />;
});
SearchField.displayName = "SearchField";

/** WHO A MESSAGE IS FOR (components/people-field.tsx is its one caller): a search field that is a combobox over the list `controls` names. */
export const PersonField = forwardRef<HTMLInputElement, Omit<ComponentPropsWithoutRef<"input">, Own | "role"> & { words: string; controls: string; expanded: boolean; active?: string }>(
    ({ words, controls, expanded, active, ...rest }, ref) => {
        said("people", words);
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
                autoCorrect="off"
                autoCapitalize="none"
                spellCheck={false}
                enterKeyHint="next"
                data-field="person"
            />
        );
    },
);
PersonField.displayName = "PersonField";

/** ONE LINE OF TEXT: a subject, a label, what a rule looks for. */
export const LineField = forwardRef<HTMLInputElement, Omit<ComponentPropsWithoutRef<"input">, Own> & { words: string }>(({ words, ...rest }, ref) => {
    said("text", words);
    return <input {...rest} {...QUIET} ref={ref} type="text" aria-label={words} placeholder={words} autoCapitalize="sentences" enterKeyHint="next" data-field="line" />;
});
LineField.displayName = "LineField";

/** WHAT IS WRITTEN: a message, a signature. Spelt and corrected as the person's device does. */
export const BodyField = forwardRef<HTMLTextAreaElement, Omit<ComponentPropsWithoutRef<"textarea">, Own> & { words: string }>(({ words, ...rest }, ref) => {
    said("message", words);
    return <textarea {...rest} {...QUIET} ref={ref} aria-label={words} placeholder={words} data-field="body" />;
});
BodyField.displayName = "BodyField";

/** A box that is ticked (a row chosen, a setting on): not a field a manager fills. */
export const Tick = ({ words, ...rest }: Omit<ComponentPropsWithoutRef<"input">, Own> & { words: string }) => <input {...rest} type="checkbox" aria-label={words} data-field="tick" />;
