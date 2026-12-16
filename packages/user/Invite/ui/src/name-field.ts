// THE FIELD WHERE A NEW ACCOUNT'S NAME IS CHOSEN (accept.ts). It is nobody's sign-in: no account of that name
// exists yet, and a browser's list of saved accounts has nothing to offer for it. What it says to a browser, what
// is said above it, and what typing in it gives.
import { type FieldWords, leaveField, quietField } from "../../../CommonApi/common/packages/common-lib/src/quiet-field";

export { leaveField };

/** The longest a name can be at all (few are: a name is packed into 64 bits, and the service says which fit). */
export const LONGEST = 18;

/** What the field's label says. */
export const LABEL = "Choose your handle";

/** The rule, as the page says it before anything is typed: the service's own (query-service `name_shape_problem`). */
export const RULE = "8 or more lowercase letters, digits or hyphens, starting with a letter.";

/** The field's words that a browser reads. */
export const WORDS: FieldWords = { example: "alice123", id: "handle" };

/**
 * What is in the field after the person typed `value`: a capital is its small letter, and what no name has (a
 * space, a sign, a digit or a hyphen at the start, more than the longest) is not taken. Nobody is asked to fix it.
 */
export const asTyped = (value: string): string =>
    value
        .toLowerCase()
        .replace(/[^a-z0-9-]/g, "")
        .replace(/^[^a-z]+/, "")
        .slice(0, LONGEST);

/** The field itself. */
export const nameField = (input: HTMLInputElement): HTMLInputElement => {
    quietField(input, WORDS);
    input.maxLength = LONGEST;
    input.setAttribute("inputmode", "text");
    input.setAttribute("enterkeyhint", "go");
    return input;
};
