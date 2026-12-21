// (The library's own file, by its path, as create.ts takes `tapos`: the page's build has it once, and a test loads
// this part of the library without the rest of it.)
import { needsUser } from "../../../CommonApi/common/packages/common-lib/src/client-plugin";

/**
 * A FAILED CALL OF THE PLUGIN, IN WORDS FOR THE PAGE. Where the person is needed first (the library's `needsUser`:
 * another app's question was put off, or the vault is locked), the refusal's sentence, without the app and the
 * request it names. Any other failure: its text without its kind (`declined: `, `chain: `, ...).
 */
export const why = (error: unknown): string => needsUser(error)?.sentence ?? ((error as Error)?.message ?? String(error)).replace(/^[a-z-]+: /, "");
