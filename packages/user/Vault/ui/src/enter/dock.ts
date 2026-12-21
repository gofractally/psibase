import { isAccountName } from "../../../../../shared-ui/lib/account-form.ts";

// THE DOCK: the one app under whose pages every other app's page runs
// (packages/user/Home; Supervisor names it the same, host/origin.ts
// `DOCK_APP`). The vault knows it for one thing: the dock's grant alone
// carries P (grant.ts, version 2).
export const DOCK_APP = "home";

/**
 * Whether a request says THE PERSON SIGNED OUT OF THE DOCK as an account (keystore.ts `ks/left` with `account`):
 * what makes the vault's frame raise that account's epoch. Another app's "Log out", or one that names nobody, is not.
 * AN ACCOUNT'S NAME IS WHAT THE ONE SHARED RULE SAYS (shared-ui account-form.ts `isAccountName`), as the epochs
 * themselves take it (epoch.ts): it may begin with a digit. A pattern of this file's own wanted a leading letter,
 * and the sign-out of an account named otherwise raised nothing.
 */
export const leftDockAs = (request: unknown): request is { op: "ks/left"; app: string; account: string } => {
    const said = request as { op?: unknown; app?: unknown; account?: unknown } | null | undefined;
    return said?.op === "ks/left" && said.app === DOCK_APP && typeof said.account === "string" && isAccountName(said.account);
};
