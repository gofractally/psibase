// THE DOCK (gofractally/psibase#2444, an experiment): one top-level page of
// the network's own, at `home.<network>`, that carries the account, the
// list of apps and the open apps, and runs each app's page in a frame
// beside itself, at `/@<app>/<the app's part of the address>`.
//
// WHAT THIS PAGE HOLDS: a session, as any app's page does (the node's
// cookie for this host, which the page cannot read; `/common/whoami` says
// whose). No key and no token: signing in, switching and signing out are
// the network's own rounds (the account module), made at the top.
//
// WHAT A FRAME MAY SAY, and all of it: its height, its route and title,
// "open app X", "open this address in a tab of its own", "the person
// wants to sign in / switch / manage / sign out", and who its own host
// says is signed in. A frame is known by THE
// WINDOW THIS PAGE CREATED and by the ORIGIN the browser reports for the
// message, never by what the message says; a route is the app's own path
// or nothing; a title is shown cut short. Everything else is ignored.
import { account, withDockReturn } from "@psibase/common-lib/account";

import { type Desk, MAX_ROUTE, type Side, SIDES, STORE_KEY, address, closed, deskOf, isApp, isRoute, opened, originOf, parse, read, said, widthClass } from "./desk";
import "./dock.css";
import { type One, oneSupervisor, startOne } from "./one";

/** The wallet first, then what the landing page lists (packages/user/Www/client-plugin/api: CANDIDATES), then Resources. */
const CANDIDATES: readonly { app: string; name: string; about: string }[] = [
    { app: "tokens", name: "Wallet", about: "Your tokens: send, receive, and what is waiting for you." },
    { app: "ipfs", name: "Files", about: "Keep files and folders on the network, and share them by a link." },
    { app: "favor", name: "Favor", about: "Pay people through credit you and they give each other." },
    { app: "exchange", name: "Exchange", about: "Trade tokens with other accounts, at prices you set." },
    { app: "contacts", name: "Contacts", about: "Accounts you gave a name of your own, kept on this device." },
    { app: "profiles", name: "Profile", about: "Your name and picture, as other accounts see them." },
    { app: "cli", name: "Terminal", about: "Every app's terminal screen in a page, as clpsi shows it." },
    { app: "vserver", name: "Resources", about: "Your fuel, and what the network charges for it." },
];
type App = (typeof CANDIDATES)[number];

const here = { protocol: location.protocol, host: location.host };
const ROOT = location.host.slice(location.host.indexOf(".") + 1);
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
/** The app in front; undefined: the desktop. */
let active: string | undefined;
/** app → its frame, for the account signed in. */
const frames = new Map<string, HTMLIFrameElement>();
/** app → what the app last said of itself. */
const titles = new Map<string, string>();
/** app → how tall the app's page last said it is (see "height", below). */
const heights = new Map<string, number>();
/** app → who the app's own host says it is entered as, where it differs from the dock's account. */
const others = new Map<string, string | null>();
/** The apps whose page, in its frame, has said hello since it last loaded. */
const greeted = new Set<string>();
/**
 * How long a frame's document may be loaded without a word before the dock says the app is not open as this
 * account. A host that has no session for the visitor answers a page load by sending it to the sign-in page,
 * which no frame may show: the frame is then an empty box that says nothing, and this is how the dock knows.
 */
const HELLO_WAIT_MS = 2500;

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
    // `installed` asks `sites` whether the account has a front page. An app whose site is kept in Files (the
    // wallet, the exchange) has none there, and the landing page's list leaves it out: such an app is asked for
    // its front page itself, through this host.
    const has = await Promise.all(
        CANDIDATES.map(async (c, i) => answer.data?.[`a${i}`] === true || (await fetch(`/proxy/${c.app}/index.html`, { method: "HEAD" }).then((r) => r.ok, () => false))),
    );
    return CANDIDATES.filter((_, i) => has[i]);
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
    frame.addEventListener("load", () => {
        greeted.delete(app);
        setTimeout(() => {
            if (frames.get(app) !== frame || greeted.has(app) || others.has(app)) return;
            others.set(app, null);
            if (app === active) draw();
        }, HELLO_WAIT_MS);
    });
    $("stage").append(frame);
    frames.set(app, frame);
    return frame;
};

const appOfWindow = (source: MessageEventSource | null) => {
    for (const [app, frame] of frames) if (frame.contentWindow === source) return app;
    return undefined;
};

const tell = (app: string, message: object) => frames.get(app)?.contentWindow?.postMessage({ dock: 1, ...message }, originOf(app, here));

/** The spike (one.ts): one supervisor frame for every app, held here. Off unless switched on. */
const ONE = oneSupervisor();
let one: One | undefined;

const unloadAll = () => {
    for (const [app, frame] of frames) {
        one?.gone(app);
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
    const route = path ?? desk.routes[app] ?? "/";
    opened(desk, app, route);
    const loaded = frames.has(app);
    frameFor(app, route);
    // Loaded already and asked for another place: the app is told, and goes there itself.
    if (loaded && path !== undefined) tell(app, { type: "route", path });
    active = app;
    const url = address(app, route);
    if (push && url !== `${location.pathname}${location.search}${location.hash}`) history.pushState(null, "", url);
    document.body.classList.remove("drawer");
    save();
    draw();
};

const showDesktop = (push: boolean) => {
    active = undefined;
    if (push && location.pathname !== "/") history.pushState(null, "", "/");
    document.body.classList.remove("drawer");
    draw();
};

const close = (app: string) => {
    closed(desk, app);
    one?.gone(app);
    frames.get(app)?.remove();
    frames.delete(app);
    titles.delete(app);
    others.delete(app);
    save();
    if (active === app) showDesktop(true);
    else draw();
};

// ---------------------------------------------------------------------
// Drawing. Everything here is the dock's own words, or an app's cut short and set as text.

const el = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string> = {}, ...kids: (Node | string)[]) => {
    const made = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) made.setAttribute(name, value);
    made.append(...kids);
    return made;
};

const mark = (name: string, label: string, cls = "mark") => {
    let hue = 0;
    for (const c of name) hue = (hue * 31 + c.charCodeAt(0)) % 360;
    const made = el("span", { class: cls, "aria-hidden": "true" }, label.charAt(0).toUpperCase());
    made.style.setProperty("--h", String(hue));
    return made;
};

const dockItem = (app: string) => {
    const known = appOf(app);
    const name = known?.name ?? app;
    const item = el("button", { class: `item${app === active ? " on" : ""}`, "data-open": app, title: name }, mark(app, name), el("span", { class: "label" }, name));
    item.append(el("span", { class: "x", "data-close": app, role: "button", "aria-label": `Close ${name}`, title: `Close ${name}` }, "×"));
    return item;
};

const draw = () => {
    const width = widthClass(window.innerWidth);
    document.body.dataset.side = width === "narrow" ? "bottom" : desk.side;
    document.body.dataset.width = width;
    document.body.dataset.signed = who ? "in" : "out";
    document.body.dataset.view = active ? "app" : "desktop";

    const me = el("button", { class: "me", "data-do": "account", title: who ? `Signed in as ${who}` : "Sign in" }, mark(who ?? "?", who ?? "?", "avatar"), el("span", { class: "label" }, who ?? "Sign in"));
    const desktop = el("button", { class: `item desktop${active ? "" : " on"}`, "data-do": "desktop", title: "Desktop" }, el("span", { class: "mark plain", "aria-hidden": "true" }, "⌂"), el("span", { class: "label" }, "Desktop"));
    const settings = el("button", { class: "item tool", "data-do": "settings", title: "Settings" }, el("span", { class: "mark plain", "aria-hidden": "true" }, "⚙"), el("span", { class: "label" }, "Settings"));
    const open = desk.open.map(dockItem);
    $("dock").replaceChildren(me, el("div", { class: "sep" }), desktop, ...open, el("div", { class: "grow" }), settings);

    // Narrow: a bar along the bottom with the first apps, and the rest in the drawer (the dock itself).
    const more = el("button", { class: "item", "data-do": "drawer", title: "More" }, el("span", { class: "mark plain", "aria-hidden": "true" }, "☰"), el("span", { class: "label" }, "More"));
    const foot = [desktop.cloneNode(true), ...desk.open.slice(0, 3).map((app) => dockItem(app)), more];
    $("foot").replaceChildren(...foot);

    for (const [app, frame] of frames) frame.classList.toggle("on", app === active);
    $("desktop").hidden = !!active || !who;
    $("welcome").hidden = !!who;

    const known = active ? appOf(active) : undefined;
    const title = active ? titles.get(active) : undefined;
    document.title = active ? `${known?.name ?? active}${title ? `: ${title}` : ""}` : "Home";

    // An app whose own host is entered as somebody else (or nobody): said by the dock, over the app.
    const note = $("note");
    const other = active !== undefined && others.has(active) ? others.get(active) : undefined;
    note.hidden = other === undefined;
    if (other !== undefined && active) {
        const name = known?.name ?? active;
        note.replaceChildren(
            el("p", {}, other ? `${name} is open as ${other} in this browser, not as ${who}.` : `${name} is not open as ${who} in this browser yet.`),
            el("p", { class: "hint" }, `The network asks once before an app is shown your account. You come back here.`),
            el("button", { class: "press", "data-do": "connect" }, `Open ${name} as ${who}`),
        );
    }
};

const drawDesktop = () => {
    $("hello").textContent = who ? `${who}'s desktop` : "";
    $("tiles").replaceChildren(
        ...apps.map((app) =>
            el(
                "a",
                { class: "tile", href: address(app.app, desk.routes[app.app] ?? "/"), "data-open": app.app },
                el("div", { class: "tile-head" }, mark(app.app, app.name), el("div", {}, el("h3", {}, app.name), el("p", { class: "sub" }, `${app.app}.${ROOT.replace(/:\d+$/, "")}`))),
                el("p", { class: "about" }, app.about),
                el("span", { class: "tile-state" }, desk.open.includes(app.app) ? "Open" : ""),
            ),
        ),
    );
};

// ---------------------------------------------------------------------
// Sheets: the account, the settings.

const sheet = (...kids: (Node | string)[]) => {
    accountSheetOpen = false;
    $("sheet").replaceChildren(...kids);
    $("veil").classList.toggle("on", kids.length > 0);
};

let accountSheetOpen = false;
const accountSheet = () => {
    if (!who) return void account.signIn({ path: `${location.pathname}${location.search}${location.hash}` });
    const list = account.accounts.filter((name) => name !== who);
    sheet(
        el("h2", {}, "Account"),
        el("div", { class: "pick cur" }, mark(who, who, "avatar"), el("span", {}, el("b", {}, who), el("small", {}, "Signed in for every app here"))),
        ...list.map((name) => el("button", { class: "pick", "data-switch": name }, mark(name, name, "avatar"), el("span", {}, el("b", {}, name), el("small", {}, "Switch to this account")))),
        el("button", { class: "pick", "data-do": "switch" }, el("span", { class: "avatar plain" }, "+"), el("span", {}, el("b", {}, "Another account"), el("small", {}, "Sign in or make one with a passkey"))),
        el("div", { class: "row" }, el("button", { class: "press quiet", "data-do": "manage" }, "Keys and security"), el("button", { class: "press quiet", "data-do": "sign-out" }, "Sign out")),
        el("p", { class: "hint" }, "One account is signed in for every app. Each account has its own open apps and remembers where it was in each."),
    );
    accountSheetOpen = true;
};

const settingsSheet = () => {
    sheet(
        el("h2", {}, "Settings"),
        el("p", { class: "lead" }, "Where the dock is"),
        el("div", { class: "sides" }, ...SIDES.map((side) => el("button", { class: `press${desk.side === side ? " cur" : ""}`, "data-side": side }, side[0].toUpperCase() + side.slice(1)))),
        el("p", { class: "hint" }, "On a narrow screen the dock is a bar along the bottom, with the rest in a drawer. Kept on this device, for this account."),
    );
};

// ---------------------------------------------------------------------
// Input.

document.addEventListener("click", (event) => {
    const target = event.target as Element;
    if (target.id === "veil") return sheet();
    if (target.id === "shade") return void document.body.classList.remove("drawer");
    const t = target.closest<HTMLElement>("[data-close],[data-open],[data-do],[data-switch],[data-side]");
    if (!t) return;
    if (t.dataset.close) {
        event.preventDefault();
        event.stopPropagation();
        return close(t.dataset.close);
    }
    if (t.dataset.open) {
        // A tile is a link (it can be opened in another tab); a plain press stays here.
        if ((event as MouseEvent).metaKey || (event as MouseEvent).ctrlKey || (event as MouseEvent).shiftKey) return;
        event.preventDefault();
        sheet();
        return show(t.dataset.open, undefined, true);
    }
    if (t.dataset.switch) return void account.switchTo(t.dataset.switch, { path: "/" });
    if (t.dataset.side) {
        desk.side = t.dataset.side as Side;
        save();
        draw();
        return settingsSheet();
    }
    switch (t.dataset.do) {
        case "desktop":
            drawDesktop();
            return showDesktop(true);
        case "account":
            return accountSheet();
        case "settings":
            return settingsSheet();
        case "drawer":
            return void document.body.classList.toggle("drawer");
        case "sign-in":
            return void account.signIn({ path: `${location.pathname}${location.search}${location.hash}` });
        case "switch":
            return void account.switchTo(undefined, { path: "/" });
        case "manage":
            return void account.manage({ path: `${location.pathname}${location.search}${location.hash}` });
        case "sign-out":
            return void account.signOut();
        case "connect":
            // AN APP IS ENTERED AS AN ACCOUNT AT THE SUPERVISOR'S SIGN-IN PAGE, at the top, where the network asks
            // the person once for each app. That page brings them back to the app's own address; the mark on it
            // has the app's page send them on to here (common-lib dock.ts `returnToDock`).
            if (active && who)
                location.assign(`${originOf("supervisor", here)}/sign-in.html?${new URLSearchParams({ step: "account", switch: who, app: active, path: withDockReturn(desk.routes[active] ?? "/") })}`);
            return;
    }
});

// What a frame may say. Anything else is ignored.
window.addEventListener("message", (event: MessageEvent) => {
    const app = appOfWindow(event.source);
    // Known by the window this page made, and by the origin the browser reports: the app's own.
    if (!app || event.origin !== originOf(app, here)) return;
    // (The spike: what the app's page asks of the supervisor, carried on a channel opened as that app's view.)
    if (one?.from(app, event.data)) return;
    const m = event.data as { dock?: unknown; type?: unknown; height?: unknown; path?: unknown; title?: unknown; how?: unknown; app?: unknown; want?: unknown; account?: unknown; href?: unknown } | null;
    if (!m || m.dock !== 1 || typeof m.type !== "string") return;
    switch (m.type) {
        case "hello":
            greeted.add(app);
            // (Said before the wait ran out for a slow page: the page is there after all. Who it runs as, it says next.)
            if (others.get(app) === null) {
                others.delete(app);
                if (app === active) draw();
            }
            return void tell(app, { type: "hello", account: who, supervisor: !!one });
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
            save();
            if (app === active) {
                // The frame's own moves are the tab's history already (a frame's entries are the tab's): this
                // entry's address is brought in line, and nothing is added.
                const url = address(app, m.path);
                if (url !== `${location.pathname}${location.search}${location.hash}`) history.replaceState(null, "", url);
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
            if (m.want === "manage") return void account.manage({ path: `${location.pathname}${location.search}${location.hash}` });
            if (m.want === "sign-out") return accountSheet();
            return;
        case "session":
            // Who the app's own host says is signed in there, when it is not this account.
            if (m.account === who) others.delete(app);
            else others.set(app, typeof m.account === "string" ? m.account.slice(0, 18) : null);
            if (app === active) draw();
            return;
    }
});

window.addEventListener("popstate", () => {
    const at = parse(location.pathname, location.search, location.hash);
    if (at && who) {
        // The frame is where the browser put it (its own entries are the tab's); one that is not loaded starts there.
        const loaded = frames.has(at.app);
        opened(desk, at.app, loaded ? undefined : at.path);
        if (!loaded) frameFor(at.app, at.path);
        active = at.app;
        save();
        draw();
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
// Start, and every change of the account.

let begun = false;
const start = (account_: string | null) => {
    if (begun && account_ === who) return;
    begun = true;
    // Another account (or nobody): nothing of the last one stays loaded.
    unloadAll();
    active = undefined;
    who = account_;
    desk = who ? deskOf(stored, who) : { open: [], routes: {}, side: "left" };
    draw();
    drawDesktop();
    if (!who) return;
    // The accounts the dock has been open as in this browser: asked for now, to be there when the sheet is opened.
    void account.accounts;
    if (ONE) one ??= startOne(originOf("supervisor", here), (app, message) => frames.get(app)?.contentWindow?.postMessage(message, originOf(app, here)), () => who);
    const at = parse(location.pathname, location.search, location.hash);
    if (at) show(at.app, at.path, false);
    void readApps()
        .then((found) => {
            apps = found;
            drawDesktop();
            draw();
        })
        .catch((e: unknown) => console.warn("home: the network's apps could not be read:", e instanceof Error ? e.message : e));
};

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
        return !!one;
    },
};

draw();
account.on("change", (now) => {
    start(now);
    // (The accounts to switch among became known, or changed: the sheet that lists them is drawn again.)
    if (accountSheetOpen) accountSheet();
});
void account.ready.then((answer) => {
    if (answer === undefined) return;
    start(answer);
    // Nobody is signed in to the dock, and the browser is signed in to the network: entered with no question.
    if (answer === null) account.enterQuietly();
});
