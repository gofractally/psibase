// WHETHER A HOST IS CONNECTED TO THE NETWORK, AS THE HOST SAYS IT.
//
// The supervisor tells every channel the state of the host behind it ("starting", "live", "stale", "not live":
// Supervisor host.ts `stateFor`). The dock goes by what it is told on its own channels, each for the app it is to:
// NOT CONNECTED is a host that was live and now says "stale" or "not live" (its connection to the node is lost, or
// the node is not live), until it says "live" again. A host that was not live says nothing of the network (its
// plugin could not start: that is the app's own failure, shown in the app's own place), and "starting" is a host
// that has not been live yet. A HOST IS ITS SESSION: where the channel was moved to another host (a role entered or
// left; the state names another session) and THAT one says "stale", it is a host that could not start, not a
// network that was lost. Nothing here is concluded from a failed request, from the browser's own word, or from a
// clock.
//
// THE PAGE'S OWN HOST is the one behind the dock's channel to its OWN plugin (`down`): the one sign of "no network".
// THE SIGN IS PLAIN WORDS (`networkWords`), said only while that host is not connected: under the account's name on
// the bar, as the account button's short reason (`accountReason`), and as the first line of the account's panel.
//
// WHAT A VALUE'S PLACE SHOWS (`placeShows`): while the page's host, or the host that answers the value, is not
// connected (`dark`), the value AS LAST SEEN, whatever its watch said meanwhile; connected, a watch that failed
// shows its reason and "Try again" there, and no value.
export const hostLink = (own: string) => {
    /** Each app's channel: the session of the host that said "live" on it (`true`: it named none; undefined: none has, or another host is being started), and whether that host said since that it is not connected. */
    const hosts = new Map<string, { live: number | true | undefined; lost: boolean }>();
    const lost = (app: string) => hosts.get(app)?.lost === true;
    return {
        /**
         * The host's state as the supervisor said it on the dock's channel to `app`'s plugin (`session`: the host's
         * own number, where the state names one). What changed by it: "lost" (that host is not connected any more),
         * "back" (it is connected again), or nothing.
         */
        said(app: string, status: string, session?: number): "lost" | "back" | undefined {
            let host = hosts.get(app);
            if (!host) hosts.set(app, (host = { live: undefined, lost: false }));
            const was = host.lost;
            if (status === "live") {
                host.live = session ?? true;
                host.lost = false;
            } else if (status === "starting") host.live = undefined;
            else if (status === "stale" || status === "not live") {
                // (Another session's: the channel is another host's now, one that has not been live.)
                if (host.live !== undefined && host.live !== true && session !== undefined && session !== host.live) host.live = undefined;
                host.lost ||= host.live !== undefined;
            }
            return was === host.lost ? undefined : host.lost ? "lost" : "back";
        },
        /** The page's own host said it is not connected to the network, and has not said since that it is. */
        get down(): boolean {
            return lost(own);
        },
        /** What `app`'s plugin answers is out of reach because a host is not connected: the page's own, or the one behind the dock's channel to that app. */
        dark(app: string): boolean {
            return lost(own) || lost(app);
        },
    };
};
export type HostLink = ReturnType<typeof hostLink>;

/** "No network", in words, while the page's own host is not connected (`down`); connected: nothing is said (""). */
export const networkWords = (down: boolean): string => (down ? "No network" : "");

/**
 * THE ACCOUNT BUTTON'S SHORT REASON (its tip, and the end of its label), where its name has no room for words: the
 * notice of the account's keys first (`notice`; "": none), then "no network"; BOTH where both are true; "": neither.
 */
export const accountReason = (notice: string, down: boolean): string => [notice, networkWords(down)].filter((words) => words !== "").join(" ");

/** What the place of a watched value shows: "cant" (the reason and "Try again") or "value" (the value as last seen, or nothing yet). `dark`: a host it depends on is not connected. */
export const placeShows = (failed: string | undefined, dark: boolean): "cant" | "value" => (failed !== undefined && !dark ? "cant" : "value");
