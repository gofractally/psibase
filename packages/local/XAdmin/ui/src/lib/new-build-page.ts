// The page's side of src/lib/new-build.ts: its own entry script, its own
// host's entry document, and when it asks (gofractally/psibase#2529).
//
// THE ONE REQUEST is `GET /` to this page's own host, past every cache: the
// page's own document, the same request a reload makes. No other host is
// asked, before or after the sign-in. It is made when the tab is looked at
// again (visibility, focus), when an answer of the node's put in doubt who
// the visitor is (a node started again answers nothing, then 401:
// src/lib/admin-watch.ts), when the gate's screen changes
// (src/admin-login/gate.tsx), and at most once a minute while the document
// is visible. Never while it is hidden.
import { adminWatcher, plainFetch } from "./admin-fetch";
import { newBuildWatch } from "./new-build";

const EVERY = 60_000;

let locked = true;
let dirty = false;
let holds = 0;
let stale = false;
const listeners = new Set<() => void>();

const watch = newBuildWatch({
    readOwn: () => document.querySelector('script[type="module"][src]')?.getAttribute("src") ?? undefined,
    fetchDocument: async () => {
        const reply = await plainFetch(new URL("/", window.location.origin), { cache: "no-store", headers: { Accept: "text/html" } });
        if (!reply.ok) throw new Error(`status ${reply.status}`);
        return reply.text();
    },
    visible: () => document.visibilityState === "visible",
    locked: () => locked,
    dirty: () => dirty,
    held: () => holds > 0,
    reload: () => window.location.reload(),
    onStale: () => {
        stale = true;
        listeners.forEach((listener) => listener());
    },
});

/** A cause to ask whether the node serves another build now. */
export const checkNewBuild = () => void watch.check();

/** The gate's word: a sign-in screen is up (nothing of the admin pages to lose), or the pages are. */
export const setNewBuildLocked = (now: boolean) => {
    locked = now;
};

/** The page holds work a reload would lose (a chain being booted). Returns the release. */
export const holdReload = () => {
    holds += 1;
    let released = false;
    return () => {
        if (!released) holds -= 1;
        released = true;
    };
};

/** Whether the page holds such work now (the gate keeps the pages through an unanswered question: src/lib/gate-hold.ts). */
export const workHeld = () => holds > 0;

/** For the line (src/components/new-build-line.tsx). */
export const newBuildLine = {
    subscribe: (listener: () => void) => {
        listeners.add(listener);
        return () => {
            listeners.delete(listener);
        };
    },
    shown: () => stale,
    reload: () => window.location.reload(),
};

document.addEventListener("visibilitychange", checkNewBuild);
window.addEventListener("focus", checkNewBuild);
// Something typed in a field of the pages: not reloaded from under it.
document.addEventListener("input", () => (dirty = true), true);
// The pages went elsewhere (their addresses are in the fragment): what was typed is left behind.
window.addEventListener("hashchange", () => {
    dirty = false;
    watch.navigated();
});
adminWatcher.onSuspicion(checkNewBuild);
setInterval(checkNewBuild, EVERY);
