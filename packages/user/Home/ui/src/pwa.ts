// THE DOCK AS AN INSTALLED APP (README, "Installed as an app"). The dock is
// the one thing of a network a person installs: `home.<network>` is one
// origin, and it frames every app. This file is everything the dock does
// for that, and main.ts calls it in four places (`pwa.seen`, `pwa.rows`
// twice, `pwa.onChange`).
//
//   - the service worker (sw.ts): registered here, and WHEN A NEW BUILD
//     TAKES OVER is decided here ("a new build", below);
//   - the install: the browser's own question where it has one, the steps
//     where it has none (an iPhone, Safari on a Mac), a row in Settings, and
//     THE INVITATION on the landing page (README, decision 38);
//   - no network: the shell opens from what the worker kept and SAYS SO;
//   - the look of an app: the colour around the window follows the scheme,
//     the installed app starts where it was put away, nothing is pulled to
//     refresh;
//   - `keepStorage()`: THE ONE PLACE that asks the browser to keep what
//     this origin stores (`navigator.storage.persist()`).
//
// NOTHING HERE IS AN ACCOUNT'S. What is kept is the device's: when "Not now"
// was pressed on the invitation, the network's name, and the dock's own address when the app
// was put away (forgotten when the account signs out).
import { account, preferences } from "@psibase/common-lib/account";

import { type Glyph, type Kept, type Level, type Way, LAST_KEY, PWA_KEY, SESSION_KEY, WAYS_PAGE, cardDue, lastOf, levelOf, levelRow, pitchOf, readKept, resumeAt, stepsOf, takesOverNow, wayOf } from "./pwa-core";
import "./pwa.css";

type InstallQuestion = Event & { prompt(): Promise<unknown>; userChoice: Promise<{ outcome: "accepted" | "dismissed" }> };

const el = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string> = {}, ...kids: (Node | string)[]) => {
    const made = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) made.setAttribute(name, value);
    made.append(...kids);
    return made;
};
const store = {
    get: (key: string, from: Storage = localStorage) => {
        try {
            return from.getItem(key);
        } catch {
            return null;
        }
    },
    set: (key: string, value: string | null, to: Storage = localStorage) => {
        try {
            if (value === null) to.removeItem(key);
            else to.setItem(key, value);
        } catch {
            // Not kept.
        }
    },
};

const startedAt = Date.now();
const media = (query: string) => (typeof matchMedia === "function" ? matchMedia(query) : undefined);
/** Whether this is the installed app: a window of its own (Chromium, Safari's "Add to Dock"), or an iPhone's Home Screen app. */
const standalone = () => !!media("(display-mode: standalone)")?.matches || !!media("(display-mode: window-controls-overlay)")?.matches || (navigator as { standalone?: boolean }).standalone === true;

// ---------------------------------------------------------------------
// THE INSTALLED APP STARTS WHERE IT WAS PUT AWAY. Done before the dock reads
// its address (this file is read before main.ts starts): the address is put
// right, and the dock then does what it does for any address.

const firstOfSession = store.get(SESSION_KEY, sessionStorage) === null;
store.set(SESSION_KEY, "1", sessionStorage);
{
    const to = resumeAt({ standalone: standalone(), first: firstOfSession, path: location.pathname, search: location.search, hash: location.hash, last: store.get(LAST_KEY) });
    if (to) history.replaceState(null, "", to);
}
const putAway = () => store.set(LAST_KEY, lastOf(`${location.pathname}${location.search}${location.hash}`));
document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden") putAway();
});
window.addEventListener("pagehide", putAway);

// ---------------------------------------------------------------------
// What the dock told (main.ts `draw`), and who is told when something here changes.

let at: { who: string | null; active: string | undefined; network: string } = { who: null, active: undefined, network: location.hostname.slice(location.hostname.indexOf(".") + 1) };
const listeners = new Set<() => void>();
const changed = () => {
    drawCard();
    drawOffline();
    for (const fn of listeners) fn();
};
/** Something of the dock's own is open or asked: nothing of this file's comes up over it. */
const busy = () => !!document.body.dataset.panel || document.getElementById("ask")?.hidden === false || document.body.dataset.device === "apart";

// ---------------------------------------------------------------------
// KEEPING WHAT IS STORED. One call, here, for the dock's origin: after
// somebody signs in and after an install. Chromium answers by itself (yes
// for an installed app and a site that is used); Safari keeps an installed
// app's storage anyway and answers by itself; FIREFOX ASKS THE PERSON, so
// there it is only called on a press (the row in Settings).

let persisted: boolean | undefined;
const firefox = /Firefox\//.test(navigator.userAgent);
let keeping: Promise<boolean> | undefined;
export const keepStorage = (): Promise<boolean> =>
    (keeping ??= (async () => {
        try {
            const storage = navigator.storage;
            if (!storage?.persist) return (persisted = false);
            persisted = (await storage.persisted?.()) || (await storage.persist());
        } catch {
            persisted = false;
        }
        // (Asked again another time if the browser said no: it may say yes once the app is installed or used more.)
        if (!persisted) keeping = undefined;
        changed();
        return !!persisted;
    })());
void navigator.storage?.persisted?.().then(
    (yes) => {
        persisted = yes;
        if (firefox) changed();
    },
    () => undefined,
);

// ---------------------------------------------------------------------
// INSTALLING.

let question: InstallQuestion | undefined;
let installedNow = false;
/** The steps are shown in Settings (a browser with no question of its own). */
let how = false;
const way = (): Way => (installedNow ? "installed" : wayOf({ userAgent: navigator.userAgent, maxTouchPoints: navigator.maxTouchPoints ?? 0, standalone: standalone(), canPrompt: !!question }));

window.addEventListener("beforeinstallprompt", (event) => {
    // (The browser's own small banner is not shown: the dock offers it, in its own place, once.)
    event.preventDefault();
    question = event as InstallQuestion;
    changed();
});
window.addEventListener("appinstalled", () => {
    question = undefined;
    installedNow = true;
    void keepStorage();
    changed();
});
for (const query of ["(display-mode: standalone)", "(display-mode: window-controls-overlay)"]) media(query)?.addEventListener?.("change", () => changed());

// THE LEVEL (README, decision 39): web, installed, the program in light mode, the program in full mode. The program's
// light mode marks every reply (`Psibase-Light`): asked once, of a file the worker never answers.
let lightSaid: string | null = null;
const level = (): Level => levelOf({ userAgent: navigator.userAgent, standalone: installedNow || standalone(), light: lightSaid });
void fetch("/sw.js", { method: "HEAD", cache: "no-store" }).then(
    (reply) => {
        lightSaid = reply.headers.get("Psibase-Light");
        if (lightSaid) changed();
    },
    () => undefined,
);

const install = async () => {
    const ask = question;
    if (!ask) return;
    question = undefined;
    try {
        await ask.prompt();
        if ((await ask.userChoice).outcome === "accepted") void keepStorage();
    } catch {
        // The browser did not ask.
    }
    changed();
};

// THE INVITATION (README, decision 38): a card near the top of the landing page (`#pwa-card`, index.html), for
// somebody signed in whose browser can install and who is not in the installed app (pwa-core.ts `cardDue`). It says
// what is gained (`pitchOf`: only lines that are true of this browser and this build), has ONE button that asks the
// browser's own question, or the steps where the browser has none, and "Not now", which takes it away for 14 days on
// this device. The landing page a new account's welcome ends at shows it once whatever was pressed before
// (`pwa.welcomed`). The way to install stays in Settings throughout.
let kept: Kept = readKept(store.get(PWA_KEY));
/** A welcome ended at the landing page in this launch, and the invitation has not been answered since. */
let welcomed = false;
/** This build's worker keeps the shell on the device (it controls this page): what "starts at once" and "keeps itself up to date" rest on. */
const shellKept = () => !!navigator.serviceWorker?.controller;
const SVG = "http://www.w3.org/2000/svg";
const GLYPHS: Record<Glyph, string> = {
    window: "M4 6.5A2.5 2.5 0 0 1 6.5 4h11A2.5 2.5 0 0 1 20 6.5v11a2.5 2.5 0 0 1-2.5 2.5h-11A2.5 2.5 0 0 1 4 17.5zM4 9h16",
    bolt: "M13 3 5 13.5h6L10 21l9-11.5h-6z",
    key: "M14.5 10a4.5 4.5 0 1 0-4.2 4.5L12 16h2v2h2v2h3v-3l-5-5a4.5 4.5 0 0 0 .5-2zM9 9h.01",
    renew: "M19 12a7 7 0 0 1-12.5 4.3M5 12a7 7 0 0 1 12.5-4.3M17.5 4v4h-4M6.5 20v-4h4",
};
const tick = () => {
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    const path = document.createElementNS(SVG, "path");
    path.setAttribute("d", "M5 12.5l4.5 4.5L19 7.500");
    svg.append(path);
    return svg;
};
const glyph = (name: Glyph) => {
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    const path = document.createElementNS(SVG, "path");
    path.setAttribute("d", GLYPHS[name]);
    svg.append(path);
    return svg;
};
let cardSaid = "";
const drawCard = () => {
    const card = document.getElementById("pwa-card");
    if (!card) return;
    const by = way();
    const due = cardDue({ who: at.who, active: at.active, offline: offline !== "no", welcomed }, by, kept, Date.now());
    if (!due) {
        cardSaid = "";
        card.hidden = true;
        return card.replaceChildren();
    }
    const pitch = pitchOf(by, at.network, { kept: shellKept() });
    // (Drawn again only when it would read differently: a press in it is never lost to a redraw.)
    const says = JSON.stringify(pitch);
    if (says === cardSaid && !card.hidden) return;
    cardSaid = says;
    card.replaceChildren(
        el("h2", { id: "pwa-card-head" }, pitch.headline),
        el("ul", { class: "pwa-why" }, ...pitch.benefits.map((line) => el("li", {}, glyph(line.glyph), el("div", {}, el("b", {}, line.title), el("span", {}, line.text))))),
        ...(pitch.steps.length ? [el("p", { class: "pwa-how" }, "How:"), el("ol", { class: "pwa-steps" }, ...pitch.steps.map((step) => el("li", {}, step)))] : []),
        el("div", { class: "row" }, ...(pitch.install ? [el("button", { class: "press", type: "button", "data-pwa": "install" }, pitch.install)] : []), el("button", { class: "press quiet", type: "button", "data-pwa": "later" }, "Not now")),
        // (Where it is found afterwards: the network's panel, `rows("net")`. And the page that says every way in.)
        el("p", { class: "pwa-after" }, pitch.after, " ", el("a", { class: "link", href: WAYS_PAGE }, "Other ways to use it")),
    );
    card.hidden = false;
};
const later = () => {
    welcomed = false;
    kept = { later: Date.now() };
    store.set(PWA_KEY, JSON.stringify(kept));
    changed();
};

// ---------------------------------------------------------------------
// NO NETWORK. The worker opens the shell from what it kept; the node cannot
// say who is signed in, so the dock has nothing to show. That is said, over
// the stage, in place of a browser's error page ("boot"). A connection lost
// while the dock is open is said in one line under the bar ("later"); the
// pages that are open stay.

let offline: "no" | "boot" | "later" = "no";
let probing: ReturnType<typeof setTimeout> | undefined;
let probes = 0;
/** Whether the node answers: a question that is never kept and never answered by the worker. */
const reachable = async () => {
    try {
        return (await fetch("/sw.js", { method: "HEAD", cache: "no-store" })).status < 500;
    } catch {
        return false;
    }
};
const lost = async (when: "boot" | "later") => {
    if (offline !== "no" || (await reachable())) return;
    offline = when;
    probes = 0;
    changed();
    again();
};
const again = () => {
    clearTimeout(probing);
    // (Not while the dock itself is not shown: nobody is waiting, and the dock asks at once when it is shown again, below.
    // The dock is the top of its tab: here the document's own word is the answer.)
    if (offline === "no" || document.visibilityState !== "visible") return;
    probing = setTimeout(() => void back(), Math.min(30_000, 3000 * 2 ** Math.min(probes++, 4)));
};
const back = async () => {
    if (offline === "no") return;
    if (!(await reachable())) return again();
    const was = offline;
    offline = "no";
    // (The dock never started: it starts now, from the network.)
    if (was === "boot") return location.reload();
    changed();
};
const drawOffline = () => {
    const had = document.getElementById("pwa-offline");
    if (offline === "no") return void had?.remove();
    if (had?.dataset.when === offline) return;
    had?.remove();
    document.body.append(
        offline === "boot"
            ? el(
                  "section",
                  { id: "pwa-offline", "data-when": "boot", role: "alert" },
                  el("h1", {}, "You are offline"),
                  el("p", {}, `${at.network} cannot be reached from this device right now. Your apps open again when the connection is back.`),
                  el("button", { class: "press", type: "button", "data-pwa": "retry" }, "Try again"),
              )
            : el("div", { id: "pwa-offline", "data-when": "later", role: "status" }, "You are offline. What you do now may not go through."),
    );
};
window.addEventListener("offline", () => void lost("later"));
window.addEventListener("online", () => void back());
document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible" && offline !== "no") void back();
});
// (The node could not say who is signed in: perhaps there is no network.)
void account.ready.then((answer) => {
    if (answer === undefined) void lost("boot");
});

// ---------------------------------------------------------------------
// THE COLOUR AROUND THE WINDOW (the title bar of the installed app, the
// status bar of a phone) is the bar's, in the scheme in use; and the worker
// is told the network's name and the scheme, for the manifest it sends.

const META_KEY = "home.pwa.meta";
const metaOf = (name: string) => document.querySelector<HTMLMetaElement>(`meta[name="${name}"]`);
const syncLook = () => {
    const colour = getComputedStyle(document.body).backgroundColor;
    if (colour && colour !== "rgba(0, 0, 0, 0)") {
        const metas = document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]');
        // (The page carries one for each scheme of the device, for before this ran; from now on there is one, the scheme in use.)
        metas.forEach((meta, i) => {
            if (i) return meta.remove();
            meta.removeAttribute("media");
            if (meta.content !== colour) meta.content = colour;
        });
    }
    const title = metaOf("apple-mobile-web-app-title");
    if (title && title.content !== at.network) title.content = at.network;
    const meta = JSON.stringify({ name: at.network, scheme: preferences.scheme });
    if (meta === store.get(META_KEY) || !navigator.serviceWorker?.controller) return;
    store.set(META_KEY, meta);
    navigator.serviceWorker.controller.postMessage({ type: "meta", meta: JSON.parse(meta) });
};
preferences.subscribe(() => requestAnimationFrame(syncLook));

// ---------------------------------------------------------------------
// A NEW BUILD of the shell. The worker fetches it whole and waits; this page
// says when it takes over:
//   - found while the launch is young and nobody has touched anything
//     (pwa-core.ts `takesOverNow`): now. The page is loaded again, once.
//   - found later: "Update" appears in the network's panel, and the build
//     takes over on that press, or at the next launch (it is waiting when
//     this page starts: taken at once, before anything is drawn).
// So the shell a person sees is at most one launch behind the network, and
// then only while they were already using it. The network's shared scripts
// and every app's frame are never the worker's: they are as new as the
// network on every load.

let update: ServiceWorker | "elsewhere" | undefined;
let reloading = false;
/** This page is already of a newer build than the worker that controls it (sw.ts `newer`): when that build's worker takes over, nothing has to be loaded again. */
let ahead = false;
/** How long a worker that was told to take over is waited for. The browser lets it only when the old one has nothing in hand; after this the page goes on, and is not loaded again under anybody later. */
const TAKE_OVER_WAIT_MS = 4000;
let touched = false;
for (const type of ["pointerdown", "keydown", "blur"] as const) window.addEventListener(type, () => (touched = true), { capture: true, passive: true });
const CHECK_EVERY_MS = 15 * 60_000;
let checkedAt = 0;
let registration: ServiceWorkerRegistration | undefined;
const check = () => {
    if (!registration || Date.now() - checkedAt < 5000) return;
    checkedAt = Date.now();
    registration.update().catch(() => undefined);
};
const takeOver = (worker: ServiceWorker) => {
    reloading = true;
    worker.postMessage({ type: "skip-waiting" });
    setTimeout(() => {
        // (A page that is the new build's already has nothing to say: sw.ts `newer`.)
        if (!reloading || ahead) return void (reloading = false);
        // It did not take over in time: said as an update that waits, and taken when the browser lets it.
        reloading = false;
        update = worker;
        changed();
    }, TAKE_OVER_WAIT_MS);
};
const ready = (worker: ServiceWorker, atStart: boolean) => {
    if (atStart || takesOverNow({ sinceStart: Date.now() - startedAt, touched, search: location.search, busy: busy() })) return takeOver(worker);
    update = worker;
    changed();
};
const applyUpdate = () => {
    if (update === "elsewhere" || !update) return location.reload();
    // (If the worker cannot take over yet, the page is loaded again all the same: a new load gets the new build's page
    // from the worker that is there, sw.ts `newer`.)
    update.postMessage({ type: "skip-waiting" });
    reloading = true;
    setTimeout(() => location.reload(), 1500);
};

/** Whether this build has a worker. Off (`HOME_WORKER=off`): none is registered, and one in place is asked to look for its replacement, which removes it (sw-kill.js). */
declare const __HOME_WORKER__: boolean;
const WORKER = typeof __HOME_WORKER__ === "undefined" || __HOME_WORKER__;
if (import.meta.env.PROD && !WORKER && "serviceWorker" in navigator)
    void (async () => {
        // (Not left to the browser's timing: this page is the build with no worker, so whatever worker is registered is
        // removed here, with what it kept. The page goes on as it is; nothing is loaded again.)
        const made = await navigator.serviceWorker.getRegistration("/");
        if (!made) return;
        // (The browser is also asked to fetch `/sw.js` anew, which is sw-kill.js; not waited for.)
        void made.update().catch(() => undefined);
        await made.unregister();
        for (const name of await caches.keys()) if (name.startsWith("home-")) await caches.delete(name);
    })().catch(() => undefined);

if (import.meta.env.PROD && WORKER && "serviceWorker" in navigator) {
    const workers = navigator.serviceWorker;
    const had = !!workers.controller;
    workers.addEventListener("controllerchange", () => {
        // (This page is the new build's already: its worker took over, and that is all.)
        if (ahead) {
            ahead = false;
            reloading = false;
            update = undefined;
            return changed();
        }
        if (reloading) return location.reload();
        // (The first worker of this browser took the page on: nothing changed for the person.)
        if (!had) return void syncLook();
        // A NEW BUILD TOOK OVER WITHOUT THIS PAGE'S WORD: another window of the dock said so, or the browser did it
        // itself between two pages (a waiting worker takes over when no page is left, which a reload passes
        // through). This page is then the old build's under the new worker. While the launch is young and nobody has
        // touched anything it is loaded again at once; otherwise when the person says ("Update").
        if (takesOverNow({ sinceStart: Date.now() - startedAt, touched, search: location.search, busy: busy() })) return location.reload();
        update = "elsewhere";
        changed();
    });
    workers.addEventListener("message", (event: MessageEvent) => {
        // (The manifest the worker sends now carries the name: the browser is made to read it again.)
        const told = event.data as { type?: unknown; yes?: unknown } | null;
        if (told?.type === "ahead" && told.yes === true) ahead = true;
        if (told?.type !== "meta-kept") return;
        const link = document.querySelector<HTMLLinkElement>('link[rel="manifest"]');
        if (link) link.href = `/manifest.webmanifest?m=${Date.now().toString(36)}`;
    });
    void workers.register("/sw.js", { scope: "/", updateViaCache: "none" }).then(
        (made) => {
            registration = made;
            // (Whether this page is a newer build's than the worker that controls it; asked before anything is decided.)
            workers.controller?.postMessage({ type: "ahead" });
            // A build that was fetched during the last visit: it takes over before anything else happens. (Not while an
            // address carries something to be read once: then at the next launch, or on "Update".)
            if (made.waiting && workers.controller) ready(made.waiting, !location.search);
            made.addEventListener("updatefound", () => {
                const next = made.installing;
                next?.addEventListener("statechange", () => {
                    if (next.state === "installed" && workers.controller) ready(next, false);
                });
            });
            check();
            syncLook();
        },
        (e: unknown) => console.debug("dock: no service worker:", e instanceof Error ? e.message : e),
    );
    document.addEventListener("visibilitychange", () => {
        if (document.visibilityState === "visible" && Date.now() - checkedAt > CHECK_EVERY_MS) check();
    });
    window.addEventListener("online", check);
}

// ---------------------------------------------------------------------
// BACK CLOSES WHAT THE BAR OPENED. An installed app has no browser around
// it, and on Android its Back button is the one way back there is: with a
// panel of the bar's open, Back closes the panel and goes nowhere (the
// browser's own `CloseWatcher`, where it has one: nothing is added to the
// tab's history, which the apps' frames share). Without a panel, Back and
// Forward move between the dock's places, as they always did (main.ts
// `popstate`). An iPhone has no Back button, and its edge swipe cannot be
// asked about: there a panel is closed by a press beside it.

type Watcher = { onclose: (() => void) | null; destroy(): void };
let watcher: Watcher | undefined;
const watchPanel = () => {
    const open = !!document.body.dataset.panel;
    if (open === !!watcher) return;
    if (!open) {
        watcher?.destroy();
        return void (watcher = undefined);
    }
    const Make = (window as unknown as { CloseWatcher?: new () => Watcher }).CloseWatcher;
    if (!Make) return;
    try {
        const made = new Make();
        made.onclose = () => {
            watcher = undefined;
            if (document.body.dataset.panel) document.getElementById("scrim")?.click();
        };
        watcher = made;
    } catch {
        // The browser makes none now: the panel is closed as before.
    }
};
new MutationObserver(watchPanel).observe(document.body, { attributes: true, attributeFilter: ["data-panel"] });

// ---------------------------------------------------------------------
// The account: storage is asked to be kept once somebody is signed in; what
// was kept for the next launch is forgotten when they sign out.

let was: string | null | undefined;
account.on("change", (who) => {
    if (who && !firefox) void keepStorage();
    if (!who && was) store.set(LAST_KEY, null);
    was = who;
});

document.addEventListener("click", (event) => {
    const pressed = (event.target as Element).closest<HTMLElement>("[data-pwa]");
    switch (pressed?.dataset.pwa) {
        case "install":
            return void install();
        case "later":
            return later();
        case "how":
            how = !how;
            return changed();
        case "persist":
            return void keepStorage();
        case "update":
            return applyUpdate();
        case "reload":
            return location.reload();
        case "retry":
            return void back();
    }
});

const row = (act: string, title: string, about: string, attrs: Record<string, string> = {}) => el("button", { class: "item", type: "button", "data-pwa": act, ...attrs }, el("div", {}, title, el("small", {}, about)));

export const pwa = {
    /** The dock drew itself: who is signed in, which app is in front, the network's name as the bar has it. */
    seen(now: { who: string | null; active: string | undefined; network: string }) {
        at = now;
        document.body.dataset.display = standalone() ? "standalone" : "browser";
        drawCard();
        syncLook();
    },
    /** A new account's welcome ended at the landing page: the invitation to install is shown there once, whatever was pressed on this device before. */
    welcomed() {
        welcomed = true;
        drawCard();
    },
    /**
     * The dock's rows of this file's, for a panel the bar opens. `net` (the network's panel): "Update", only while a
     * new build waits. `settings` (the account's Settings): how to install on this device where it is not installed;
     * in the installed app, "Reload" (it has no browser button for it).
     */
    rows(where: "net" | "settings"): Node[] {
        if (where === "net") {
            // THE LEVEL, always there: where installing is found after "Not now", and the next step up from wherever this is.
            const now = levelRow(level(), at.network, way(), { kept: shellKept() });
            const said = el(
                "section",
                { id: "pwa-level", "data-level": now.level, "aria-label": "How you are using this network" },
                el("b", {}, ...(now.mark ? [tick()] : []), now.title),
                ...(now.line ? [el("small", {}, now.line)] : []),
                ...(now.install || now.link
                    ? [
                          el(
                              "div",
                              { class: "row" },
                              ...(now.install ? [el("button", { class: "press", type: "button", id: "pwa-level-install", "data-pwa": now.install.act, ...(now.install.act === "how" ? { "aria-expanded": String(how) } : {}) }, now.install.label)] : []),
                              ...(now.link ? [el("a", { class: now.level === "web" ? "press quiet" : "link", id: "pwa-level-more", href: now.link.href }, now.link.label)] : []),
                          ),
                      ]
                    : []),
                ...(how && now.steps.length ? [el("ol", { class: "pwa-steps" }, ...now.steps.map((step) => el("li", {}, step)))] : []),
            );
            return [...(update ? [row("update", `Update ${at.network}`, "A new version is ready. This page is loaded again.", { id: "pwa-update" })] : []), said, el("div", { class: "rule" })];
        }
        const how_ = way();
        const rows: Node[] = [];
        if (how_ === "prompt") rows.push(row("install", `Install ${at.network}`, "As an app of its own on this device", { id: "pwa-install" }));
        if (how_ === "ios" || how_ === "mac-safari") {
            rows.push(row("how", how_ === "ios" ? "Add to Home Screen" : "Add to Dock", `How to install ${at.network} on this device`, { id: "pwa-install", "aria-expanded": String(how) }));
            if (how) rows.push(el("ol", { class: "pwa-steps" }, ...stepsOf(how_, at.network).map((step) => el("li", {}, step))));
        }
        if (how_ === "installed") rows.push(row("reload", "Reload", `Loads ${at.network} and every open app again`, { id: "pwa-reload" }));
        if (firefox && persisted === false) rows.push(row("persist", "Keep what is stored here", "Asks the browser not to clear this device's copy by itself", { id: "pwa-persist" }));
        return rows.length ? [...rows, el("div", { class: "rule" })] : [];
    },
    /** `fn` is called when a row of this file's would now read differently. */
    onChange(fn: () => void) {
        listeners.add(fn);
    },
    keepStorage,
};

// For a test, and for anybody looking.
(window as unknown as { __home_pwa: object }).__home_pwa = {
    get way() {
        return way();
    },
    get standalone() {
        return standalone();
    },
    /** How this device reaches the network: web, installed, light, full. */
    get level() {
        return level();
    },
    /** When "Not now" was pressed on the invitation (ms), or null. */
    get later() {
        return kept.later ?? null;
    },
    /** Whether the invitation is on the landing page now. */
    get card() {
        return document.getElementById("pwa-card")?.hidden === false;
    },
    get offline() {
        return offline;
    },
    get update() {
        return update ? (update === "elsewhere" ? "elsewhere" : "waiting") : null;
    },
    get persisted() {
        return persisted ?? null;
    },
    /** Whether Back would close a panel of the bar's now. */
    get backCloses() {
        return !!watcher;
    },
    /** Asks the node now whether there is a new build. */
    check() {
        checkedAt = 0;
        check();
    },
};
