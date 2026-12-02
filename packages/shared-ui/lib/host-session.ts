import { clientPlugin } from "@psibase/common-lib";

import { hostOnlyPage } from "./host-only";

/** Who an app is entered as, and the accounts it may be switched to. */
export interface HostSession {
    /** null: nobody. */
    user: string | null;
    /** In the order they were connected. */
    accounts: string[];
}

/**
 * What the host says about who is signed in at this app, read fresh at
 * each call. `undefined` means ASK THE LEGACY SUPERVISOR:
 *   - this is a legacy page (./host-only.ts): the host is not asked at
 *     all, since asking would give the page a frame it does not use;
 *   - the host cannot say. That is always so in Safari's engine, where the
 *     key the records are sealed under is one only the legacy path may
 *     renew: a page that uses only the host still pays for the legacy
 *     supervisor there, for its account menu and nothing else.
 * It never rejects.
 */
export const hostSession = async (): Promise<HostSession | undefined> => {
    if (!hostOnlyPage()) return undefined;
    const said = await clientPlugin().session();
    if (said.unavailable) return undefined;
    return { user: said.user, accounts: said.accounts };
};
