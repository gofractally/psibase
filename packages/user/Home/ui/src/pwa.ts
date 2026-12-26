// THE DOCK AS AN INSTALLED APP (README, "Installed as an app"). The dock is
// the one thing of a network a person installs: `home.<network>` is one
// origin, and it frames every app. This file is everything the dock does
// for that, and main.ts calls it in three places (`pwa.seen`, `pwa.rows`
// twice, `pwa.onChange`).
//
//   - the service worker (sw.ts): registered here, and WHEN A NEW BUILD
//     TAKES OVER is decided here ("a new build", below);
//   - THE LEVEL and its one offer (README, decisions 38 and 39): in a tab
//     of a browser, a quiet item at the top centre of the bar (a wide
//     window) or the first row of the network's panel (a narrow one), which
//     opens THE SHEET "Improve your experience": the installed app with how
//     to install it on this browser and device (how.ts), and the desktop
//     app with its modes; and a row in Settings that shows the same how-to;
//   - no network: the shell opens from what the worker kept and SAYS SO;
//   - the look of an app: the colour around the window follows the scheme,
//     the installed app starts where it was put away, nothing is pulled to
//     refresh;
//   - `keepStorage()`: THE ONE PLACE that asks the browser to keep what
//     this origin stores (`navigator.storage.persist()`).
//
// Remembered logins provide a choice of offline profiles. They cannot
// sign anyone in. The sealed pass store is separate.
// What is kept is the device's: the network's
// name, and the dock's own address when the app was put away (forgotten
// when the account signs out).
import { account, preferences } from "@psibase/common-lib/account";

import { brand } from "./brand";
import { downloadBlock, downloads } from "./downloads";
import { deviceNow, howTo, installing, shellKept, standalone } from "./how";
import { protocolRoute } from "./protocol-launch";
import { type Level, IMPROVE, LAST_KEY, PWA_NOTE, SESSION_KEY, WAYS_BUILD, canInstall, fitBar, improveAt, installTitle, installedGains, keepsOf, lastOf, levelOf, onComputer, resumeAt, sheetStays, takesOverNow } from "./pwa-core";
import { localFullNode } from "./pwa-node";
import "./pwa.css";
import { offerPasses } from "./passes";
import { appOnline, offerOfflineApps } from "./offline-apps";
import { offline as profiles } from "./offline-account";
import { APP, MODES, NOT_BUILT, hereOf, networkOf, say } from "./ways-core";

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

// ---------------------------------------------------------------------
// THE INSTALLED APP STARTS WHERE IT WAS PUT AWAY. Done before the dock reads
// its address (this file is read before main.ts starts): the address is put
// right, and the dock then does what it does for any address.

const firstOfSession = store.get(SESSION_KEY, sessionStorage) === null;
store.set(SESSION_KEY, "1", sessionStorage);
{
    const to = protocolRoute(location) ?? resumeAt({ standalone: standalone(), first: firstOfSession, path: location.pathname, search: location.search, hash: location.hash, last: store.get(LAST_KEY) });
    if (to) history.replaceState(null, "", to);
}
// (`at.active`: the app the dock has in front, as it last drew itself; an address the dock frames nothing for has none.)
const putAway = () => store.set(LAST_KEY, lastOf(`${location.pathname}${location.search}${location.hash}`, at.active));
document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden") putAway();
});
window.addEventListener("pagehide", putAway);

// ---------------------------------------------------------------------
// What the dock told (main.ts `draw`), and who is told when something here changes.

let at: { who: string | null; active: string | undefined; network: string } = { who: null, active: undefined, network: location.hostname.slice(location.hostname.indexOf(".") + 1) };
const listeners = new Set<() => void>();
const changed = () => {
    drawOffer();
    drawOffline();
    for (const fn of listeners) fn();
};
/** Something of the dock's own is open or asked: nothing of this file's comes up over it. */
const busy = () => !!document.body.dataset.panel || document.getElementById("ask")?.hidden === false || document.body.dataset.device === "apart" || !!sheet?.open;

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
// THE LEVEL, AND THE ONE OFFER OF A BETTER WAY (README, decisions 38, 39).
//
// The level is how this device reaches the network: web (a tab), installed
// (the PWA), or the desktop app in a mode. The dock knows it by itself, so
// what it says of it may stand in the bar. AT THE LEVEL `web` ONLY, for
// somebody signed in, there is one offer (pwa-core.ts `improveAt`):
//   - a wide window: `#up`, a quiet item at the top centre of the bar, a
//     small triangle and "Improve your experience"; it never touches what
//     the bar holds (`fitBar`: with too little room the words go and the
//     glyph stays, under the same name);
//   - a narrow one: the first row of the network's panel, an ordinary row.
// Either opens THE SHEET, which drops from under the bar: the network (its
// name and logo), where the person is, then two cards OF ONE HEIGHT with
// their presses at the foot. "Install to Home Screen" (the device's own
// name for it, pwa-core.ts `installTitle`; "progressive web app" small
// beside it), the next step: what is gained (ways-core.ts) and HOW, shown
// for this browser and device (how.ts), with the browser's own question on
// a button where it has one, and why it has not offered where it has not.
// "Desktop app": one program, its three modes, the one that is not built
// marked so; on a computer the download for this platform from the
// network's Files (downloads.ts) and a press to how it is built, elsewhere
// a line to read. Wherever "provider" is said, who that is is said with it
// (ways-core.ts `say`).
// Nothing is kept about any of it: there is nothing to dismiss.

// The program's light mode marks every reply (`Psibase-Light`): asked once, of a file the worker never answers.
let lightSaid: string | null = null;
let localFull = false;
const level = (): Level => levelOf({ userAgent: navigator.userAgent, standalone: installing.installed(), light: lightSaid });
void fetch("/sw.js", { method: "HEAD", cache: "no-store" }).then(
    (reply) => {
        lightSaid = reply.headers.get("Psibase-Light");
        localFull = localFullNode(location.hostname, reply);
        if (lightSaid || localFull) changed();
    },
    () => undefined,
);
installing.onAccepted(() => void keepStorage());
installing.onChange(() => changed());
downloads.onChange(() => drawSheet());
/** The steps are shown in Settings. */
let how = false;

const widthNow = () => (document.body.dataset.width === "narrow" ? "narrow" : "wide");
const offer = () => localFull ? undefined : improveAt({ level: level(), width: widthNow(), who: at.who });

const SVG = "http://www.w3.org/2000/svg";
/** The offer's glyph: a small triangle with a mark in it, drawn in lines (no fill). */
const triangle = () => {
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("class", "tri");
    svg.setAttribute("aria-hidden", "true");
    const path = document.createElementNS(SVG, "path");
    path.setAttribute("d", "M12 4.5 21.5 20h-19zM12 10.5v4.5M12 17.6v.1");
    svg.append(path);
    return svg;
};

/** The glyph alone, as the bar's item: a `.btn`'s padding and the glyph. */
const UP_GLYPH = 32;
/** Puts the bar's item where it touches nothing (pwa-core.ts `fitBar`), or takes it away. */
const fitUp = () => {
    const up = document.getElementById("up");
    const top = document.getElementById("top");
    if (!up || !top) return;
    if (offer() !== "bar" || askShown()) return void (up.hidden = true);
    if (!up.firstChild) up.append(triangle(), el("span", {}, IMPROVE));
    up.hidden = false;
    // (Measured with its words, whatever it shows now.)
    up.dataset.mode = "full";
    const bar = top.getBoundingClientRect();
    const ends = [...top.querySelectorAll<HTMLElement>(".l, .slash, #here")].filter((part) => part.offsetParent !== null).map((part) => part.getBoundingClientRect().right);
    const right = top.querySelector<HTMLElement>(".r")?.getBoundingClientRect().left ?? bar.right;
    const fit = fitBar({ width: bar.width, leftEnd: Math.max(0, ...ends) - bar.left, rightStart: right - bar.left }, { full: up.offsetWidth, glyph: UP_GLYPH });
    if (!fit) return void (up.hidden = true);
    up.dataset.mode = fit.mode;
    up.style.left = `${fit.left}px`;
};
// (The bar's own parts change size when the dock draws them: a longer name, a note of a window. Fitted again then.)
if (typeof ResizeObserver === "function") {
    const watch = new ResizeObserver(() => fitUp());
    for (const part of document.querySelectorAll("#top, #top .l, #here, #top .r")) watch.observe(part);
}

let sheet: HTMLDialogElement | undefined;
/** What opened the sheet: the keyboard goes back there. */
let opener: HTMLElement | undefined;
let sheetSaid = "";
const drawSheet = () => {
    if (!sheet?.open) return;
    if (localFull) return sheet.close();
    const now = level();
    const computer = onComputer({ width: widthNow(), userAgent: navigator.userAgent, maxTouchPoints: navigator.maxTouchPoints ?? 0 });
    const example = installing.example(at.network);
    const device = deviceNow();
    const keeps = keepsOf(device);
    // (What only the worker gives, opening with no network, is said only where it holds the shell.)
    const gains = installedGains(shellKept());
    /** Who the provider is: the network's root host, as the dock knows it. */
    const host = networkOf(location.hostname);
    // (Drawn again only when it would read differently: the example goes on from where it is.)
    const says = JSON.stringify([now, computer, gains, example, installing.why(at.network) ?? null, downloads.said(), at.network, brand.logo ?? null]);
    if (says === sheetSaid) return;
    sheetSaid = says;
    const logo = brand.logo ? [el("img", { class: "up-logo", src: brand.logo, alt: "" })] : [];
    // (THE KEYBOARD STAYS WHERE IT IS when the sheet is drawn again under it: on the same thing by its id, else on Done.)
    const held = sheet.contains(document.activeElement) ? (document.activeElement as HTMLElement) : undefined;
    queueMicrotask(() => {
        if (!held || !sheet?.open || sheet.contains(document.activeElement)) return;
        ((held.id ? sheet.querySelector<HTMLElement>(`#${CSS.escape(held.id)}`) : null) ?? sheet.querySelector<HTMLElement>(".up-done"))?.focus({ preventScroll: true });
    });
    sheet.querySelector(".up")?.replaceChildren(
        el("div", { class: "up-top" }, el("h2", { id: "improve-head" }, IMPROVE), el("button", { class: "up-done", type: "button", "data-pwa": "improve-close" }, "Done")),
        el("p", { class: "up-net", id: "improve-net" }, ...logo, el("b", {}, at.network)),
        el("p", { class: "up-here", id: "improve-here" }, say(hereOf(now, device), host)),
        el(
            "div",
            { class: "up-cards" },
            el(
                "section",
                { class: "up-card first", id: "improve-installed", "aria-labelledby": "improve-installed-head" },
                ...(now === "web" ? [el("span", { class: "up-tag" }, "Next step")] : []),
                // (The title is the device's own name for it; the technical name is a quiet note beside it, never in it.)
                el("div", { class: "up-title" }, el("h3", { id: "improve-installed-head" }, installTitle(device)), el("small", { class: "up-note" }, PWA_NOTE)),
                // (THE FIRST REASON FIRST, said for this browser: what a tab forgets and the installed app keeps.)
                el("ul", { id: "improve-gains" }, el("li", { class: "up-lead" }, el("b", {}, keeps.title), " ", keeps.text), ...gains.map((gain) => el("li", gain.lesser ? { class: "up-lesser" } : {}, gain.text))),
                howTo(at.network, "h4"),
            ),
            el(
                "section",
                { class: "up-card", id: "improve-app", "aria-labelledby": "improve-app-head" },
                el("h3", { id: "improve-app-head" }, APP.title),
                el("p", {}, say(APP.brief, host)),
                ...MODES.map((mode) => el("div", { class: "up-mode", "data-mode": mode.id }, el("b", {}, mode.title), el("span", {}, say(mode.brief, host)), ...(mode.built ? [] : [el("i", {}, NOT_BUILT)]))),
                ...(computer ? [downloadBlock({ id: "improve", build: { href: WAYS_BUILD, words: APP.how } })] : [el("p", { id: "improve-elsewhere" }, el("b", {}, APP.elsewhere.lead), " ", APP.elsewhere.rest(at.network))]),
            ),
        ),
    );
};
// THE SHEET YIELDS TO THE DOCK'S OWN QUESTIONS. It is a modal dialog: everything under it takes no press. An
// approval page the dock raises (`#ask`) would sit under it, unpressable, with its minute running; so the sheet
// closes when one is raised, is not opened while one is up (the bar's item goes for that time), and closes when the
// account signs out under it (in another tab).
const askShown = () => {
    const ask = document.getElementById("ask");
    return !!ask && !ask.hidden;
};
const yieldSheet = () => {
    if (sheet?.open && !sheetStays({ who: at.who, asking: askShown() })) sheet.close();
};
{
    const ask = document.getElementById("ask");
    if (ask && typeof MutationObserver === "function")
        new MutationObserver(() => {
            yieldSheet();
            fitUp();
        }).observe(ask, { attributes: true, attributeFilter: ["hidden"] });
}
const openSheet = (from: HTMLElement | undefined) => {
    if (localFull || sheet?.open || !sheetStays({ who: at.who, asking: askShown() })) return;
    if (!sheet) {
        sheet = el("dialog", { id: "improve", "aria-labelledby": "improve-head" }, el("div", { class: "up-room" }, el("div", { class: "up" })));
        document.body.append(sheet);
        // (A press beside the sheet closes it, as beside a panel of the bar's.)
        sheet.addEventListener("click", (event) => {
            if (event.target === sheet || (event.target as Element).classList.contains("up-room")) sheet?.close();
        });
        sheet.addEventListener("close", () => {
            sheetSaid = "";
            sheet?.querySelector(".up")?.replaceChildren();
            const back = opener?.isConnected && opener.offsetParent !== null ? opener : document.getElementById("net");
            opener = undefined;
            back?.focus({ preventScroll: true });
        });
    }
    // (Opened from the row of the network's panel: the panel goes, the sheet takes its place.)
    const inPanel = !!from?.closest(".panel");
    if (inPanel) document.getElementById("scrim")?.click();
    opener = inPanel ? undefined : from;
    // (Escape, and Android's Back, close it: the browser's own, for a dialog it shows over the page. The keyboard stays inside it.)
    sheet.showModal();
    drawSheet();
    sheet.querySelector<HTMLElement>(".up-done")?.focus({ preventScroll: true });
};

/** The offer as it is now: the bar's item fitted, the sheet (if it is open) as it would now read. */
const drawOffer = () => {
    fitUp();
    drawSheet();
};

// ---------------------------------------------------------------------
// NO NETWORK. The worker opens the shell from what it kept; the node cannot
// say who is signed in, so the dock has nothing to show. That is said, over
// the stage, in place of a browser's error page ("boot"). A connection lost
// WHILE THE DOCK IS OPEN is not said here: its one sign is the dock's fuel
// bar, which loses its green when the host says it is not connected
// (main.ts `fuelLine`, host-link.ts); the pages that are open stay.

let offline: "no" | "boot" = "no";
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
const lost = async () => {
    if (offline !== "no" || (await reachable())) return;
    offline = "boot";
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
    if (appOnline()) return;
    offline = "no";
    // (The dock never started: it starts now, from the network.)
    location.reload();
};
const drawOffline = () => {
    const had = document.getElementById("pwa-offline");
    if (offline === "no") return void had?.remove();
    if (had) return;
    document.body.append(
        el(
            "section",
            { id: "pwa-offline", "data-when": "boot", role: "alert" },
            el("h1", {}, "You are offline"),
            el("p", {}),
            el("button", { class: "press quiet", type: "button", "data-pwa": "retry" }, "Try again"),
        ),
    );
    const stage = document.getElementById("pwa-offline")!;
    const selector = el("select", { id: "offline-account-selector", "aria-label": "Offline account" });
    const forget = el("button", { id: "offline-account-forget", type: "button", class: "press quiet" }, "Forget");
    const group = el("div", { id: "offline-account-choice" }, selector, forget);
    const note = el("small", { id: "offline-account-note" }, "This profile is for offline use only.");
    selector.addEventListener("change", () => {
        if (selector.value) profiles.select(selector.value.split("/"));
    });
    forget.onclick = () => {
        const { selected } = profiles.snapshot();
        if (!selected) return;
        const words = selected.length === 1
            ? `Forget @${selected[0]} and the roles reached through that login on this device?`
            : `Forget this route to @${selected.at(-1)} and roles reached through it on this device?`;
        if (window.confirm(words + " Your keys and saved app data will stay on this device.")) profiles.forget(selected);
    };
    const label = () => {
        const { paths, selected, apps } = profiles.snapshot();
        const detail = stage.querySelector("p")!;
        detail.textContent = apps.length ? "Open an app saved on this device." :
            `${at.network} is unavailable. Open an app that supports offline use while connected to save it here.`;
        group.hidden = note.hidden = !paths.length;
        note.textContent = selected ? "This profile is for offline use only." : "Choose a saved profile to see its offline apps.";
        forget.disabled = !selected;
        selector.replaceChildren();
        if (!selected) selector.append(el("option", { value: "", disabled: "" }, "Choose an offline account"));
        for (const path of paths) {
            const via = path.length > 1 ? " via @" + path.slice(0, -1).join(" → @") : "";
            selector.append(el("option", { value: path.join("/") }, "@" + path.at(-1) + via));
        }
        selector.value = selected?.join("/") ?? "";
    };
    label();
    profiles.listen(label);
    offerPasses(stage);
    offerOfflineApps(stage, () => void back());
    // The offline launchers insert before the first button in the stage.
    // Attach the selector's nested Forget button only after those inserts.
    stage.querySelector("p")!.after(group, note);
};
window.addEventListener("online", () => void back());
document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible" && offline !== "no") void back();
});
// (The node could not say who is signed in: perhaps there is no network.)
void account.ready.then((answer) => {
    if (answer === undefined) void lost();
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
        case "improve":
            return openSheet(pressed);
        case "improve-close":
            return sheet?.close();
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
        // (The downloads are listed for the account that is signed in, and asked for by nobody else: downloads.ts.)
        downloads.openAs(now.who);
        yieldSheet();
        document.body.dataset.display = standalone() ? "standalone" : "browser";
        drawOffer();
        syncLook();
    },
    /**
     * The dock's rows of this file's, for a panel the bar opens. `net` (the network's panel): on a narrow window in a
     * tab of a browser, "Improve your experience", its first row; "Update", only while a new build waits. `settings`
     * (the account's Settings): "Install to Home Screen" (the device's name for it) where this browser can, which shows how (how.ts: the same example
     * as the sheet's); in the installed app, "Reload" (it has no browser button for it).
     */
    rows(where: "net" | "settings"): Node[] {
        if (where === "net")
            return [
                ...(offer() === "row"
                    ? [el("button", { class: "item", type: "button", id: "pwa-improve", "data-pwa": "improve", "aria-haspopup": "dialog" }, el("span", { class: "tri-box" }, triangle()), el("span", { class: "name" }, IMPROVE), el("span", { class: "grow" }), el("span", { class: "dim", "aria-hidden": "true" }, "›"))]
                    : []),
                ...(update ? [row("update", `Update ${at.network}`, "A new version is ready. This page is loaded again.", { id: "pwa-update" }), el("div", { class: "rule" })] : []),
            ];
        const by = installing.way();
        const rows: Node[] = [];
        if (canInstall(by)) {
            rows.push(row("how", installTitle(deviceNow()), `${at.network} as an app of its own, a ${PWA_NOTE}: how`, { id: "pwa-install", "aria-expanded": String(how) }));
            if (how) rows.push(howTo(at.network, "h4"));
        }
        if (by === "installed") rows.push(row("reload", "Reload", `Loads ${at.network} and every open app again`, { id: "pwa-reload" }));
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
        return installing.way();
    },
    get standalone() {
        return standalone();
    },
    /** How this device reaches the network: web, installed, light, full. */
    get level() {
        return level();
    },
    /** Where the offer of a better way is now: "bar", "row", or null. */
    get improve() {
        return offer() ?? null;
    },
    /** Whether the sheet "Improve your experience" is open. */
    get sheet() {
        return !!sheet?.open;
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
