// WHERE A VISITOR IS BEING TAKEN: the app and the path a page of the
// supervisor's was opened for, and the origin that serves the app. For the
// sign-in page (main.ts) and the switching page (switch.ts), which both
// send a visitor, and a session, on to an app: they check the destination
// the same way, here.
import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { rootHost } from "../guest-session";
import { DOCK_APP, SUPERVISOR_APP } from "../host/origin";
import { nodeOwn } from "./node-own";

// The app and path come from the URL, so they are checked here and nothing
// else is trusted: the app must be a plain service name on this network and
// the path must stay on that app.
// (AN APP'S NAME: a letter first. An ACCOUNT's name is `accountNamePattern`,
// beside `appNamePattern` in account-form.ts, and may begin with a digit;
// nothing that names a person or an account is held to this one.)
export const APP_NAME = appNamePattern;

export interface Destination {
    app: string;
    path: string;
    /**
     * Whether this is a destination the page acts for. False in ONE case: the address named one of the node's own
     * services (`refused`). An address that names no app is the dock's address, exactly as `app=home&path=/` is.
     */
    explicit: boolean;
    /**
     * The name the address gave, where it is one of the node's own services (node-own.ts; gofractally/psibase#3386):
     * it is taken for no app, nothing of the link goes on, and the page says that it is no app.
     */
    refused?: string;
}

export const readDestination = (query: URLSearchParams): Destination => {
    const app = query.get("app");
    const path = query.get("path") ?? "/";
    const pathOk =
        path.startsWith("/") && !path.startsWith("//") && !path.includes("\\");
    if (app && APP_NAME.test(app) && app !== "supervisor") {
        // (Nothing of the link's goes on with it: not the name, and not the path it wrote for that host.)
        if (nodeOwn(app)) return { app: DOCK_APP, path: "/", explicit: false, refused: app };
        return { app, path: pathOk ? path : "/", explicit: true };
    }
    // (No app named, a text that is no name, this host's own name: the dock, as if the address had named it.)
    return { app: DOCK_APP, path: "/", explicit: true };
};

export const siblingOrigin = (service: string) =>
    `${window.location.protocol}//${service}.${rootHost()}`;

/**
 * THE APPS WHOSE HOSTS "Sign out of this browser" ENDS A SESSION AT: every name of the browser's list (`listed`: what
 * is stored, whatever it is) that is an app's by its form, each once, and the destination.
 *
 * ONE OF THE NODE'S OWN SERVICES AMONG THEM IS ENDED AS ANY OTHER (node-own.ts; gofractally/psibase#3386). What is
 * refused is ENTERING one. A browser that entered one before that was refused has a session at that host and the
 * name in this list, and this is the road by which the person's sign-out ends it.
 */
export const signedOutAt = (listed: unknown, destination: string): string[] => [
    ...new Set([...(Array.isArray(listed) ? listed : []).filter((app): app is string => typeof app === "string" && APP_NAME.test(app)), destination]),
];

/**
 * Where `app`'s host answered from, after the node's redirects, where that is a host of this network. Nothing where
 * it could not be asked, or answered from anywhere else.
 */
const answeredFrom = async (app: string): Promise<URL | undefined> => {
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
        return parent(landed.host) === parent(new URL(direct).host) ? landed : undefined;
    } catch {
        return undefined;
    }
};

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
//
// NOR IS ONE OF THE NODE'S OWN SERVICES (node-own.ts; gofractally/psibase#3386), for the same reason: a name whose host
// the node redirects to `x-events` is not answered with that host's origin, so nothing this page posts, ends or goes
// to for an app is ever at one. The sign-in page asks which of them answered (`nodeOwnAnswers`) and says so.
// (THE NODE'S REDIRECT OF A HOST IS A 307, which keeps a post's method and body, and it is given before `/common/` is
// routed: a form posted to the name as given is sent on by the browser to the host the name redirects to. The sign-in
// page does not lean on what becomes of it there: it stops at its start where one of the node's own services answers
// for the name, so for such a name the name as given is the answer here only if the node's answer changed between the
// page's two asks.)
export const resolveAppOrigin = async (app: string): Promise<string> => {
    const landed = await answeredFrom(app);
    // (Where it could not be asked, or answered from outside this network: the name as given.)
    if (!landed) return siblingOrigin(app);
    const name = landed.host.split(".")[0];
    const ownForAnother = name === SUPERVISOR_APP && app !== SUPERVISOR_APP;
    const nodeOwnForAnother = nodeOwn(name) && name !== app;
    return ownForAnother || nodeOwnForAnother ? siblingOrigin(app) : landed.origin;
};

/**
 * THE NODE'S OWN SERVICE THAT ANSWERS FOR `app`, by its name, where one does: the name's host is one, or the node
 * redirects it to one. Nothing where an app's host answered, and nothing where the host could not be asked (the
 * page then goes on with the name as given, as it always did).
 */
export const nodeOwnAnswers = async (app: string): Promise<string | undefined> => {
    const name = (await answeredFrom(app))?.host.split(".")[0];
    return name !== undefined && nodeOwn(name) ? name : undefined;
};
