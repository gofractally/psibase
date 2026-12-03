// The network's front page (the app `www`, served at www.<root>).
//
// `www` is a public app (gofractally/psibase#2329): it is served to someone
// who is not signed in, at the app's own expense. So the page is two views
// in one file. A visitor gets the landing page, which is static: no
// supervisor, no plugin, and one request (below). Someone signed in gets
// their home page (home.ts), which is loaded only then.
//
// A page cannot read its session cookie, so it asks its own host who the
// session is for. The question is put by the inline script in index.html,
// before this file has been fetched, so that the answer and the scripts
// are on their way together (gofractally/psibase#2315). The answer is taken
// up, and every round of signing in begun, by the network's account module
// (gofractally/psibase#2390): this page has no copy of either.
import { account } from "@psibase/common-lib/account";

const ROOT = location.host.slice(location.host.indexOf(".") + 1);
const originOf = (app: string) => `${location.protocol}//${app}.${ROOT}`;

const VIEW_KEY = "www.view";

const show = (view: "home" | "landing") => {
    if (view === "home") document.documentElement.dataset.view = "home";
    else delete document.documentElement.dataset.view;
    document.title = view === "home" ? "Home" : LANDING_TITLE;
    try {
        localStorage.setItem(VIEW_KEY, view);
    } catch {
        // Not kept; the landing page shows first next time.
    }
};

const LANDING_TITLE = document.title;

// ---------------------------------------------------------------------
// The landing page. Its words and pictures are in index.html; this fills
// in where its links go and lets each part arrive as it scrolls into view.

const landing = () => {
    // Sign in and sign up are one page: a name, then a passkey.
    for (const a of document.querySelectorAll<HTMLAnchorElement>("[data-sign-in]")) {
        a.href = account.links.signIn("/");
        // Pressed: with the request the round needs, asked for now (the account module's part). A
        // press that opens another tab, or one something else has dealt with, is the plain link.
        a.addEventListener("click", (event) => {
            if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
            event.preventDefault();
            void account.signIn({ path: "/" });
        });
    }
    for (const a of document.querySelectorAll<HTMLAnchorElement>("[data-app-link]"))
        a.href = `${originOf(a.dataset.appLink!)}/`;
    for (const el of document.querySelectorAll<HTMLElement>("[data-root]"))
        el.textContent = ROOT.replace(/:\d+$/, "");

    const parts = document.querySelectorAll<HTMLElement>("#landing .reveal");
    if (!("IntersectionObserver" in window)) {
        for (const el of parts) el.classList.add("in");
        return;
    }
    const seen = new IntersectionObserver(
        (entries) => {
            for (const entry of entries) {
                if (!entry.isIntersecting) continue;
                entry.target.classList.add("in");
                seen.unobserve(entry.target);
            }
        },
        { rootMargin: "0px 0px -8% 0px", threshold: 0.08 },
    );
    for (const el of parts) seen.observe(el);
};

landing();

let homePage: Promise<typeof import("./home")> | undefined;
/** The home page's script: it draws the placeholders and waits to be told. */
const home = () => (homePage ??= import("./home"));
/** Has the home page reach the supervisor: only for someone signed in. */
const connect = () => void home().then((page) => page.connect());

// What the script in index.html showed is a guess from the last visit. The
// home page's own drawing is started on that guess, so it is not held up
// by the question. The supervisor's frame is started on the guess too
// (index.html), but nothing is asked of it until the node has said
// someone is signed in: asked without a session it sends the visitor to
// sign in. The answer corrects the view either way.
const guessedHome = document.documentElement.dataset.view === "home";
if (guessedHome) void home();

void account.ready.then((signedInAs) => {
    if (signedInAs === undefined) {
        // Not known. Someone who was signed in last time most likely
        // still is, and the supervisor says so if they are not.
        if (guessedHome) connect();
        return;
    }
    if (signedInAs) {
        show("home");
        connect();
    } else {
        // Signed out since the last visit. The home page, if it was
        // started, has drawn itself and listens; a fresh load of the
        // landing page has none of it.
        show("landing");
        // The supervisor's frame was started on the guess (index.html).
        document.getElementById("iframe-supervisor")?.remove();
        // Someone signed in on this browser who has no session here yet
        // (they signed in at another app and came by the network's name)
        // is not a stranger: the account module has this app entered as
        // them, with no question, once per tab.
        if (homePage) location.reload();
        else account.enterQuietly();
    }
});
