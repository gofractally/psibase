// WHAT EVERY SCREEN IS GIVEN: the app's plugin, the account the page shows,
// and the way to sign in. start.tsx gives the real ones (common-lib's); a
// test gives its own, so no screen reaches for the supervisor by itself.
import { createContext, useContext } from "react";

import type { AskHosts } from "@/lib/ask-home";
import type { EthPlugin } from "@/lib/plugin";
import type { VaultPages } from "@/lib/vault-pages";

export type Session = {
    /** The app's own client plugin. */
    plugin: EthPlugin;
    /** The account the page shows: null, nobody; undefined, not known yet. */
    account: string | null | undefined;
    /** Signing in: a link (so that it can be opened in another tab), and what a plain press does. */
    signIn: { href: string; go: () => void };
    /** How a time is written: the device's own way. */
    times?: Intl.DateTimeFormat;
    /**
     * THE PERSON CAME BACK TO THIS PAGE (its window to the front; in Home,
     * this app in front): `handler` is told each time. Returns the stop.
     * It is an event of the person's, never a clock.
     */
    onFront: (handler: () => void) => () => void;
    /** The client's own pages for the vault, each a link that opens a tab of its own (lib/vault-pages.ts). */
    vaultPages: VaultPages;
    /** Home's question about hosts outside the network; undefined: this network cannot ask yet (lib/ask-home.ts). */
    askHosts: AskHosts | undefined;
};

export const SessionContext = createContext<Session | undefined>(undefined);

export const useSession = (): Session => {
    const session = useContext(SessionContext);
    if (!session) throw new Error("the page's session was not given");
    return session;
};
