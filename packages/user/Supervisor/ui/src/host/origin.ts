// Which app a page is, from its origin. This file imports nothing: the
// host-only frame (../host-entry.ts) must not load the legacy supervisor's
// utilities (../utils.ts), which start its network queries when they are
// imported. That file takes `serviceFromOrigin` from here.
//
// THE SCHEME IS PART OF IT. An origin of another scheme is not of this
// network, whatever its host: on a network served over https the one
// origin somebody on the path can produce is `http://<app>.<root>`, and a
// page there must not be taken for the app. (A chain served over plain
// http has both sides http, and passes.)

const rootOf = (origin: string): { scheme: string; root: string; first: string } | undefined => {
    try {
        const url = new URL(origin);
        const parts = url.hostname.split(".");
        const first = parts.shift() ?? "";
        return { scheme: url.protocol, root: `${parts.join(".")}${url.port ? ":" + url.port : ""}`, first };
    } catch {
        return undefined;
    }
};

/**
 * The app whose page `callerOrigin` is: the first label of its host, if the
 * scheme, the rest of the host and the port are this document's own
 * network's. Undefined for an origin of another network or another scheme.
 * (`mine` is this document's origin; given only by tests.)
 */
export const serviceFromOrigin = (callerOrigin: string, mine: string = window.origin): string | undefined => {
    const caller = rootOf(callerOrigin);
    const me = rootOf(mine);
    if (!caller || !me || !caller.first) return undefined;
    return caller.scheme === me.scheme && caller.root === me.root ? caller.first : undefined;
};

/**
 * Whether `origin` is this network's root or one of its apps, in this
 * document's scheme: the origins a supervisor frame takes messages from.
 */
export const ofThisNetwork = (origin: string, mine: string = window.origin): boolean => {
    const me = rootOf(mine);
    if (!me) return false;
    try {
        const url = new URL(origin);
        const host = `${url.hostname}${url.port ? ":" + url.port : ""}`;
        return url.protocol === me.scheme && (host === me.root || host.endsWith("." + me.root));
    } catch {
        return false;
    }
};

// (THE DOCK is a page of this origin, at the top: an app's page in one of its frames that still frames the legacy
// supervisor is "embedded" by this origin's own page. There is no rule here for a dock at another origin.)

/**
 * THE NAME THE DOCK'S OWN ENTRY IS KEPT UNDER: the supervisor's own. The dock is a page of this origin; who it is
 * "entered as" (the account for every app it shows) is the supervisor's own entry, and the sign-in page's round for
 * it ends at this origin's `/dock/`. No other account's name or site has a part in it.
 */
export const DOCK_APP = "supervisor";
