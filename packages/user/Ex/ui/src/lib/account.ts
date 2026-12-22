// AN ACCOUNT IS A NUMBER (long account names, gofractally/psibase#2608).
//
// A name the coding does not hold is hashed: the text of its number is `#` and 13 characters, another text of the
// same account. The page is told who is signed in as text. What it holds open for a person it keys by the account's
// NUMBER, so that the same account said by its other text is the same person; the text itself is for showing only.
import { accountNumberFromString } from "../../../../../shared-ui/lib/account-codec";

import type { Session } from "../hooks";

/** The account `text` names, as its number in decimal: what a person's queries are keyed by. Nobody: "". */
export const accountKey = (text: string | null): string => (text ? accountNumberFromString(text).toString() : "");

/**
 * NOBODY IS SIGNED IN, AND THE PAGE KNOWS IT: the session has answered, names nobody, and is not still being started.
 * THE ONE PLACE THAT SAYS SO. What a visitor is shown, and what leads them into the sign-in round, hangs on this alone:
 * the pitch and the docs whole, Sign in as the first screen's button, nothing of a market (app.tsx, landing.tsx).
 * No answer yet, or a session being started, is "not known yet": the page stands as it does until its list comes.
 */
export const nobodyHere = (session: Session | undefined): boolean => session !== undefined && session.user === null && !session.starting;
