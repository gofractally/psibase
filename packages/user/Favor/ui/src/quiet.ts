// FAVOR'S FIELDS THAT TAKE SOMEBODY'S NAME AND ARE NOBODY'S SIGN-IN: to whom good will is extended, who showed a
// favor, for whom a request is. What such a field says to a browser is the library's (common-lib `quiet-field.ts`):
// Safari drew its list of saved accounts over them while their placeholder said "account name".
import { type FieldWords, leaveField, quietProps } from "../../../CommonApi/common/packages/common-lib/src/quiet-field";

export { leaveField, quietProps };

/** "To whom", "Who showed you the favor": the label is the field's own, above it. */
export const WHO_WORDS: FieldWords = { example: "alice" };
/** A request's "For whom". */
export const FOR_WHOM_WORDS: FieldWords = { example: "alice" };
