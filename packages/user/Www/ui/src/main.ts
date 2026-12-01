// The network's front page (the app `www`, served at www.<root>).
//
// `www` is a public app (gofractally/psibase#2329): it is served to someone
// who is not signed in, at the app's own expense. So the page is two views
// in one file. A visitor gets the landing page, which is static: no
// supervisor, no plugin, and one request (below). Someone signed in gets
// their home page (home.ts), which is loaded only then.
//
// A page cannot read its session cookie, so it asks its own host who the
// session is for.

const ROOT = location.host.slice(location.host.indexOf(".") + 1);
const SELF = location.hostname.split(".")[0];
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

/** The account this host's session is for; none for a visitor. */
const signedInAs = async (): Promise<string | null | undefined> => {
    try {
        const res = await fetch("/common/whoami", { cache: "no-store" });
        if (!res.ok) return undefined;
        return ((await res.json()) as { account: string | null }).account;
    } catch {
        return undefined; // Not known: whatever is showing stays.
    }
};

// ---------------------------------------------------------------------
// The landing page. Its words and pictures are in index.html; this fills
// in where its links go and lets each part arrive as it scrolls into view.

const landing = () => {
    // Sign in and sign up are one page: a name, then a passkey.
    const signIn = `${originOf("supervisor")}/sign-in.html?${new URLSearchParams({
        app: SELF,
        path: "/",
    })}`;
    for (const a of document.querySelectorAll<HTMLAnchorElement>("[data-sign-in]"))
        a.href = signIn;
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

// ---------------------------------------------------------------------
// Someone signed in on this browser who has no session here yet (they
// signed in at another app and came by the network's name) is not a
// stranger. The supervisor's origin knows whether this browser is signed
// in; a small page of it, framed unseen, says yes or no (never who). On a
// yes the browser goes through the sign-in page, which enters this app as
// that account with no prompt and comes back. Tried once per tab, so a
// browser that cannot be entered stays on the landing page.

const ENTERED_KEY = "www.entered";

const enterIfSignedIn = () => {
    try {
        if (sessionStorage.getItem(ENTERED_KEY)) return;
    } catch {
        return;
    }
    const supervisor = originOf("supervisor");
    const frame = document.createElement("iframe");
    frame.hidden = true;
    frame.title = "";
    frame.setAttribute("aria-hidden", "true");
    const done = () => {
        window.removeEventListener("message", heard);
        frame.remove();
    };
    const heard = (event: MessageEvent) => {
        if (
            event.origin !== supervisor ||
            event.source !== frame.contentWindow ||
            event.data?.type !== "PSIBASE_SIGNED_IN"
        )
            return;
        done();
        if (event.data.signedIn !== true) return;
        sessionStorage.setItem(ENTERED_KEY, "1");
        location.replace(
            `${supervisor}/sign-in.html?${new URLSearchParams({
                app: SELF,
                path: location.pathname + location.search,
                // Nobody asked to be signed in: if it takes a question,
                // the visitor is sent back to this page instead.
                quiet: "1",
            })}`,
        );
    };
    window.addEventListener("message", heard);
    window.setTimeout(done, 10000);
    frame.src = `${supervisor}/signed-in.html`;
    document.body.append(frame);
};

let homeLoaded = false;
const home = () => {
    if (homeLoaded) return;
    homeLoaded = true;
    void import("./home");
};

// What boot.js showed is a guess from the last visit. The home page is
// started on that guess, so it is not held up by the question; the answer
// corrects the view either way.
if (document.documentElement.dataset.view === "home") home();

void signedInAs().then((account) => {
    if (account === undefined) return;
    if (account) {
        try {
            sessionStorage.removeItem(ENTERED_KEY);
        } catch {
            // Nothing was kept.
        }
        show("home");
        home();
    } else {
        // Signed out since the last visit. The home page, if it was
        // started, has the supervisor in it, which sends a visitor to sign
        // in; a fresh load of the landing page has none.
        const wasHome = homeLoaded;
        show("landing");
        if (wasHome) location.reload();
        else enterIfSignedIn();
    }
});
