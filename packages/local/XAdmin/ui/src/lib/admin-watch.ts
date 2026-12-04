// WHAT THE NODE'S ANSWERS SAY ABOUT WHO THIS VISITOR STILL IS
// (gofractally/psibase#2395).
//
// The admin pages are let in once, by the gate (src/admin-login/gate.tsx),
// and then ask the node every few seconds for as long as the tab is open.
// Meanwhile the node may stop taking the visitor for an admin: it was
// started again, the session ran out, the visitor signed out in another
// tab, the passkey was reset. From then on every request is answered 401.
// That is not a failed connection and no panel should say it is: it is the
// node saying "ask me again who you are".
//
// So every request of the pages passes through here, in one place, and two
// things are told to whoever listens (the gate):
//
//   "unauthorized"   the node answered 401 to a request to one of its hosts
//   "unreachable"    a request to one of its hosts got no answer at all
//
// The gate then asks the node who the visitor is and shows the screen for
// that. Nothing is decided here: a 401 from a service that simply does not
// know this visitor's chain account leads to the same question, and to the
// same pages if the answer has not changed.
//
// Not counted: the sign-in's own routes (`/admin-login/…`, whose refusals
// are the sign-in screens' to show), except the route that gives the admin
// token, which answers 401 exactly when the session is gone.
//
// Nothing here reads `window`: the page gives its `fetch` and its origin
// (src/lib/admin-fetch.ts), a test gives its own
// (test/admin-watch.test.mjs).

type Fetch = (input: RequestInfo | URL, init?: RequestInit) => Promise<Response>;

export type Suspicion = "unauthorized" | "unreachable";

export interface AdminWatchOptions {
    /** The admin host's origin: this page's. */
    adminOrigin: string;
}

/** The host of the node's services: the admin host without its own label (`x-admin.<root>` gives `<root>`). */
const rootOf = (hostname: string) => hostname.replace(/^[^.]+\./, "");

export const adminWatch = ({ adminOrigin }: AdminWatchOptions) => {
    const admin = new URL(adminOrigin);
    const root = rootOf(admin.hostname);
    const listeners = new Set<(why: Suspicion) => void>();
    const tell = (why: Suspicion) => listeners.forEach((listener) => listener(why));

    /** The address, if it is one of this node's and its answer counts. */
    const counted = (input: RequestInfo | URL): URL | undefined => {
        let url: URL;
        try {
            url = new URL(typeof input === "string" || input instanceof URL ? String(input) : input.url, `${adminOrigin}/`);
        } catch {
            return undefined;
        }
        // The node's hosts: the root and every service under it, on the admin page's own port.
        if (url.port !== admin.port || url.protocol !== admin.protocol) return undefined;
        if (url.hostname !== root && !url.hostname.endsWith(`.${root}`)) return undefined;
        if (url.origin === adminOrigin && url.pathname.startsWith("/admin-login/") && url.pathname !== "/admin-login/token") return undefined;
        return url;
    };

    return {
        /** Told when an answer, or the lack of one, puts in doubt who the visitor is to the node. */
        onSuspicion: (listener: (why: Suspicion) => void) => {
            listeners.add(listener);
            return () => {
                listeners.delete(listener);
            };
        },
        /** `fetch`, watched: the answer is given back as it came. */
        watched:
            (ask: Fetch): Fetch =>
            async (input, init) => {
                const url = counted(input);
                if (!url) return ask(input, init);
                let reply: Response;
                try {
                    reply = await ask(input, init);
                } catch (e) {
                    // (A request the page itself gave up is not the node's silence.)
                    if (!(e instanceof Error && e.name === "AbortError")) tell("unreachable");
                    throw e;
                }
                if (reply.status === 401) tell("unauthorized");
                return reply;
            },
        /**
         * A WebSocket of the node's closed, and not by the page. One that
         * never opened was refused or found nobody, and the browser does
         * not say which; one that was open and is lost may have been closed
         * with the session. Either way the node is asked.
         */
        socketClosed: (opened: boolean) => tell(opened ? "unreachable" : "unauthorized"),
    };
};

export type AdminWatch = ReturnType<typeof adminWatch>;

// ------------------------------------------------ what the gate does with it

/**
 * Calls of `run` that never overlap and are never closer than `gap` ms:
 * many refusals at once (every panel's poll) are one question to the node.
 * A call that arrives while one runs, or too soon after, becomes one call
 * when the gap has passed.
 */
export const oneAtATime = (
    run: () => Promise<void>,
    {
        gap = 1000,
        now = () => Date.now(),
        setTimer = (again: () => void, ms: number) => setTimeout(again, ms) as unknown,
    }: { gap?: number; now?: () => number; setTimer?: (again: () => void, ms: number) => unknown } = {},
) => {
    let running = false;
    let wanted = false;
    let last = -Infinity;
    let waiting = false;
    const go = async () => {
        if (running) {
            wanted = true;
            return;
        }
        const since = now() - last;
        if (since < gap) {
            if (!waiting) {
                waiting = true;
                setTimer(() => {
                    waiting = false;
                    void go();
                }, gap - since);
            }
            return;
        }
        running = true;
        wanted = false;
        try {
            await run();
        } finally {
            running = false;
            last = now();
            if (wanted) void go();
        }
    };
    return go;
};
