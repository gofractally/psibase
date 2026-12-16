// THE SIGN-IN PAGE'S FIELDS THAT TAKE AN ACCOUNT'S NAME AND ARE NOT THE SIGN-IN: the new recovery partner
// (manage.ts) and whose key is imported (account.ts). What such a field says to a browser is the library's
// (common-lib `quiet-field.ts`); the sign-in's own first field (`start-name`) is a sign-in's and says so.
import { type FieldWords, quietField } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";

export { quietField };

/** "Change recovery partner": somebody else's name. */
export const PARTNER_WORDS: FieldWords = { example: "alice", label: "New recovery partner" };
/** "Import … with its key": whose key it is. */
export const IMPORT_WORDS: FieldWords = { example: "alice", id: "import-for", label: "Whose key this is" };
