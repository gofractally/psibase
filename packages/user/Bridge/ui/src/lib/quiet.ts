// THE BRIDGE'S FIELD THAT TAKES SOMEBODY'S NAME AND IS NOBODY'S SIGN-IN: Send's "To". What such a field says to a
// browser is the library's (common-lib `quiet-field.ts`): the same shape as the wallet's "To", over which Safari
// drew its list of saved accounts.
import { type FieldWords, leaveField, quietProps } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";

export { leaveField, quietProps };

/** Send's "To": an example of what is typed, and the id its label points at. */
export const TO_WORDS: FieldWords = { example: "alice@network", id: "send-to" };
