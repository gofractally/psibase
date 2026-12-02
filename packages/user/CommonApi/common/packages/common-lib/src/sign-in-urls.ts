// The addresses of the network's sign-in pages, for the page of an app.
// THE ONE SPELLING of them: an app's account menu links here, and nothing
// else builds these addresses.
//
// Signing in, switching account, connecting one and logging out are VISITS
// to the supervisor's sign-in page, not calls from the app's page: the
// device's records, the user's token and the app's session cookie are
// written there (Safari's engine does not keep a cookie set by a request
// made from inside the app's page). The sign-in page brings the visitor
// back to `path` in this app.
//
// `app` is ALWAYS this page's own app, read from this page's host: no
// parameter of these functions names an app, so a page cannot build a link
// that signs the visitor in or out of another one.
//
// Pure functions of this page's address: no frame, no request, no state.
import { siblingUrl } from "./rpc";

/** The app this page belongs to, as its host names it. */
const thisApp = () => window.location.hostname.split(".")[0];

/** Where the visitor is in this app: what they come back to. */
const here = () =>
    `${window.location.pathname}${window.location.search}${window.location.hash}`;

const signInUrl = (params: Record<string, string>, path = here()) =>
    siblingUrl(
        null,
        "supervisor",
        `/sign-in.html?${new URLSearchParams({ ...params, app: thisApp(), path })}`,
    );

export const signInUrls = {
    /**
     * Switch this app to `account`, one of the accounts it has been entered
     * as before (`session().accounts`). The sign-in page does it without
     * asking again; for any other name it shows its chooser.
     * `/sign-in.html?step=account&switch=<account>&app=<this app>&path=<path>`
     */
    switchTo: (account: string, path?: string): string =>
        signInUrl({ step: "account", switch: account }, path),
    /**
     * Choose which account this app sees, or create one for it; also where
     * a visitor signs in.
     * `/sign-in.html?step=account&app=<this app>&path=<path>`
     */
    connect: (path?: string): string => signInUrl({ step: "account" }, path),
    /**
     * Leave this app's account and stay as a guest. The visitor comes back
     * to the app's FIRST page ("/"), not to where they were: that page may
     * be one a guest cannot see.
     * `/sign-in.html?step=account&intent=guest&app=<this app>&path=/`
     */
    logOut: (): string => signInUrl({ step: "account", intent: "guest" }, "/"),
    /**
     * The accounts on this browser, their keys, recovery and security.
     * `/sign-in.html?step=manage&app=<this app>&path=<path>`
     */
    manage: (path?: string): string => signInUrl({ step: "manage" }, path),
    /** The profile editor, which lives in the home app: `https://homepage.<root>/?account=profile`. */
    profile: (): string => siblingUrl(null, "homepage", "/?account=profile"),
} as const;
