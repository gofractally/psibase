// WHAT IS TYPED INTO A FIELD WHERE A NEW ACCOUNT'S NAME IS CHOSEN, KEPT TO WHAT A NAME MAY BE AS IT IS TYPED. The one
// way for every page that has such a field (a new account, an invitation's new name), beside quiet-field.ts, which
// says what such a field tells a browser.
//
// NOTHING TYPED IS THE PERSON'S TO FIX. A capital is its small letter, a space or an underscore is the hyphen a
// person means by it, a character no name has is not taken, and nothing past the longest a name may be is taken;
// what is pasted is cleaned the same way. Nobody is shown a list of what a name must be, and nobody is asked to put
// a character right.
//
// BY THE FACTS OF THE RULE, never by a rule written here (`NameRule`: what the client plugin that makes the account
// answers, its `name_rule()`): which characters a name has, whether it starts with a letter, what it may not start
// with, whether two hyphens may stand together, and the longest it may be. A page hands the rule it was answered.
// What typing alone cannot give a name (the fewest characters, a digit somewhere, no hyphen at its end) is not
// cleaned away here: a name being typed passes through it, and the page says it where it applies.
//
// THE CARET STAYS WHERE THE PERSON IS (`keepTyped`): when what they typed or pasted is changed under them (a capital
// made small in the middle of a name, a character that is not taken), the next key lands where they were typing,
// and not at the end of the field.
//
// (One module, from its source, for a page that takes it so: it imports nothing.)

/** The facts of the rule a new account's name follows, as a client plugin answers them (`name_rule()`). */
export type NameRule = {
    /** The fewest and the most characters. */
    min: number;
    max: number;
    /** Every character a name may have, each once. */
    allowed: string;
    /** It must start with a letter. */
    firstLetter: boolean;
    /** It may end with a hyphen. */
    lastHyphen: boolean;
    /** It must have a digit somewhere. */
    digit: boolean;
    /** What it may not start with. */
    reserved: string[];
    /** It may have two hyphens in a row. */
    doubleHyphen: boolean;
};

/** The facts of the rule that typing is kept to: the rest of a rule is what a finished name must have. */
export type TypedRule = Pick<NameRule, "max" | "allowed" | "firstLetter" | "reserved" | "doubleHyphen">;

/** What is typed, as a name the rule allows so far. Typing can only add to it: nothing here asks for more. */
export const cleanName = (rule: TypedRule, typed: string): string => {
    const may = (c: string) => rule.allowed.includes(c);
    let name = [...typed.toLowerCase()]
        // (A space or an underscore is how a person writes a hyphen, where a name has neither. A hyphen no name has
        // is not taken, as any other character.)
        .map((c) => (!may(c) && (c === " " || c === "_") ? "-" : c))
        .filter(may)
        .join("");
    if (!rule.doubleHyphen) name = name.replace(/-{2,}/g, "-");
    for (let again = true; again; ) {
        again = false;
        if (rule.firstLetter && name && !/^[a-z]/.test(name)) {
            name = name.replace(/^[^a-z]+/, "");
            again = true;
        }
        // (What a name may not start with: the character that would complete it is the one dropped.)
        const start = rule.reserved.find((prefix) => prefix && name.startsWith(prefix));
        if (start) {
            name = start.slice(0, -1) + name.slice(start.length);
            again = true;
        }
    }
    return [...name].slice(0, rule.max).join("");
};

/** What `keepTyped` needs of a field: an `<input>` has it. */
export type TypedField = { value: string; readonly selectionStart: number | null; setSelectionRange(start: number, end: number): void };

/**
 * WHAT IS TYPED OR PASTED IS KEPT TO WHAT THE FIELD TAKES, AND THE CARET STAYS WHERE THE PERSON IS. Called from the
 * field's `input`: `clean` of all that is in the field is put there (a field that holds it already is not written
 * to), and the caret after `clean` of what stood before it. So a capital made small, a character that is not taken,
 * or something pasted into the middle leaves the person where they were typing. Answers what the field holds now.
 */
export const keepTyped = (input: TypedField, clean: (typed: string) => string): string => {
    const typed = input.value;
    const kept = clean(typed);
    if (typed === kept) return kept;
    const caret = input.selectionStart;
    input.value = kept;
    if (caret !== null) {
        const at = Math.min(clean(typed.slice(0, caret)).length, kept.length);
        input.setSelectionRange(at, at);
    }
    return kept;
};
