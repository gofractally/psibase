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
// are on their way together (gofractally/psibase#2315).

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
        const res = await (window.__whoami ??
            fetch("/common/whoami", { cache: "no-store" }));
        if (!res.ok) return undefined;
        return ((await res.json()) as { account: string | null }).account;
    } catch {
        return undefined; // Not known: whatever is showing stays.
    }
};

// ---------------------------------------------------------------------
// THE REQUEST A SIGN-IN ROUND NEEDS, asked for before the visitor leaves.
//
// In a browser that keeps a framed origin's storage apart under each site,
// this page's keys are sealed to a request of the vault's frame UNDER THIS
// PAGE (gofractally/psibase#2334, #2380). An app that is not public gets
// it from the node's entering page, which every signed-out visit passes.
// This page is public and is not sent there; a round begun here without a
// request went to the entering page for one at its END, and then round by
// the sign-in page and the vault's page again: four loads. So, when the
// visitor presses "Sign in" (and never before: nothing is fetched for a
// visitor who has not asked), this page does what the entering page does
// first: it holds the vault's frame (`/enter.html`), asks it to make ready
// (`enter/begin`), and carries the request to the sign-in page unread. The
// frame's contract is the entering page's: `v: 1`, an id of this page's,
// the vault's origin and the frame's own window only, one answer. No
// answer in time, or any other: the plain link, and the round as before.
// The return is the entering page's (the sign-in page posts there when it
// was opened with a request), so the other half is the node's as ever.
const enterRequest = (): Promise<string | undefined> =>
    new Promise((resolve) => {
        const vault = originOf("vault");
        const id = Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, "0")).join("");
        const frame = document.createElement("iframe");
        frame.hidden = true;
        frame.title = "";
        frame.setAttribute("aria-hidden", "true");
        let over = false;
        const end = (request?: string) => {
            if (over) return;
            over = true;
            window.clearTimeout(timer);
            window.removeEventListener("message", heard);
            resolve(request);
        };
        const heard = (event: MessageEvent) => {
            if (event.origin !== vault || event.source !== frame.contentWindow) return;
            const answer = event.data as { v?: unknown; id?: unknown; type?: unknown; request?: unknown } | null;
            if (!answer || answer.v !== 1 || answer.id !== id) return;
            end(
                answer.type === "enter/begun" && typeof answer.request === "string" && /^[A-Za-z0-9._~-]{1,512}$/.test(answer.request)
                    ? answer.request
                    : undefined,
            );
        };
        window.addEventListener("message", heard);
        // (A press is not kept waiting for a frame that does not come.)
        const timer = window.setTimeout(() => end(), 2500);
        frame.addEventListener(
            "load",
            () => {
                if (!over) frame.contentWindow?.postMessage({ v: 1, id, type: "enter/begin" }, vault);
            },
            { once: true },
        );
        frame.src = `${vault}/enter.html`;
        document.body.append(frame);
    });

// ---------------------------------------------------------------------
// The landing page. Its words and pictures are in index.html; this fills
// in where its links go and lets each part arrive as it scrolls into view.

const landing = () => {
    // Sign in and sign up are one page: a name, then a passkey.
    const signIn = `${originOf("supervisor")}/sign-in.html?${new URLSearchParams({
        app: SELF,
        path: "/",
    })}`;
    for (const a of document.querySelectorAll<HTMLAnchorElement>("[data-sign-in]")) {
        a.href = signIn;
        // Pressed: with the request the round needs, asked for now (`enterRequest`). A press that
        // opens another tab, or one something else has dealt with, is the plain link.
        a.addEventListener("click", (event) => {
            if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
            event.preventDefault();
            void enterRequest().then((request) =>
                location.assign(request ? `${signIn}&${new URLSearchParams({ enter: request })}` : signIn),
            );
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
        // (With the request, as a press on "Sign in" has it: this browser is signed in.)
        void enterRequest().then((request) =>
            location.replace(
                `${supervisor}/sign-in.html?${new URLSearchParams({
                    app: SELF,
                    path: location.pathname + location.search,
                    // Nobody asked to be signed in: if it takes a question,
                    // the visitor is sent back to this page instead.
                    quiet: "1",
                    ...(request ? { enter: request } : {}),
                })}`,
            ),
        );
    };
    window.addEventListener("message", heard);
    window.setTimeout(done, 10000);
    frame.src = `${supervisor}/signed-in.html`;
    document.body.append(frame);
};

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

void signedInAs().then((account) => {
    if (account === undefined) {
        // Not known. Someone who was signed in last time most likely
        // still is, and the supervisor says so if they are not.
        if (guessedHome) connect();
        return;
    }
    if (account) {
        try {
            sessionStorage.removeItem(ENTERED_KEY);
        } catch {
            // Nothing was kept.
        }
        show("home");
        connect();
    } else {
        // Signed out since the last visit. The home page, if it was
        // started, has drawn itself and listens; a fresh load of the
        // landing page has none of it.
        show("landing");
        // The supervisor's frame was started on the guess (index.html).
        document.getElementById("iframe-supervisor")?.remove();
        if (homePage) location.reload();
        else enterIfSignedIn();
    }
});
