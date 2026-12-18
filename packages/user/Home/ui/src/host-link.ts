// WHETHER A HOST IS CONNECTED TO THE NETWORK, AS THE HOST SAYS IT.
//
// The supervisor tells every channel the state of the host behind it ("starting", "live", "stale", "not live":
// Supervisor host.ts `stateFor`). The dock goes by what it is told on its own channels, each for the app it is to:
// NOT CONNECTED is a host that was live and now says "stale" or "not live" (its connection to the node is lost, or
// the node is not live), until it says "live" again. A host that was not live says nothing of the network (its
// plugin could not start: that is the app's own failure, shown in the app's own place), and "starting" is a host
// that has not been live yet. Nothing here is concluded from a failed request, from the browser's own word, or
// from a clock.
//
// THE PAGE'S OWN HOST is the one behind the dock's channel to its OWN plugin (`down`): the one sign of "no network".
//
// WHAT A VALUE'S PLACE SHOWS (`placeShows`): while the page's host, or the host that answers the value, is not
// connected (`dark`), the value AS LAST SEEN, whatever its watch said meanwhile; connected, a watch that failed
// shows its reason and "Try again" there, and no value.
export const hostLink = (own: string) => {
    const hosts = new Map<string, { wasLive: boolean; lost: boolean }>();
    const lost = (app: string) => hosts.get(app)?.lost === true;
    return {
        /**
         * The host's state as the supervisor said it on the dock's channel to `app`'s plugin. What changed by it:
         * "lost" (that host is not connected any more), "back" (it is connected again), or nothing.
         */
        said(app: string, status: string): "lost" | "back" | undefined {
            let host = hosts.get(app);
            if (!host) hosts.set(app, (host = { wasLive: false, lost: false }));
            const was = host.lost;
            if (status === "live") {
                host.wasLive = true;
                host.lost = false;
            } else if (status === "starting") host.wasLive = false;
            else if (status === "stale" || status === "not live") host.lost ||= host.wasLive;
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

/** What the place of a watched value shows: "cant" (the reason and "Try again") or "value" (the value as last seen, or nothing yet). `dark`: a host it depends on is not connected. */
export const placeShows = (failed: string | undefined, dark: boolean): "cant" | "value" => (failed !== undefined && !dark ? "cant" : "value");
