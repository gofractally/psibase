// WHERE A VISITOR IS BEING TAKEN: the app and the path a page of the
// supervisor's was opened for, and the origin that serves the app. For the
// sign-in page (main.ts) and the switching page (switch.ts), which both
// send a visitor, and a session, on to an app: they check the destination
// the same way, here.
import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { rootHost } from "../guest-session";
import { SUPERVISOR_APP } from "../host/origin";

// The app and path come from the URL, so they are checked here and nothing
// else is trusted: the app must be a plain service name on this network and
// the path must stay on that app.
// (AN APP'S NAME, whatever this constant is called: a letter first. An ACCOUNT's
// name is `accountNamePattern`, beside `appNamePattern` in account-form.ts, and
// may begin with a digit; nothing that names a person or an account is held to
// this one.)
export const ACCOUNT_NAME = appNamePattern;

export interface Destination {
    app: string;
    path: string;
    /** False when the visitor came straight to the front door. */
    explicit: boolean;
}

export const readDestination = (query: URLSearchParams): Destination => {
    const app = query.get("app");
    const path = query.get("path") ?? "/";
    const pathOk =
        path.startsWith("/") && !path.startsWith("//") && !path.includes("\\");
    if (app && ACCOUNT_NAME.test(app) && app !== "supervisor") {
        return { app, path: pathOk ? path : "/", explicit: true };
    }
    return { app: "www", path: "/", explicit: false };
};

export const siblingOrigin = (service: string) =>
    `${window.location.protocol}//${service}.${rootHost()}`;

// The origin that actually serves an app. Some names are aliases that the
// node redirects (the home page is one), and a browser strips the origin
// from a form post that gets redirected to another host, which the app
// would then refuse. So the redirect is followed here first.
//
// THIS HOST IS NEVER THE APP ENTERED BECAUSE ANOTHER NAME'S HOST ANSWERED FROM IT (gofractally/psibase#2801). Any
// account may have the node redirect its own host to any other (HttpServer `setRedirect`), this host among them, and
// a link names the app a page here is opened for. Followed, a sign-in page took `supervisor` for the app being
// entered: it signed this host in as the account chosen, listed it in its record, logged it out by its "Log out",
// and left the tab here, at a path the link wrote. So a redirect that lands at this host's own name is followed
// only for this host's own name; asked by any other, the answer is the name that was asked (and the round fails as
// it does for any name that only redirects). A redirect to any other app's host is followed as before.
export const resolveAppOrigin = async (app: string): Promise<string> => {
    const direct = siblingOrigin(app);
    try {
        const res = await fetch(`${direct}/common/rootdomain`, {
            redirect: "follow",
            // Nothing here is the visitor's; and a redirected reply that
            // allows any origin cannot be read with credentials.
            credentials: "omit",
        });
        const landed = new URL(res.url);
        const parent = (host: string) => host.split(".").slice(1).join(".");
        const ownForAnother = landed.host.split(".")[0] === SUPERVISOR_APP && app !== SUPERVISOR_APP;
        if (parent(landed.host) === parent(new URL(direct).host) && !ownForAnother) {
            return landed.origin;
        }
    } catch {
        // Fall through to the name as given.
    }
    return direct;
};
