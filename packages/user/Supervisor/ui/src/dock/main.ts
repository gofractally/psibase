// THE DOCK (gofractally/psibase#2444): one top-level page of
// the network's own, at `home.<network>`, that carries the account, the
// list of apps and the open apps, and runs each app's page in a frame
// beside itself, at `/@<app>/<the app's part of the address>`.
//
// WHAT THIS PAGE HOLDS: a session, as any app's page does (the node's
// cookie for this host, which the page cannot read; `/common/whoami` says
// whose). No key and no token: signing in, switching and signing out are
// the network's own rounds (the account module), made at the top.
//
// THE DOCK DOES ALL THE MESSAGE PASSING FOR THE APPS IT SHOWS. It holds the
// one frame of the supervisor's host, and each app's page speaks to its own
// plugin through the dock (carry.ts). NOBODY NAVIGATES HERE: when another
// app's plugin needs the person's decision, the supervisor says whose, and
// the dock puts THAT APP'S OWN approval page on top of the app that asked
// and takes it away when it is decided ("asking", below). The dock draws
// the frame around that page and the app's name over it; it never draws
// the question.
//
// WHAT A FRAME MAY SAY, and all of it: its height, its route and title,
// "open app X", "open this address in a tab of its own", "the person
// wants to sign in / switch / manage / sign out", who its own host
// says is signed in, and "a page of another network, please" ("another
// network", below). A frame is known by THE
// WINDOW THIS PAGE CREATED and by the ORIGIN the browser reports for the
// message, never by what the message says; a route is the app's own path
// or nothing; a title is shown cut short. Everything else is ignored.
import { withDockReturn } from "@psibase/common-lib/account";
import { isClientPluginRequest } from "@psibase/common-lib/messaging";

// (The one list of what each app is called: read as text, as it is written.)
import names from "../../../../../../rust/psibase_client_plugin/apps.txt?raw";

import { makeCore } from "../core";
import { DOCK_APP } from "../host/origin";

import { type Desk, type Named, ICONS_KEY, MAX_ROUTE, STORE_KEY, address, appsOf, deskOf, dockAddress, parseHash, isIcon, readIcons, whyNotShown, isApp, isRoute, opened, originOf, parse, read, said, widthClass } from "./desk";
import "./dock.css";

/** A page the dock made a frame for: a number of the dock's own for that frame. */
type PageId = number;
/** The plugin of `app` needs the person's decision on its request `request`; `asker` is the page whose call waits, `channel` the core's key for that call's channel. */
type Asked = { app: string; request: string; asker: PageId; askerApp: string; channel: string };

// THIS PAGE IS THE DOCK'S ENTRY TO THE SUPERVISOR'S CORE (../core.ts; SESSION-MODEL.md, Part E). It runs only as
// the TOP window: in any frame it does nothing at all.
const TOP = window.top === window;
/** The account the dock's own entry is kept under (../host/origin.ts `DOCK_APP`, which says the gap in it). Who that is entered as is the account for every app here. */
const DOCK_ENTRY = DOCK_APP;
import type { OpenedWindow } from "./opener";
import { type Outside, outsideAddress } from "./outside";

/**
 * The apps the dock may show and what each is called: the one list every client reads (the landing page, the
 * Terminal and clpsi read the same file), so a person reads the same name everywhere. Which of them this network
 * HAS is asked of the network (`readApps`).
 */
const CANDIDATES: readonly Named[] = appsOf(names);
type App = (typeof CANDIDATES)[number];

const here = { protocol: location.protocol, host: location.host };
/** The network's name, where it has one (asked of the supervisor once somebody is signed in). */
let networkName: string | undefined;
/** The network's host, without the port: what the header shows where the network has no name. */
const NETWORK = location.hostname.slice(location.hostname.indexOf(".") + 1);
const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

// ---------------------------------------------------------------------
// What is kept.

const stored = read(localStorage.getItem(STORE_KEY));
const save = () => {
    try {
        localStorage.setItem(STORE_KEY, JSON.stringify(stored));
    } catch {
        // Not kept.
    }
};

/** Who is signed in to the dock: every frame is this account's. */
let who: string | null = null;
let desk: Desk = { open: [], routes: {}, side: "left" };
/** The apps installed on this network, of the candidates. */
let apps: App[] = [];
/** Whether the network has answered which apps it has (an empty list is then "none", not "not known yet"). */
let appsRead = false;
/** The app in front; undefined: the desktop. */
let active: string | undefined;
/** Whether `app` is one of this network's apps the dock lists. The dock frames no other account's site, whatever its address names. */
const isListed = (app: string) => apps.some((a) => a.app === app);
/** An address that names an account that is not one of the dock's apps: said in a line, with no frame. */
let stray: { app: string; path: string } | undefined;
/** What the address asked for before the network's apps were known. */
let pending: { app: string; path: string | undefined; push: boolean } | undefined;
/** How long the approval page that was just put on top takes no press: a press already on its way is not its answer. */
const ASK_HOLD_MS = 1200;
/** app → its frame, for the account signed in. */
const frames = new Map<string, HTMLIFrameElement>();
/**
 * EVERY frame of an app's page the dock made, by a number of the dock's own: an app's page on the stage, and an
 * app's approval page on top of another (`asked`: what it was put up for). A message is taken from a window that
 * is one of these, at that app's origin, and from no other.
 */
type Shown = { app: string; frame: HTMLIFrameElement; asked?: Asked };
const pages = new Map<PageId, Shown>();
let nextPage = 1;
const pageOfFrame = (frame: HTMLIFrameElement) => [...pages].find(([, shown]) => shown.frame === frame)?.[0];
const forget = (frame: HTMLIFrameElement | undefined) => {
    const id = frame && pageOfFrame(frame);
    if (id === undefined) return;
    const gone = frame?.contentWindow;
    if (gone) core?.gone(gone);
    pages.delete(id);
};
/** app → what the app last said of itself. */
const titles = new Map<string, string>();
/** app → how tall the app's page last said it is (see "height", below). */
const heights = new Map<string, number>();
/** app → who the app's own host says it is entered as, where it differs from the dock's account. */
const others = new Map<string, string | null>();
/** The apps whose page, in its frame, has said hello since it last loaded. */
const greeted = new Map<string, number>();
/**
 * How long a frame's document may be loaded without a word before the dock says the app is not open as this
 * account. A host that has no session for the visitor answers a page load by sending it to the sign-in page,
 * which no frame may show: the frame is then an empty box that says nothing, and this is how the dock knows.
 */
const HELLO_WAIT_MS = 2500;

/**
 * The apps the person went through the "open as" round for, in this tab: if one still does not show after it, the
 * round was not what it lacked (desk.ts `whyNotShown`). Forgotten when the app's page says hello.
 */
const ENTERED_KEY = "home.entered.v1";
const enteredList = (): string[] => {
    try {
        const kept = JSON.parse(sessionStorage.getItem(ENTERED_KEY) ?? "[]") as unknown;
        return Array.isArray(kept) ? kept.filter(isApp) : [];
    } catch {
        return [];
    }
};
const enteredHere = (app: string) => enteredList().includes(app);
const noteEntered = (app: string, entered: boolean) => {
    try {
        sessionStorage.setItem(ENTERED_KEY, JSON.stringify(entered ? [...new Set([...enteredList(), app])] : enteredList().filter((a) => a !== app)));
    } catch {
        // Not kept: the note's button is shown again.
    }
};

/** A tab of its own for an ordinary web address; the new page gets no hold on this one. */
const ownTab = (href: string) => {
    try {
        const to = new URL(href);
        if (to.protocol === "https:" || to.protocol === location.protocol) window.open(to.href, "_blank", "noopener,noreferrer");
    } catch {
        // Not an address.
    }
};

const appOf = (name: string) => apps.find((a) => a.app === name) ?? CANDIDATES.find((a) => a.app === name);

// ---------------------------------------------------------------------
// The apps of this network: asked of the landing page's own service
// (`installed`: the account's site has a front page), THROUGH THIS PAGE'S
// OWN HOST (`/proxy/www/...`): a page does not ask another app's host
// (gofractally/psibase#2328), and the node refuses one that does.

const readApps = async (): Promise<App[]> => {
    const fields = CANDIDATES.map((c, i) => ` a${i}: installed(account: "${c.app}")`).join("");
    const reply = await fetch("/proxy/www/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `query {${fields} }` });
    const answer = (await reply.json()) as { data?: Record<string, unknown> };
    // ONE QUESTION, and nothing is asked for that may not be there: `installed` says whether the account's site has
    // a front page, in `sites` or kept in Files (packages/user/Www/service). The dock does not probe an app's host
    // for its page: an app without one would answer 404, which a browser writes to its console as an error.
    return CANDIDATES.filter((_, i) => answer.data?.[`a${i}`] === true);
};

// ---------------------------------------------------------------------
// Frames.

const frameFor = (app: string, path: string): HTMLIFrameElement => {
    const had = frames.get(app);
    if (had) return had;
    const frame = document.createElement("iframe");
    // The app keeps its own origin (and with it its own session and storage); it cannot navigate this tab or open
    // windows. Downloads are the file store's.
    frame.setAttribute("sandbox", "allow-scripts allow-same-origin allow-forms allow-downloads");
    frame.setAttribute("allow", "clipboard-write");
    frame.dataset.app = app;
    frame.title = appOf(app)?.name ?? app;
    frame.src = `${originOf(app, here)}${path}`;
    pages.set(nextPage++, { app, frame });
    frame.addEventListener("load", () => {
        // (A page says hello as its script starts, which is BEFORE its `load`: a hello just heard is this document's.)
        const loadedAt = Date.now();
        setTimeout(() => {
            if (frames.get(app) !== frame || (greeted.get(app) ?? 0) > loadedAt - 10_000 || others.has(app)) return;
            others.set(app, null);
            if (app === active) draw();
        }, HELLO_WAIT_MS);
    });
    $("stage").append(frame);
    frames.set(app, frame);
    return frame;
};

const pageOfWindow = (source: MessageEventSource | null): (Shown & { id: PageId }) | undefined => {
    for (const [id, shown] of pages) if (shown.frame.contentWindow === source) return { id, ...shown };
    return undefined;
};

const tell = (app: string, message: object) => frames.get(app)?.contentWindow?.postMessage({ dock: 1, ...message }, originOf(app, here));

/**
 * THE CORE, in this page: the same one the headless frame has under an app's own page. An app's frame here speaks
 * to its parent, which is this page; what it asks is handed to the core as that app's own page's request, by the
 * window this page made for it and the origin the browser reports. The dock names no app to the core.
 */
const core = TOP
    ? makeCore({
          docked: true,
          // What the core asks this page to draw: another app's approval page on top of the page that asked, or to take it down.
          present: (key, payload) => {
              const origin = key.slice(0, key.indexOf(" "));
              const asker = [...pages].find(([, shown]) => !shown.asked && originOf(shown.app, here) === origin);
              if (payload.kind === "dock-dismiss") {
                  if (asking && asking.app === payload.app && asking.request === payload.request) endAsking(false);
                  return;
              }
              if (!asker) return void core?.undecided(key, payload.app, payload.request);
              ask({ app: payload.app, request: payload.request, asker: asker[0], askerApp: asker[1].app, channel: key });
          },
      })
    : undefined;
const undecided = (asked: Asked) => core?.undecided(asked.channel, asked.app, asked.request);

const unloadAll = () => {
    endAsking(false);
    closeOutside();
    for (const frame of frames.values()) {
        forget(frame);
        frame.remove();
    }
    frames.clear();
    titles.clear();
    heights.clear();
    others.clear();
    greeted.clear();
};

// ---------------------------------------------------------------------
// Showing.

/** Shows `app` at `path` (its last route if none is given). `push`: a new entry in the tab's history. */
const show = (app: string, path: string | undefined, push: boolean) => {
    if (!who || !isApp(app)) return;
    // Which apps this network has is not known yet: shown when it is.
    if (!appsRead) return void (pending = { app, path, push });
    const route = path ?? desk.routes[app] ?? "/";
    // ONLY AN APP IN THE DOCK'S LIST IS SHOWN. Any other account's site named by an address gets a line saying so
    // and a link to a tab of its own: no frame, nothing told, nothing kept.
    if (!isListed(app)) {
        stray = { app, path: route };
        active = undefined;
        document.body.classList.remove("drawer");
        drawDesktop();
        return draw();
    }
    stray = undefined;
    active = app;
    const url = dockAddress(app, route);
    if (push && url !== `${location.pathname}${location.hash}`) history.pushState(null, "", url);
    document.body.classList.remove("drawer");
    opened(desk, app, route);
    save();
    if (frames.has(app)) {
        // Loaded already and asked for another place: the app is told, and goes there itself.
        if (path !== undefined) tell(app, { type: "route", path });
        return draw();
    }
    // THE ENTRY CHECK: an app's page is put in a frame here ONLY IF THAT APP IS ENTERED AS THE DOCK'S ACCOUNT, by this
    // origin's own record, read now. Entered as nobody or as somebody else: no page, and the note with its one
    // round. So no app runs here, is told who is signed in, or has anything signed, for an account that did not
    // enter it.
    const as = who;
    draw();
    void (core?.enteredAs(app) ?? Promise.resolve("")).then((entered) => {
        if (who !== as || active !== app || frames.has(app)) return;
        if (entered === as) {
            others.delete(app);
            frameFor(app, desk.routes[app] ?? route);
        } else others.set(app, entered || null);
        draw();
    });
};

const showDesktop = (push: boolean) => {
    active = undefined;
    if (stray) {
        stray = undefined;
        drawDesktop();
    }
    if (push && location.hash !== "") history.pushState(null, "", dockAddress());
    document.body.classList.remove("drawer");
    draw();
};

// ---------------------------------------------------------------------
// Drawing. Everything here is the dock's own words, or an app's cut short and set as text.

const el = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string> = {}, ...kids: (Node | string)[]) => {
    const made = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) made.setAttribute(name, value);
    made.append(...kids);
    return made;
};

/** The icons the apps' own pages told the dock (desk.ts `isIcon`), kept for the next visit. */
const icons = readIcons(localStorage.getItem(ICONS_KEY));

/** An app's own icon where its page told one; otherwise the first letter of its name on a colour made from its account. */
const mark = (name: string, label: string, cls = "mark") => {
    const icon = cls === "mark" ? icons[name] : undefined;
    if (icon) {
        const image = el("img", { class: "mark icon", alt: "", "aria-hidden": "true" });
        image.src = icon;
        return image;
    }
    let hue = 0;
    for (const c of name) hue = (hue * 31 + c.charCodeAt(0)) % 360;
    const made = el("span", { class: cls, "aria-hidden": "true" }, label.charAt(0).toUpperCase());
    made.style.setProperty("--h", String(hue));
    return made;
};

const dockItem = (app: string) => {
    const known = appOf(app);
    const name = known?.name ?? app;
    const open = frames.has(app);
    return el("button", { class: `item${app === active ? " on" : ""}${open ? " open" : ""}`, "data-open": app, title: known?.about ?? name }, mark(app, name), el("span", { class: "label" }, name));
};

const draw = () => {
    const width = widthClass(window.innerWidth);
    document.body.dataset.side = width === "narrow" ? "bottom" : "left";
    document.body.dataset.width = width;
    document.body.dataset.signed = who ? "in" : "out";
    document.body.dataset.view = active ? "app" : "desktop";

    // The header: where this is, and who is signed in (one account for every app here).
    $("brand").textContent = networkName ?? NETWORK;
    $("me").replaceChildren(mark(who ?? "?", who ?? "?", "avatar"), el("span", { class: "label" }, who ?? "Sign in"));
    $("me").title = who ? `Signed in as ${who}` : "Sign in";

    // The dock: Home, then every app this network has. An app that is not installed is not listed.
    const home = el("button", { class: `item desktop${active ? "" : " on"}`, "data-do": "desktop", title: "All your apps" }, el("span", { class: "mark plain", "aria-hidden": "true" }, "⌂"), el("span", { class: "label" }, "Home"));
    // (Only the network's apps: an app that is not in the list has no entry, whatever was kept from before.)
    const listed = apps.map((a) => a.app);
    $("dock").replaceChildren(home, el("div", { class: "sep" }), ...listed.map(dockItem));

    // Narrow: a bar along the bottom with the first apps, and the rest in the drawer (the dock itself).
    const more = el("button", { class: "item", "data-do": "drawer", title: "More" }, el("span", { class: "mark plain", "aria-hidden": "true" }, "☰"), el("span", { class: "label" }, "More"));
    $("foot").replaceChildren(home.cloneNode(true), ...listed.slice(0, 3).map((app) => dockItem(app)), more);

    for (const [app, frame] of frames) frame.classList.toggle("on", app === active);
    $("desktop").hidden = !!active || !who;
    $("tiles").hidden = !!stray;
    $("welcome").hidden = !!who;

    const known = active ? appOf(active) : undefined;
    const title = active ? titles.get(active) : undefined;
    document.title = active ? `${known?.name ?? active}${title ? `: ${title}` : ""}` : "Home";
    // What is on top of an app belongs to that app's place on the stage: shown only while it is in front.
    $("ask").hidden = !asking || asking.askerApp !== active;
    drawBar();
    $("bar").hidden = !wanted || wanted.app !== active;

    // An app whose own host is entered as somebody else (or nobody): said by the dock, over the app.
    const note = $("note");
    const other = active !== undefined && others.has(active) ? others.get(active) : undefined;
    note.hidden = other === undefined;
    if (other !== undefined && active) {
        const name = known?.name ?? active;
        note.replaceChildren(
            el("p", {}, other ? `${name} is signed in as ${other} here, not as ${who}.` : `${name} has not been opened as ${who} on this device yet.`),
            el("p", { class: "hint" }, `You confirm once for each app. You come straight back here.`),
            el("button", { class: "press", "data-do": "connect" }, `Open ${name} as ${who}`),
        );
        // THE APP'S HOST REFUSED THE DOCK, because this browser does not say which page asks (desk.ts `whyNotShown`):
        // said in words, with the one thing that works. No button that leads back to the same thing.
        const why = other === null ? whyNotShown({ saidWhoAsked: $<HTMLIFrameElement>("opener").contentWindow?.saidWhoAsked, entered: enteredHere(active) }) : "not-opened";
        if (why !== "not-opened")
            note.replaceChildren(
                el("p", {}, why === "no-referer" ? `Your browser is set not to tell sites where a request comes from, so ${name} cannot open here.` : `${name} cannot open inside this page.`),
                el("a", { class: "press", href: `${originOf(active, here)}${desk.routes[active] ?? "/"}`, target: "_blank", rel: "noopener" }, `Open ${name} in its own tab`),
            );
    }
};

const drawDesktop = () => {
    $("hello").textContent = who ? "Your apps" : "";
    $("lead").textContent = !who ? "" : apps.length ? "Choose an app to open it. Apps you open stay in the list on the left, so you can go back and forth." : appsRead ? "This network has no apps yet." : "";
    if (who && trouble) $("lead").textContent = "This browser is signed in to the network as somebody else than this page shows. Load the page again.";
    // AN ADDRESS THAT NAMES AN ACCOUNT THAT IS NOT ONE OF THE APPS HERE: said, with a link to a tab of its own. Its
    // site is not shown in this page and is told nothing.
    if (who && stray)
        $("lead").replaceChildren(
            el("span", { id: "stray" }, `"${stray.app}" is not one of the apps here. `),
            el("a", { id: "stray-open", href: `${originOf(stray.app, here)}${stray.path}`, target: "_blank", rel: "noopener noreferrer" }, `Open ${stray.app}.${NETWORK} in its own tab`),
        );
    $("tiles").replaceChildren(
        ...apps.map((app) =>
            el(
                "a",
                { class: "tile", href: dockAddress(app.app, desk.routes[app.app] ?? "/"), "data-open": app.app },
                el("div", { class: "tile-head" }, mark(app.app, app.name), el("div", {}, el("h3", {}, app.name))),
                el("p", { class: "about" }, app.about),
                el("span", { class: "tile-state" }, desk.open.includes(app.app) ? "Open" : ""),
            ),
        ),
    );
};

// ---------------------------------------------------------------------
// Sheets: the account, the settings.

const sheet = (...kids: (Node | string)[]) => {
    $("sheet").replaceChildren(...kids);
    $("veil").classList.toggle("on", kids.length > 0);
};

// THE DOCK'S OWN ROUNDS. The dock's account is who the dock's entry (`DOCK_ENTRY`) is entered as, a record of this
// origin; signing in, switching and signing out are the sign-in page's, a page of this same origin, asked for that
// entry. The round ends at `home`'s host, whose page sends the tab back here: the known gap said at `DOCK_APP`.
/** Where the round comes back to, as a path at the dock's entry's host: the app in front and its route. */
const backPath = () => (active ? address(active, desk.routes[active] ?? "/") : "/");
const round = (params: Record<string, string>, path = backPath()) => location.assign(`/sign-in.html?${new URLSearchParams({ ...params, app: DOCK_ENTRY, path, asked: "1" })}`);
const account = {
    signIn: () => round({}),
    switchTo: (name?: string) => round(name ? { step: "account", switch: name } : { step: "account" }, "/"),
    manage: () => round({ step: "manage" }),
    signOut: () => round({ step: "account", intent: "guest" }, "/"),
};

const accountSheet = () => {
    if (!who) return void account.signIn();
    // (The accounts to switch among are the sign-in page's to list: "Another account" goes there.)
    const list: string[] = [];
    sheet(
        el("h2", {}, "Account"),
        el("div", { class: "pick cur" }, mark(who, who, "avatar"), el("span", {}, el("b", {}, who), el("small", {}, "Signed in, for every app here"))),
        ...list.map((name) => el("button", { class: "pick", "data-switch": name }, mark(name, name, "avatar"), el("span", {}, el("b", {}, name), el("small", {}, "Switch to this account")))),
        el("button", { class: "pick", "data-do": "switch" }, el("span", { class: "avatar plain" }, "+"), el("span", {}, el("b", {}, "Another account"), el("small", {}, "Sign in or make one with a passkey"))),
        el("div", { class: "row" }, el("button", { class: "press quiet", "data-do": "manage" }, "Keys and security"), el("button", { class: "press quiet", "data-do": "sign-out" }, "Sign out")),
        el("p", { class: "hint" }, "You are signed in once, for every app. Each account keeps its own open apps."),
    );
};

// ---------------------------------------------------------------------
// Input.

document.addEventListener("click", (event) => {
    const target = event.target as Element;
    if (target.id === "veil") return sheet();
    if (target.id === "shade") return void document.body.classList.remove("drawer");
    const t = target.closest<HTMLElement>("[data-open],[data-do],[data-switch]");
    if (!t) return;
    if (t.dataset.open) {
        // A tile is a link (it can be opened in another tab); a plain press stays here.
        if ((event as MouseEvent).metaKey || (event as MouseEvent).ctrlKey || (event as MouseEvent).shiftKey) return;
        event.preventDefault();
        sheet();
        return show(t.dataset.open, undefined, true);
    }
    if (t.dataset.switch) return void account.switchTo(t.dataset.switch);
    switch (t.dataset.do) {
        case "desktop":
            drawDesktop();
            return showDesktop(true);
        case "account":
            return accountSheet();
        case "ask-close":
            return endAsking(true);
        case "ask-connect":
            // The approval page's app has no session on this device yet: entered at the top, as any app is.
            if (asking && who) {
                const to = `/sign-in.html?${new URLSearchParams({ asked: "1", step: "account", switch: who, app: asking.app, path: withDockReturn("/") })}`;
                // (The call that waited is answered "not now" before the tab leaves: nothing stays held for a page that is gone.)
                undecided(asking);
                location.assign(to);
            }
            return;
        case "outside-open":
            return openOutside();
        case "outside-no":
            return refuseOutside();
        case "outside-close":
            return closeOutside();
        case "drawer":
            return void document.body.classList.toggle("drawer");
        case "sign-in":
            return void account.signIn();
        case "switch":
            return void account.switchTo();
        case "manage":
            return void account.manage();
        case "sign-out":
            return void account.signOut();
        case "connect":
            // AN APP IS ENTERED AS AN ACCOUNT AT THE SUPERVISOR'S SIGN-IN PAGE, at the top, where the network asks
            // the person once for each app. That page brings them back to the app's own address; the mark on it
            // has the app's page send them on to here (common-lib dock.ts `returnToDock`).
            if (active && who) noteEntered(active, true);
            if (active && who)
                location.assign(`${originOf("supervisor", here)}/sign-in.html?${new URLSearchParams({ asked: "1", step: "account", switch: who, app: active, path: withDockReturn(desk.routes[active] ?? "/") })}`);
            return;
    }
});

// What a frame may say. Anything else is ignored.
window.addEventListener("message", (event: MessageEvent) => {
    const page = pageOfWindow(event.source);
    // Known by the window this page made, and by the origin the browser reports: the app's own.
    if (!page || event.origin !== originOf(page.app, here)) return;
    const app = page.app;
    // WHAT THE APP'S PAGE ASKS OF THE SUPERVISOR: handed to the core as it came. The core reads the app from the
    // origin the browser reports for the message, as under an app's own page; this page has already held the
    // message to a window it made for that app. (Not while the app's own host says it is entered as somebody
    // else: nothing is answered for it.)
    if (isClientPluginRequest(event.data)) {
        if (!(others.has(app) && others.get(app) !== null)) core?.handle(event);
        return;
    }
    const m = event.data as { dock?: unknown; type?: unknown; height?: unknown; path?: unknown; title?: unknown; how?: unknown; app?: unknown; want?: unknown; account?: unknown; href?: unknown } | null;
    if (!m || m.dock !== 1 || typeof m.type !== "string") return;
    // AN APPROVAL PAGE, on top of another app: it is told who is signed in and that the dock carries its calls,
    // and nothing else it says is acted on (it has no place in the address, opens nothing, starts no round).
    if (page.asked) {
        if (m.type === "hello") {
            if (asking?.frame === page.frame) asking.greeted = true;
            page.frame.contentWindow?.postMessage({ dock: 1, type: "hello", account: who, supervisor: true }, originOf(app, here));
            drawAsking();
        }
        return;
    }
    switch (m.type) {
        case "hello":
            greeted.set(app, Date.now());
            noteEntered(app, false);
            // (Said before the wait ran out for a slow page: the page is there after all. Who it runs as, it says next.)
            if (others.get(app) === null) {
                others.delete(app);
                if (app === active) draw();
            }
            return void tell(app, { type: "hello", account: who, supervisor: true });
        case "height":
            // KEPT, AND NOT USED TO SIZE THE FRAME. The mock made each frame as tall as its page, so that the
            // tab has one scroll bar. Tried with the real apps, that breaks what they place against the window:
            // a dialog or a notice (`position: fixed`) is centred in the whole height of the page, off the
            // screen in a long one, and a header that stays in view while the page scrolls no longer does. So
            // an app's frame is the size of the stage and the app scrolls inside it, as it does in a tab of its
            // own. What the page says of its height is what a small view of an app on the desktop would need.
            if (typeof m.height === "number" && Number.isFinite(m.height) && m.height >= 0) heights.set(app, Math.min(m.height, 200_000));
            return;
        case "route": {
            if (!isRoute(m.path)) return;
            desk.routes[app] = m.path;
            titles.set(app, said(m.title));
            // (Its own icon, where its page carries one: shown from now on, and kept.)
            const icon = (m as { icon?: unknown }).icon;
            if (isIcon(icon) && icons[app] !== icon) {
                icons[app] = icon;
                try {
                    localStorage.setItem(ICONS_KEY, JSON.stringify(icons));
                } catch {
                    // Not kept.
                }
                drawDesktop();
                draw();
            }
            save();
            if (app === active) {
                // The frame's own moves are the tab's history already (a frame's entries are the tab's): this
                // entry's address is brought in line, and nothing is added.
                const url = dockAddress(app, m.path);
                if (url !== `${location.pathname}${location.hash}`) history.replaceState(null, "", url);
                draw();
            }
            return;
        }
        case "open-app":
            // Only the app in front may bring another forward. One that is not among the dock's apps (an
            // account's own site, an app the dock does not list) has a tab of its own.
            if (app !== active || !isApp(m.app)) return;
            if (apps.some((a) => a.app === m.app)) show(m.app, isRoute(m.path) ? m.path : undefined, true);
            else ownTab(`${originOf(m.app, here)}${isRoute(m.path) ? m.path : "/"}`);
            return;
        case "open-link":
            // A link in the app in front that opens a tab of its own: the frame may open no window, so the dock
            // does, for an ordinary web address, and the browser allows it only while the person's press is fresh.
            if (app === active && typeof m.href === "string" && m.href.length <= MAX_ROUTE) ownTab(m.href);
            return;
        case "account":
            // The person pressed, in the app in front, for a round only a top-level page can make.
            if (app !== active) return;
            // (An app that is not open as this account is already said so, over it: the note's own button is the way.)
            if (m.want === "sign-in" || m.want === "switch") return others.has(app) ? undefined : accountSheet();
            if (m.want === "manage") return void account.manage();
            if (m.want === "sign-out") return accountSheet();
            return;
        case "window":
            // A page of another network, asked for by the app in front: see "another network".
            if (app === active) wantOutside(app, m as { id?: unknown; href?: unknown });
            return;
        case "window-post":
            return postOutside(app, m as { id?: unknown; data?: unknown });
        case "window-close":
            if (outside?.app === app && outside.id === (m as { id?: unknown }).id) closeOutside();
            return;
        case "session":
            // Who the app's own host says is signed in there, when it is not this account.
            if (m.account === who) others.delete(app);
            else {
                others.set(app, typeof m.account === "string" ? m.account.slice(0, 18) : null);
                // THE APP'S OWN HOST IS ENTERED AS SOMEBODY ELSE (or nobody) than the dock's account: its page is taken
                // away at once. It would otherwise go on showing that account's figures behind the dock's note, in a
                // dock that says another name, and go on calling. The note stays, with the one round; the page is
                // loaded anew after it.
                const frame = frames.get(app);
                if (frame) {
                    forget(frame);
                    frame.remove();
                    frames.delete(app);
                }
            }
            if (app === active) draw();
            return;
    }
});

window.addEventListener("popstate", () => {
    const at = parseHash(location.hash);
    if (at && who) {
        // The frame is where the browser put it (its own entries are the tab's); one that is not loaded starts there.
        // (Through `show` for one that is not loaded: only an app in the list.)
        if (frames.has(at.app) && isListed(at.app)) {
            opened(desk, at.app, undefined);
            stray = undefined;
            active = at.app;
            save();
            draw();
        } else show(at.app, at.path, false);
    } else {
        drawDesktop();
        showDesktop(false);
    }
});

let resizing = 0;
window.addEventListener("resize", () => {
    cancelAnimationFrame(resizing);
    resizing = requestAnimationFrame(() => draw());
});

// ---------------------------------------------------------------------
// ASKING. Another app's plugin needs the person's decision before it does
// what the app in front asked of it (the wallet, asked by the bridge to
// move tokens). The supervisor says so on the channel of the page that
// asked (`dock-present`: whose plugin, and that plugin's id for its own
// record). The dock then puts THAT APP'S OWN approval page on top:
//   https://<that app>.<network>/approve.html?request=<id>&user=<account>
// THE ADDRESS IS THE DOCK'S: the app from the supervisor's word, a fixed
// path, the id in the form of an id, the dock's own account. Nothing a page
// said is in it. The dock draws the bar over the page (whose page it is,
// and who asked) and NOTHING inside it: the question is the owning app's.
// The call that asked is held by the supervisor meanwhile. When the owning
// app's plugin says the decision is made (`dock-dismiss`), the page comes
// down and the call is answered. If the person closes the page instead,
// the supervisor is told (`undecided`) and the call is answered with the
// owning app's own refusal. One at a time: a second is refused the same way.

type Asking = Asked & { frame: HTMLIFrameElement; greeted: boolean; timer: number };
let asking: Asking | undefined;

const drawAsking = () => {
    if (!asking) return;
    const name = appOf(asking.app)?.name ?? asking.app;
    const asker = appOf(asking.askerApp)?.name ?? asking.askerApp;
    $("ask-mark").replaceChildren(mark(asking.app, name));
    $("ask-app").textContent = name;
    $("ask-why").textContent = `${asker} asked for this. ${name} needs your answer.`;
    const waiting = $("ask-body").querySelector(".waiting");
    if (asking.greeted) waiting?.remove();
};

const ask = (asked: Asked, entered = false) => {
    if (!who) return;
    // One at a time, and ONLY FOR THE APP IN FRONT: a page the person is not looking at raises nothing over the one
    // they are looking at, and is not brought forward for it. Only an app of the dock's list is put on top.
    if (asking || asked.askerApp !== active || !frames.has(asked.askerApp) || !isListed(asked.app)) return void undecided(asked);
    const frame = document.createElement("iframe");
    frame.setAttribute("sandbox", "allow-scripts allow-same-origin allow-forms");
    frame.title = `${appOf(asked.app)?.name ?? asked.app}: your answer`;
    const mine: Asking = { ...asked, frame, greeted: false, timer: 0 };
    asking = mine;
    // THE OWNING APP MUST ITSELF BE ENTERED AS THIS ACCOUNT, by this origin's own record, before its page is put on
    // top (gofractally/psibase#2473). Otherwise its page would be loaded with whatever session its own host has
    // (nobody's, or another account's) and could only say that it is not this account's: a dead end. The dock says
    // it instead, with the one press that opens that app as this account; the asking app's call is answered "not
    // now" when the person leaves for it, and is made again after.
    if (!entered) {
        const as = who;
        $("ask-body").replaceChildren();
        void (core?.enteredAs(asked.app) ?? Promise.resolve("")).then((now) => {
            if (who !== as || asking !== mine) return;
            if (now === as) {
                asking = undefined;
                return ask(asked, true);
            }
            const name = appOf(mine.app)?.name ?? mine.app;
            $("ask-body").replaceChildren(
                el(
                    "div",
                    { class: "waiting", id: "ask-needs-entry" },
                    el("p", {}, now ? `${name} is signed in as ${now} here, not as ${who}.` : `${name} has not been opened as ${who} on this device yet.`),
                    el("p", { class: "hint" }, `Open it once, then try again. You come straight back here.`),
                    el("button", { class: "press", "data-do": "ask-connect" }, `Open ${name} as ${who}`),
                ),
            );
        });
        drawAsking();
        return draw();
    }
    frame.src = `${originOf(asked.app, here)}/approve.html?${new URLSearchParams({ request: asked.request, user: who })}`;
    const id = nextPage++;
    pages.set(id, { app: asked.app, frame, asked });
    // A host that has no session for this account answers the page load by sending it to sign in, which no frame
    // shows: the page then never says hello, and the dock says what to do instead of showing an empty box.
    mine.timer = window.setTimeout(() => {
        if (asking !== mine || mine.greeted) return;
        const name = appOf(mine.app)?.name ?? mine.app;
        $("ask-body").prepend(
            el(
                "div",
                { class: "waiting" },
                el("p", {}, `${name} has not been opened as ${who} on this device yet.`),
                el("p", { class: "hint" }, `Open it once, then try again. You come straight back here.`),
                el("button", { class: "press", "data-do": "ask-connect" }, `Open ${name} as ${who}`),
            ),
        );
    }, HELLO_WAIT_MS + 1500);
    $("ask-body").replaceChildren(frame);
    // The page is where the person's next press goes: it is given the keyboard and the window's focus as it comes
    // up, so that its own "wait a moment before Approve can be pressed" starts now and not at the first press.
    //
    // AND IT TAKES NO PRESS FOR A MOMENT AFTER IT APPEARS (`ASK_HOLD_MS`): the asking page chose when this came up,
    // and a press the person was already making for that page must not land on this one's button. Until then the
    // page is not given the pointer or the keyboard.
    $("ask").classList.add("hold");
    frame.addEventListener("load", () => {
        if (asking !== mine) return;
        window.setTimeout(() => {
            if (asking !== mine) return;
            $("ask").classList.remove("hold");
            frame.focus();
            frame.contentWindow?.focus();
        }, ASK_HOLD_MS);
    });
    drawAsking();
    draw();
};

/** The approval page comes down. `undecided`: the person closed it, and the supervisor is told nothing was decided. */
const endAsking = (closed: boolean) => {
    const was = asking;
    if (!was) return;
    asking = undefined;
    clearTimeout(was.timer);
    $("ask").classList.remove("hold");
    if (closed) undecided(was);
    forget(was.frame);
    was.frame.remove();
    $("ask-body").replaceChildren();
    draw();
};

// ---------------------------------------------------------------------
// ANOTHER NETWORK. An app here sometimes has to talk to a page of another
// network (the bridge asking the other chain's bridge whether a transfer
// would be received). That page must run AS THE PERSON SIGNED IN THERE,
// which only a window of its own gives it: a frame of another site gets no
// session. A framed app can open no window and must not hold one. So it
// asks the dock, and:
//   1. THE DOCK ASKS THE PERSON, in its own bar: which app wants to open
//      which host. Nothing is opened until the person presses Open.
//   2. THE WINDOW IS OPENED ON THAT PRESS, by a small frame of the dock's
//      own (opener.ts says why, and what was measured: in Chromium the
//      window then cannot send this tab anywhere; in Firefox it still can,
//      a risk the design accepts and says).
//   3. THE DOCK TELLS THAT WINDOW WHICH APP ASKED, in a message of its own
//      (`{ dock: 1, type: "from", app }`), in answer to the first thing the
//      window says: every message the window gets comes from the dock's
//      origin, so the dock's word is how it knows which app of this
//      network it is talking to.
//   4. MESSAGES PASS THROUGH THE DOCK, unchanged, origins checked both
//      ways, and ONLY BETWEEN THAT WINDOW AND THE APP THAT ASKED FOR IT:
//      what the app sends is posted to that window AT THAT ORIGIN ONLY;
//      what arrives is taken only from that window with that origin, as the
//      browser reports them, and handed to that app and to no other. The
//      dock reads none of it.
// Only an `https` address that is not this network's own; one at a time.

/** What an app asked for and the person has not answered yet. */
let wanted: { app: string; id: number; href: string; origin: string } | undefined;
let outside: (Outside & { opened: OpenedWindow; host: string; named: boolean; watch: number }) | undefined;

const drawBar = () => {
    const bar = $("bar");
    if (wanted) {
        const name = appOf(wanted.app)?.name ?? wanted.app;
        bar.replaceChildren(
            el("span", { class: "grow" }, el("b", {}, name), ` wants to open `, el("b", {}, new URL(wanted.href).host), ` in a new window.`),
            el("button", { class: "info", type: "button", "aria-label": "What this means", "data-tip": "That page belongs to another network. You may be asked to sign in there. It can only exchange messages with the app that asked." }),
            el("button", { class: "press", "data-do": "outside-open" }, "Open"),
            el("button", { class: "press quiet", "data-do": "outside-no" }, "Not now"),
        );
    } else bar.replaceChildren();
    // WHILE THAT WINDOW IS OPEN, the dock says so IN ITS OWN HEADER, for as long as the window lives, whichever app
    // is in front: never over an app's page (for the bridge the window stays open the whole visit).
    const open = $("win");
    open.hidden = !outside;
    if (outside)
        open.replaceChildren(
            el("span", { class: "win-text", title: `${outside.host} is open in another window, for ${appOf(outside.app)?.name ?? outside.app}` }, el("b", {}, outside.host), ` is open in another window`),
            el("button", { class: "win-close", type: "button", "data-do": "outside-close", "aria-label": `Close the window of ${outside.host}`, title: "Close that window" }, "×"),
        );
    else open.replaceChildren();
};

const wantOutside = (app: string, m: { id?: unknown; href?: unknown }) => {
    if (typeof m.id !== "number") return;
    const to = outsideAddress(m.href, here);
    if (!to || wanted || outside) return void tell(app, { type: "window-refused", id: m.id, why: to ? "another window is open" : "not an address of another network" });
    wanted = { app, id: m.id, href: to.href, origin: to.origin };
    draw();
};

const refuseOutside = () => {
    if (!wanted) return;
    tell(wanted.app, { type: "window-refused", id: wanted.id, why: "not opened" });
    wanted = undefined;
    draw();
};

/** On the person's press, and inside it: the browser opens a window only then. */
const openOutside = () => {
    const want = wanted;
    if (!want) return;
    wanted = undefined;
    const open = ($<HTMLIFrameElement>("opener").contentWindow as Window | null)?.openFor;
    const opened = open?.(want.href, want.origin, (data) => fromOutside(want.id, data));
    if (!opened) {
        tell(want.app, { type: "window-refused", id: want.id, why: "the browser did not open a window" });
        return draw();
    }
    const mine = { app: want.app, id: want.id, origin: want.origin, opened, host: new URL(want.href).host, named: false, watch: 0 };
    // The person closed it: the app is told.
    mine.watch = window.setInterval(() => {
        if (outside === mine && opened.closed) closeOutside();
    }, 500);
    outside = mine;
    tell(want.app, { type: "window-opened", id: want.id });
    draw();
};

const closeOutside = () => {
    if (wanted) refuseOutside();
    const was = outside;
    if (!was) return;
    outside = undefined;
    clearInterval(was.watch);
    was.opened.close();
    tell(was.app, { type: "window-closed", id: was.id });
    draw();
};

/** The app's message for that window: posted to it at its own origin, unchanged, and only by the app it was opened for. */
const postOutside = (app: string, m: { id?: unknown; data?: unknown }) => {
    if (!outside || outside.app !== app || outside.id !== m.id) return;
    outside.opened.post(m.data);
};

/** A message from that window (opener.ts took it only from that window at its origin): handed to the app that asked. */
const fromOutside = (id: number, data: unknown) => {
    if (!outside || outside.id !== id) return;
    // The first thing it says is answered with the dock's own word on which app asked, before anything of the app's.
    if (!outside.named) {
        outside.named = true;
        outside.opened.post({ dock: 1, type: "from", app: outside.app });
    }
    tell(outside.app, { type: "window-message", id, data });
};

// ---------------------------------------------------------------------
// Start, and every change of the account.

let begun = false;
const start = (account_: string | null) => {
    if (begun && account_ === who) return;
    begun = true;
    // Another account (or nobody): nothing of the last one stays loaded.
    unloadAll();
    active = undefined;
    stray = undefined;
    pending = undefined;
    who = account_;
    desk = who ? deskOf(stored, who) : { open: [], routes: {}, side: "left" };
    draw();
    drawDesktop();
    if (!who) return;
    void core?.networkName(who, originOf(DOCK_ENTRY, here)).then((name) => {
        if (!name || who !== account_) return;
        networkName = name;
        draw();
    });
    const at = parseHash(location.hash);
    if (at) show(at.app, at.path, false);
    const as = who;
    const known = (found: App[]) => {
        if (who !== as) return;
        apps = found;
        appsRead = true;
        // WHAT WAS KEPT FROM BEFORE is held to the list too: an app that is not one of the network's is not kept open.
        desk.open = desk.open.filter(isListed);
        for (const app of Object.keys(desk.routes)) if (!isListed(app)) delete desk.routes[app];
        save();
        drawDesktop();
        draw();
        const wanted = pending;
        pending = undefined;
        if (wanted) show(wanted.app, wanted.path, wanted.push);
    };
    if (appsRead) return known(apps);
    void readApps().then(known, (e: unknown) => {
        console.warn("home: the network's apps could not be read:", e instanceof Error ? e.message : e);
        known([]);
    });
};

/**
 * WHO THE DOCK IS: who its entry is entered as, read from this origin's own record by the core, now. Read at the
 * start and AGAIN WHENEVER THE RECORD MAY HAVE CHANGED: another tab of this origin wrote to its storage (a switch, a
 * sign-out, a sign-in made on the sign-in page), or this tab is looked at again. A change of account discards every
 * app's frame at once (`start`): none goes on showing or acting as the account that was left.
 */
let trouble = false;
let reading: Promise<void> | undefined;
const readAccount = () =>
    (reading ??= (core?.enteredAs(DOCK_ENTRY) ?? Promise.resolve("")).then(
        (as) => {
            reading = undefined;
            // (Another account: `start` discards every frame and shows the app the address names again, as that
            // account, if it is entered as it.)
            start(as || null);
        },
        () => {
            reading = undefined;
            trouble = true;
            start(null);
        },
    ));

// For a test, and for anybody looking: what the dock has.
(window as unknown as { __home: object }).__home = {
    get account() {
        return who;
    },
    get active() {
        return active;
    },
    get open() {
        return [...desk.open];
    },
    get stray() {
        return stray?.app;
    },
    get routes() {
        return { ...desk.routes };
    },
    get frames() {
        return [...frames.keys()];
    },
    get titles() {
        return Object.fromEntries(titles);
    },
    get heights() {
        return Object.fromEntries(heights);
    },
    get others() {
        return Object.fromEntries(others);
    },
    get oneSupervisor() {
        return !!core;
    },
    get asking() {
        return asking ? { app: asking.app, request: asking.request, asker: asking.askerApp } : null;
    },
    get outside() {
        return outside ? { app: outside.app, origin: outside.origin } : wanted ? { app: wanted.app, origin: wanted.origin, waiting: true } : null;
    },
};

// A QUIET ROUND, ONCE IN A TAB, for a browser the dock is not entered on: the sign-in page (this origin's) enters the
// dock as the account the browser is signed in as, with no question, or comes straight back where there is none.
const QUIET_KEY = "dock.quiet.v1";
const enterQuietly = () => {
    try {
        if (sessionStorage.getItem(QUIET_KEY)) return;
        sessionStorage.setItem(QUIET_KEY, "1");
    } catch {
        return; // Nowhere to note that it was tried: not tried.
    }
    location.replace(`/sign-in.html?${new URLSearchParams({ app: DOCK_ENTRY, path: backPath(), quiet: "1" })}`);
};

if (!TOP) {
    // IN A FRAME THIS PAGE DOES NOTHING: no core, no listener, nothing drawn but this line.
    document.body.replaceChildren(el("p", { id: "framed" }, "This page does not run inside another page."));
} else {
    draw();
    void readAccount().then(() => {
        if (!who) enterQuietly();
    });
    // The record may have changed: another tab of this origin wrote (the sign-in page, the switching page).
    window.addEventListener("storage", () => void readAccount());
    document.addEventListener("visibilitychange", () => {
        if (document.visibilityState === "visible") void readAccount();
    });
    // The fragment changed by the person's own hand (typed, or a link to another of the dock's addresses).
    window.addEventListener("hashchange", () => {
        const at = parseHash(location.hash);
        if (at && who) {
            if (at.app !== active || (desk.routes[at.app] ?? "/") !== at.path) show(at.app, at.path, false);
        } else if (active) showDesktop(false);
    });
}
