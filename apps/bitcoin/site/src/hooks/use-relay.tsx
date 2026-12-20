import { useLiveQuery } from "@/hooks/use-live-query";
import { useWallet } from "@/hooks/use-wallet";
import { relayQuery } from "@/generated/relay.pql";
import { bridgePlugin } from "@/lib/bridge-plugin";
import { isMock } from "@/lib/keys-select";
import type { Relay } from "@/lib/relay";

export interface RelayState {
    /** Undefined until the relay's app has answered (or while it cannot). */
    relay: Relay | undefined;
    /** The plugin has answered: nothing to show is then the relay's word, not a wait. */
    answered: boolean;
    /** Why there is nothing to show, in the plugin's words; undefined: nothing failed. */
    error: string | undefined;
    /** Opens the query anew: what "Try again" presses, and nothing else calls. */
    retry: () => void;
}

const NO_VARIABLES = {};

/**
 * The Bitcoin relay's headers: the answer of the page's live query
 * (src/queries/relay.graphql), which the app's client plugin answers at
 * once and again as the relay takes each Bitcoin block. THIS HOOK READS
 * NOTHING AND DECIDES NOTHING ABOUT WHEN TO READ.
 */
export const useRelay = (): RelayState => {
    const { status } = useWallet();
    const enabled = !isMock() && (status?.account ?? null) !== null;
    // (Anybody's to see: the answer is the same whoever is signed in.)
    const live = useLiveQuery(enabled ? bridgePlugin() : undefined, "relay", relayQuery, enabled ? NO_VARIABLES : undefined, null);
    return {
        relay: live.data?.relay ?? undefined,
        answered: live.data !== undefined,
        error: live.error,
        retry: live.retry,
    };
};
