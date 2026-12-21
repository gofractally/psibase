// THE APP A VISIT TO THE VAULT'S PASSKEY PAGE IS ON ITS WAY INTO: the address's `app`, read in one place.
//
// AN ADDRESS IS WRITTEN BY ANYBODY. The name becomes a host (`<app>.<root>`): keys are made ready for its pages and
// the visitor is sent there. So it is an app's name by the tree's one rule and nothing else is made into a host; and
// it is neither of the two hosts of this network that no visit is on its way into (the vault's own, and the
// supervisor's, whose pages send the visitor here).
import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";

/** The hosts that are not apps to enter from this page. */
const NOT_ENTERED: ReadonlySet<string> = new Set(["vault", "supervisor"]);

/**
 * The app the address names, or nothing. `named`: the address's `app` as the query gives it (null: it names none).
 * An app's name is `appNamePattern` (packages/shared-ui/lib/account-form.ts): 1 to 24 characters, a letter first,
 * letters, digits and single hyphens between them. No pattern is written beside it.
 */
export const appOnTheWay = (named: string | null): string | undefined => (named !== null && appNamePattern.test(named) && !NOT_ENTERED.has(named) ? named : undefined);
