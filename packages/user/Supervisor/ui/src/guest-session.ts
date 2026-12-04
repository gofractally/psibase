// The guest session this browser holds for the network, kept in the
// supervisor origin's storage. Only supervisor code reads it. It holds the
// node's session token and public identifiers; never a private key or
// passkey secret.

import { takeUpArrivals } from "./arrived-list";

const STORAGE_KEY = "psibase.guest-session.v1";

export interface GuestSession {
    /** Session token issued by the node's guest login. */
    token: string;
    /** Guest id: hex of the first 16 bytes of sha256(public key). */
    guest: string;
    /** Token expiry, seconds since the epoch. */
    exp: number;
    /** Hex DER SubjectPublicKeyInfo of the guest's application key. */
    publicKey: string;
    /** Base64url WebAuthn credential id that derived the key. */
    credentialId: string;
}

const nowSeconds = () => Math.floor(Date.now() / 1000);

export const loadGuestSession = (): GuestSession | undefined => {
    // (An account that signed up on the vault's page and came by no sign-in page: its session for these pages, arrived-list.ts.)
    if (window.top === window) takeUpArrivals();
    try {
        const raw = window.localStorage.getItem(STORAGE_KEY);
        if (!raw) return undefined;
        const parsed = JSON.parse(raw) as GuestSession;
        if (
            typeof parsed.token !== "string" ||
            typeof parsed.exp !== "number" ||
            parsed.exp <= nowSeconds() + 60
        ) {
            return undefined;
        }
        return parsed;
    } catch {
        return undefined;
    }
};

export const saveGuestSession = (session: GuestSession) => {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(session));
};

export const clearGuestSession = () => {
    window.localStorage.removeItem(STORAGE_KEY);
};

/** Host (with port) of the network root, e.g. "psibase.localhost:8080". */
export const rootHost = (): string =>
    window.location.host.split(".").slice(1).join(".");

/** True when `url` is the network root or one of its subdomains. */
export const isNetworkUrl = (url: string): boolean => {
    try {
        const host = new URL(url, window.location.href).host;
        const root = rootHost();
        return host === root || host.endsWith("." + root);
    } catch {
        return false;
    }
};

/**
 * The bearer token to attach to a supervisor request that has no account
 * token of its own, so a guest's plugin and query traffic is attributed to
 * the guest. Never sent outside the network.
 */
export const guestBearerFor = (url: string): string | undefined => {
    if (!isNetworkUrl(url)) return undefined;
    const session = loadGuestSession();
    if (!session) return undefined;
    // A passkey's own session names no account, and goes with any request within the network. A session that is
    // AN ACCOUNT'S (what these pages hold after a sign-up on the vault's page: arrived-list.ts) is never the bearer
    // of a request that sets a host's session (`sessionRoute`): there a host would take it for who is asking.
    //
    // NOT YET RIGHT, and y4-host-learns-only-the-chosen fails for it: the supervisor's other requests to an app's
    // host (loading its plugins, its queries) still carry this session, because the node answers nothing without an
    // identity and these pages have no identity that is not an account (a passkey's guest session is made only
    // where the passkey is used, and a sign-up on the vault's page passes none of these pages). Limiting it to the
    // supervisor's own services was tried and stopped apps' plugins from loading for a visitor logged out of the
    // app (dyn-ld and the services' own hosts answer 401). It needs an identity that names no account.
    return session.guest || !sessionRoute(url) ? session.token : undefined;
};

/** The routes of any host that set its session or its cookies: never asked under an account's session of this origin's. */
export const sessionRoute = (url: string): boolean => {
    try {
        return ["/common/set-host-cookie", "/common/enter", "/common/accept-session"].includes(new URL(url, window.location.href).pathname);
    } catch {
        return false;
    }
};

/**
 * Fetch options for one of the supervisor's own queries, which are made
 * before, or without, an account: they go out as the guest.
 */
export const guestFetchOptions = (url: string): RequestInit | undefined => {
    const token = guestBearerFor(url);
    return token ? { headers: { Authorization: `Bearer ${token}` } } : undefined;
};

let signInRequested = false;

/**
 * Called when the node refuses a supervisor request for lack of a session.
 * Embedded in an app, the supervisor cannot navigate; it asks the app's
 * page to send the visitor through sign-in.
 */
export const requestSignIn = (enter?: string) => {
    if (signInRequested || window.parent === window) return;
    signInRequested = true;
    // `enter`: a request of the vault's frame under this app's pages, where
    // it has to be given the account's keys by the vault's own page
    // (gofractally/psibase#2334). The vault's, passed on as it came.
    window.parent.postMessage({ type: "PSIBASE_SIGN_IN_REQUIRED", ...(enter ? { enter } : {}) }, "*");
};

/** True for the node's "no session" answer to a supervisor request. */
export const isSignInRequired = (error: unknown): boolean =>
    String((error as Error)?.message ?? error).includes("sign-in required");
