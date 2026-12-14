// The network's home page (the app `www`, served at www.<root>): the user's
// installed apps, live.
//
// The shell is index.html and is painted before this runs. This script
// fills it in from ONE source: the supervisor's live-apps feed
// (common-lib, messaging/live-apps.ts). The page makes no request of its
// own, opens no socket, runs no plugin and holds no credential; the
// supervisor does all of that and tells the page what to show, at most
// once per block. The page's first paint waits for none of this: the
// scripts are modules, run once the document has been read.
import type { LiveApp, LiveFeed, LiveNotice } from "@psibase/common-lib";
import { DOCK_APP, account, dock } from "@psibase/common-lib/account";

import { type AppsPlugin, showApps } from "./apps";

type Supervisor = ReturnType<
    (typeof import("@psibase/common-lib"))["getSupervisor"]
>;

// ---------------------------------------------------------------------
// Where this page is. The origin is the single source for the app's own
// name and for the network's root domain: neither is written anywhere.

const ROOT = location.host.slice(location.host.indexOf(".") + 1);
const SELF = location.hostname.split(".")[0];
/** The root domain without its port: where an app is served, for a card. */
const DOMAIN = ROOT.replace(/:\d+$/, "");

const originOf = (app: string) => `${location.protocol}//${app}.${ROOT}`;

/**
 * A page inside an app: the app's origin followed by the path, put
 * together as text. The path is never resolved as a relative reference (a
 * browser would read "//host" or "/\t/host" as another site); one that is
 * not a plain path becomes the app's front page.
 */
const linkInto = (app: string, path = "/") =>
    // eslint-disable-next-line no-control-regex
    originOf(app) + (/^\/(?!\/)[^\x00-\x20\x7f\\]*$/.test(path) ? path : "/");

// ---------------------------------------------------------------------
// Small tools

type Kid = Node | string | false | null | undefined;

const h = <K extends keyof HTMLElementTagNameMap>(
    tag: K,
    attrs: Record<string, string> = {},
    ...kids: Kid[]
): HTMLElementTagNameMap[K] => {
    const el = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs))
        el.setAttribute(name, value);
    for (const kid of kids) if (kid) el.append(kid);
    return el;
};

const $ = (id: string) => document.getElementById(id)!;

/** Sets an element's text only if it differs, so a live region is not read again. */
const say = (el: HTMLElement, text: string) => {
    if (el.textContent !== text) el.textContent = text;
};

const count = (n: number) => n.toLocaleString("en-US");

const ago = (time: number) => {
    const s = Math.max(0, Math.round((Date.now() - time) / 1000));
    if (s < 60) return `${s} s ago`;
    if (s < 3600) return `${Math.floor(s / 60)} min ago`;
    if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
    return new Date(time).toLocaleDateString();
};

const bytes = (n: number) =>
    n < 1024
        ? `${n} B`
        : n < 1024 * 1024
          ? `${(n / 1024).toFixed(1)} kB`
          : `${(n / 1024 / 1024).toFixed(1)} MB`;

const ms = (n: number) =>
    n < 1000 ? `${Math.round(n)} ms` : `${(n / 1000).toFixed(2)} s`;

// ---------------------------------------------------------------------
// Featured apps. The catalogue is the list in index.html, shipped with the
// page; the registry service that will list a network's apps comes later.

type Listed = { name: string; hue: string; home: boolean; row: HTMLElement };

const catalogue = new Map<string, Listed>();
for (const row of document.querySelectorAll<HTMLElement>(
    "#featured [data-app]",
)) {
    const app = row.dataset.app!;
    catalogue.set(app, {
        name: row.querySelector("h3")?.textContent ?? app,
        hue:
            row
                .querySelector<HTMLElement>(".mark")
                ?.style.getPropertyValue("--h") ?? "",
        home: row.hasAttribute("data-home"),
        row,
    });
    row.querySelector<HTMLAnchorElement>("[data-open]")!.href = linkInto(app);
}

// ---------------------------------------------------------------------
// What is known

let supervisor: Supervisor | undefined;
let stopFeed: (() => void) | undefined;
/** The last message of the feed; none until the supervisor has answered. */
let feed: LiveFeed | undefined;
/** The feed ended: refused (this app was not granted) or failed. */
let ended: { refused: boolean; text: string } | undefined;
/** What the supervisor says, word for word, to a page that was not granted. */
let notGranted = "";
/** The last block the feed named, and its time. */
let latest: { block: number; time: number } | undefined;
/** Apps being installed or removed at the user's word, not yet answered. */
const pending = new Set<string>();
/** When the feed first answered and first was live, in ms from navigation. */
const reached: { answered?: number; live?: number } = {};

/** An app's name for a person: its card's title, the catalogue's, or the account. */
const nameOf = (app: string) =>
    feed?.apps.find((a) => a.app === app)?.card?.title ||
    catalogue.get(app)?.name ||
    app;

/** A coloured letter mark; no image is ever fetched. */
const mark = (app: string) => {
    let hue = catalogue.get(app)?.hue;
    if (!hue) {
        let sum = 0;
        for (const c of app) sum = (sum * 31 + c.charCodeAt(0)) % 360;
        hue = String(sum);
    }
    const el = h(
        "span",
        { class: "mark", "aria-hidden": "true" },
        nameOf(app).charAt(0).toUpperCase(),
    );
    el.style.setProperty("--h", hue);
    return el;
};

// ---------------------------------------------------------------------
// Status strip

type Connection =
    | "connecting"
    | "live"
    | "lost"
    // The node answered and sends no events: it has no place for more.
    | "not-live"
    | "signed-out"
    | "refused"
    | "error";

const connection = (): Connection =>
    ended
        ? ended.refused
            ? "refused"
            : "error"
        : !feed
          ? "connecting"
          : !feed.signedIn
            ? "signed-out"
            : feed.connection === "open"
              ? "live"
              : feed.connection === "lost"
                ? "lost"
                : feed.connection === "full"
                  ? "not-live"
                  : "connecting";

/** What the supervisor is doing for an app in each state that is not rest. */
const BUSY: Partial<Record<LiveApp["state"], { verb: string; chip: string }>> =
    {
        installing: { verb: "installing", chip: "Installing…" },
        "loading plugin": { verb: "loading", chip: "Loading…" },
        querying: { verb: "asking", chip: "Asking…" },
    };

let slow = false;

const renderStatus = () => {
    const state = connection();
    $("status").dataset.connection = state;
    const words: Record<Connection, string> = {
        connecting: slow
            ? "Connecting… the network has not answered yet"
            : "Connecting…",
        live: "Live",
        lost: "Connection lost. Reconnecting…",
        "not-live":
            "Not live: the network is busy. This is read again about once a minute.",
        "signed-out": "Not signed in",
        refused:
            "This page has not been given access to your installed apps.",
        error: `The live view stopped: ${ended?.text ?? ""}`,
    };
    say($("status-conn"), words[state]);
    const working =
        state === "live" || state === "connecting"
            ? feed?.apps.find((app) => BUSY[app.state])
            : undefined;
    say(
        $("status-doing"),
        working ? `${BUSY[working.state]!.verb} ${nameOf(working.app)}…` : "",
    );
    $("status-retry").hidden = state !== "error";
    renderClock();
};

/** The ticking parts: the block's age and each notice's. */
const renderClock = () => {
    const state = connection();
    const show =
        latest &&
        (state === "live" || state === "lost" || state === "not-live");
    say(
        $("status-block"),
        show ? `block ${count(latest!.block)} · ${ago(latest!.time)}` : "",
    );
    for (const el of document.querySelectorAll<HTMLElement>("time[data-t]"))
        say(el, ago(Number(el.dataset.t)));
};

// ---------------------------------------------------------------------
// Account area: the account menu every app has at the right end of its top
// bar (shared-ui components/account-menu), with the same entries going to
// the same places:
//
//   who is signed in
//   Profile · Accounts & keys
//   Theme
//   Switch account · Log out
//
// It is written out here because this page has no framework; the account's
// name is what the feed gives, and its picture is its initial (the page
// fetches no image).

/**
 * Where the visitor comes back to after a round of the network's sign-in
 * page. The rounds themselves are the account module's (common-lib,
 * account.ts), as in every app.
 */
const here = () => ({ path: location.pathname + location.search });

const SVG = "http://www.w3.org/2000/svg";

/** A line icon from its path data (the strokes of the icons the shared menu uses). */
const icon = (...paths: string[]) => {
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    for (const d of paths) {
        const path = document.createElementNS(SVG, "path");
        path.setAttribute("d", d);
        svg.append(path);
    }
    return svg;
};

const ICON = {
    user: ["M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2", "M12 3a4 4 0 1 0 0 8 4 4 0 0 0 0-8z"],
    key: [
        "M2.6 18.4a2 2 0 0 0-.6 1.4V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.2a2 2 0 0 0 1.4-.6l.8-.8a6.5 6.5 0 1 0-4-4z",
        "M16.5 7.5h.01",
    ],
    users: [
        "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2",
        "M9 3a4 4 0 1 0 0 8 4 4 0 0 0 0-8z",
        "M22 21v-2a4 4 0 0 0-3-3.87",
        "M16 3.13a4 4 0 0 1 0 7.75",
    ],
    logOut: ["M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4", "M16 17l5-5-5-5", "M21 12H9"],
    sun: [
        "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8z",
        "M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41",
    ],
    moon: ["M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9z"],
    monitor: ["M4 3h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z", "M8 21h8M12 17v4"],
};

type Theme = "light" | "dark" | "system";

// The key the other apps' theme switch uses (shared-ui theme-provider), on
// this page's own origin. index.html applies it before the first paint.
const THEME_KEY = "vite-ui-theme";

const theme = (): Theme => {
    const chosen = document.documentElement.dataset.theme;
    return chosen === "light" || chosen === "dark" ? chosen : "system";
};

const setTheme = (to: Theme) => {
    if (to === "system") delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = to;
    try {
        localStorage.setItem(THEME_KEY, to);
    } catch {
        // Not kept; it holds for this visit.
    }
};

/** The account's picture: its initial on a colour of its own. */
const avatar = (user: string, big = false) => {
    let hue = 0;
    for (const c of user) hue = (hue * 31 + c.charCodeAt(0)) % 360;
    const el = h(
        "span",
        { class: big ? "avatar big" : "avatar", "aria-hidden": "true" },
        user.charAt(0).toUpperCase(),
    );
    el.style.setProperty("--h", String(hue));
    return el;
};

let closeMenu: (() => void) | undefined;

const openMenu = (button: HTMLButtonElement, user: string) => {
    const item = (label: string, paths: string[], run: () => void) => {
        const el = h("button", { class: "menu-item", type: "button", role: "menuitem" });
        el.append(icon(...paths), label);
        el.addEventListener("click", run);
        return el;
    };
    const choices = h("span", { class: "seg", role: "radiogroup", "aria-label": "Theme" });
    const themes: [Theme, string, string[]][] = [
        ["light", "Light", ICON.sun],
        ["dark", "Dark", ICON.moon],
        ["system", "System", ICON.monitor],
    ];
    const drawTheme = () => {
        choices.replaceChildren(
            ...themes.map(([value, label, paths]) => {
                const el = h("button", {
                    type: "button",
                    role: "radio",
                    title: label,
                    "aria-label": label,
                    "aria-checked": String(theme() === value),
                    "data-theme-choice": value,
                });
                el.append(icon(...paths));
                el.addEventListener("click", () => {
                    setTheme(value);
                    drawTheme();
                    choices
                        .querySelector<HTMLElement>(`[data-theme-choice="${value}"]`)
                        ?.focus();
                });
                return el;
            }),
        );
    };
    drawTheme();
    const themeRow = h("div", { class: "menu-theme" });
    themeRow.append(icon(...ICON.moon), h("span", {}, "Theme"), choices);

    const menu = h(
        "div",
        { class: "menu", id: "account-menu", role: "menu", "aria-label": "Account" },
        h(
            "div",
            { class: "menu-who" },
            avatar(user, true),
            h("div", {}, h("strong", { class: "who" }, user), h("span", {}, `@${user}`)),
        ),
        h("hr"),
        // (Another app's page: in the dock's frame the dock is asked to open that app; a frame does not go there itself.)
        item("Profile", ICON.user, () => (dock.framed ? dock.open("profiles", "/") : location.assign(account.links.profile()))),
        item("Accounts & keys", ICON.key, () => void account.manage(here())),
        h("hr"),
        themeRow,
        h("hr"),
        item("Switch account", ICON.users, () => void account.switchTo(undefined, here())),
        item("Log out", ICON.logOut, () => {
            // The page that comes back is the landing page: said now, so that it is drawn at once
            // (a page begun as the home page on the last visit's word is loaded a second time when
            // the node says nobody is signed in: main.ts).
            // (That the visitor asked to be signed out here, so that the landing page does not
            // send this tab to be entered by itself again, is the account module's to note.)
            try {
                localStorage.setItem("www.view", "landing");
            } catch {
                // Not kept: the page corrects itself, with one more load.
            }
            void account.signOut();
        }),
    );

    const items = () => [...menu.querySelectorAll<HTMLElement>(".menu-item")];
    const onKey = (event: KeyboardEvent) => {
        if (event.key === "Escape") {
            closeMenu?.();
            button.focus();
        } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            const all = items();
            const at = all.indexOf(document.activeElement as HTMLElement);
            const step = event.key === "ArrowDown" ? 1 : -1;
            all[(at + step + all.length) % all.length]?.focus();
        }
    };
    const onOutside = (event: Event) => {
        if (!menu.contains(event.target as Node) && !button.contains(event.target as Node))
            closeMenu?.();
    };
    closeMenu = () => {
        closeMenu = undefined;
        menu.remove();
        button.setAttribute("aria-expanded", "false");
        document.removeEventListener("keydown", onKey);
        document.removeEventListener("pointerdown", onOutside);
    };
    button.setAttribute("aria-expanded", "true");
    button.after(menu);
    document.addEventListener("keydown", onKey);
    document.addEventListener("pointerdown", onOutside);
    items()[0]?.focus();
};

let accountShown = "";

const signInButton = () =>
    h("button", { class: "btn primary", "data-act": "sign-in" }, "Sign in");

const accountButton = (user: string) => {
    const button = h("button", {
        class: "acct-btn",
        id: "account-button",
        type: "button",
        "aria-label": "Account menu",
        "aria-haspopup": "menu",
        "aria-expanded": "false",
        "data-user": user,
    });
    button.append(avatar(user));
    button.addEventListener("click", () =>
        closeMenu ? closeMenu() : openMenu(button, user),
    );
    return h("div", { class: "acct" }, button);
};

const renderAccount = () => {
    const state = connection();
    const show =
        state === "signed-out"
            ? "out"
            : feed?.signedIn && feed.user
              ? `in ${feed.user}`
              : "unknown";
    if (show === accountShown || show === "unknown") return;
    accountShown = show;
    closeMenu?.();
    $("account").replaceChildren(
        show === "out" ? signInButton() : accountButton(feed!.user!),
    );
};

// ---------------------------------------------------------------------
// Your apps

/**
 * Why an app cannot be shown, in plain words, by the supervisor's code for
 * the cause. The supervisor's own text is not shown and no text is matched.
 */
const plain = (app: LiveApp) => {
    const name = nameOf(app.app);
    switch (app.error?.code) {
        case "sign-in-first":
            return `You have not used ${name} on this device yet. Open it once to sign in there, then retry.`;
        case "not-allowed":
            return `${name} does not share anything with the home page.`;
        case "query-failed":
            return `${name} did not answer${app.error.status ? ` (status ${app.error.status})` : ""}. Retry in a moment.`;
        case "connection":
            return `The connection to the network kept failing for ${name}. Retry in a moment.`;
        case "plugin-error":
            return `${name} has nothing that can be shown here.`;
        default:
            return `${name} cannot be shown right now.`;
    }
};

const buildCard = (app: LiveApp) => {
    const name = nameOf(app.app);
    const busy = BUSY[app.state];
    const failed = app.state === "failed";
    const leaving = pending.has(app.app);
    const card = h("article", {
        class: "card",
        "data-app": app.app,
        "data-state": app.state,
        "aria-label": name,
    });
    if (app.card && !failed) card.dataset.filled = "";
    if (busy || leaving)
        card.append(h("div", { class: "bar", "aria-hidden": "true" }));
    card.append(
        h(
            "div",
            { class: "card-head" },
            mark(app.app),
            h(
                "div",
                { class: "grow" },
                h("h3", {}, name),
                h("p", { class: "sub" }, `${app.app}.${DOMAIN}`),
            ),
            failed
                ? h("span", { class: "chip bad" }, "Not available")
                : busy && h("span", { class: "chip" }, busy.chip),
        ),
    );
    if (failed) card.append(h("p", { class: "problem" }, plain(app)));
    else if (!app.card)
        // Not heard from yet: the shape of what will come.
        card.append(
            h(
                "div",
                { class: "lines", "aria-hidden": "true" },
                h("span", { class: "skel w80" }),
                h("span", { class: "skel w60" }),
            ),
        );
    else if (app.card.lines.length)
        card.append(
            h(
                "dl",
                { class: "lines" },
                ...app.card.lines.map((line) =>
                    h(
                        "div",
                        { class: "line" },
                        h("dt", {}, line.label),
                        h("dd", {}, line.value),
                    ),
                ),
            ),
        );
    else card.append(h("p", { class: "muted" }, "Nothing to show yet."));

    const remove = h(
        "button",
        {
            class: "btn quiet push",
            "data-act": "remove",
            "aria-label": `Remove ${name}`,
        },
        leaving ? "Removing…" : "Remove",
    );
    remove.disabled = leaving;
    card.append(
        h(
            "div",
            { class: "card-foot" },
            h(
                "a",
                {
                    class: "btn",
                    "data-act": "open",
                    href: linkInto(app.app, app.card?.link),
                },
                "Open",
            ),
            failed &&
                h("button", { class: "btn", "data-act": "retry" }, "Retry"),
            remove,
        ),
    );
    return card;
};

/** The cards on the page, with what each was drawn from. */
const cards = new Map<string, { el: HTMLElement; drawn: string }>();
let appsNote = "";

const renderApps = () => {
    // Until the supervisor has answered, the placeholders stay.
    if (!feed) return;
    const box = $("apps");
    if (box.hasAttribute("aria-busy")) {
        box.removeAttribute("aria-busy");
        box.replaceChildren();
    }
    const apps = feed.signedIn ? feed.apps : [];
    for (const app of apps) {
        const drawn = JSON.stringify([app, pending.has(app.app)]);
        const old = cards.get(app.app);
        if (old?.drawn === drawn) continue;
        const el = buildCard(app);
        if (old) {
            // A card is drawn again as a whole; the button the user was on
            // keeps the focus.
            const act =
                old.el.contains(document.activeElement) &&
                (document.activeElement as HTMLElement).dataset.act;
            old.el.replaceWith(el);
            if (act)
                el.querySelector<HTMLElement>(`[data-act="${act}"]`)?.focus();
        } else box.append(el);
        cards.set(app.app, { el, drawn });
    }
    for (const [name, card] of cards)
        if (!apps.some((app) => app.app === name)) {
            card.el.remove();
            cards.delete(name);
        }

    const note = !feed.signedIn ? "out" : apps.length ? "" : "none";
    if (note === appsNote) return;
    appsNote = note;
    box.querySelector(".empty")?.remove();
    if (note === "out")
        box.append(
            h(
                "div",
                { class: "empty" },
                h("span", { class: "grow" }, "Sign in to see your apps here, live."),
                signInButton(),
            ),
        );
    if (note === "none")
        box.append(
            h(
                "div",
                { class: "empty" },
                "You have no apps here yet. Pick one from Featured apps.",
            ),
        );
};

const renderFeatured = () => {
    const usable = !!feed?.signedIn && !ended;
    for (const [app, listed] of catalogue) {
        const button = listed.row.querySelector<HTMLButtonElement>(
            '[data-act="install"]',
        );
        if (!button) continue;
        const installed =
            usable && feed!.apps.some((mine) => mine.app === app);
        const working = pending.has(app);
        say(
            button,
            installed ? "Installed" : working ? "Installing…" : "Install",
        );
        button.disabled = !usable || installed || working;
        button.classList.toggle("done", installed);
        button.classList.toggle("primary", !installed);
    }
};

// ---------------------------------------------------------------------
// Activity: the feed's notices, newest first. They are kept for the life
// of the page only: nothing is fetched and nothing is stored, so a reload
// starts empty. History across reloads comes when the node stores history.

const KEEP = 50;

const renderActivity = (notices: LiveNotice[]) => {
    if (!feed) return;
    const list = $("activity");
    for (const el of list.querySelectorAll(".skeleton")) el.remove();
    for (const notice of notices) {
        const time = h(
            "time",
            {
                datetime: new Date(notice.time).toISOString(),
                "data-t": String(notice.time),
                title: `Block ${count(notice.block)}`,
            },
            ago(notice.time),
        );
        list.prepend(
            h(
                "li",
                { class: "notice new", "data-app": notice.app },
                h(
                    "a",
                    { href: linkInto(notice.app, notice.link) },
                    mark(notice.app),
                    h(
                        "span",
                        { class: "grow" },
                        h("strong", {}, notice.title),
                        notice.text &&
                            h("span", { class: "memo" }, notice.text),
                        h(
                            "span",
                            { class: "meta" },
                            `${nameOf(notice.app)} · `,
                            time,
                        ),
                    ),
                ),
            ),
        );
    }
    while (list.children.length > KEEP) list.lastElementChild!.remove();
    const empty = $("activity-empty");
    empty.hidden = list.children.length > 0;
    say(
        empty,
        feed.signedIn
            ? "Nothing has happened since you opened this page. What your apps tell you appears here as it happens."
            : "Sign in to see what happens in your apps.",
    );
};

// ---------------------------------------------------------------------
// How this page loaded: the supervisor's counters, in words.

const renderStats = () => {
    const stats = $("stats") as HTMLDetailsElement;
    if (!stats.open) return;
    const painted = performance.getEntriesByName("first-contentful-paint")[0];
    const rows: [string, string][] = [];
    if (painted) rows.push(["Page on screen after", ms(painted.startTime)]);
    if (reached.answered !== undefined)
        rows.push(["Supervisor answered after", ms(reached.answered)]);
    if (reached.live !== undefined)
        rows.push(["Live after", ms(reached.live)]);
    const counters = feed?.counters;
    if (counters) {
        rows.push(
            ["Questions asked of the node", count(counters.queries)],
            ["Sent to the node", bytes(counters.bytesSent)],
            ["Received from the node", bytes(counters.bytesReceived)],
            ["Blocks announced", count(counters.blocks)],
            ["Events of your apps", count(counters.events)],
        );
        for (const plugin of counters.plugins) {
            const name = nameOf(plugin.app);
            if (plugin.loadMs !== undefined)
                rows.push([`${name}: plugin ready in`, ms(plugin.loadMs)]);
            rows.push([
                `${name}: calls into its plugin`,
                `${count(plugin.calls)} (${ms(plugin.callMs)} in all)`,
            ]);
        }
    } else rows.push(["Supervisor", "not heard from yet"]);
    const drawn = JSON.stringify(rows);
    const list = $("stats-list");
    if (list.dataset.drawn === drawn) return;
    list.dataset.drawn = drawn;
    list.replaceChildren(
        ...rows.map(([label, value]) =>
            h("div", {}, h("dt", {}, label), h("dd", {}, value)),
        ),
    );
};

// ---------------------------------------------------------------------

const render = (notices: LiveNotice[] = []) => {
    renderStatus();
    renderAccount();
    renderApps();
    renderFeatured();
    renderActivity(notices);
    renderStats();
};

let flashTimer: ReturnType<typeof setTimeout> | undefined;
const flash = (text: string) => {
    const el = $("flash");
    el.textContent = text;
    el.hidden = false;
    clearTimeout(flashTimer);
    flashTimer = setTimeout(() => (el.hidden = true), 8000);
};

// ---------------------------------------------------------------------
// The feed

const subscribe = () => {
    if (!supervisor) return;
    stopFeed?.();
    feed = undefined;
    ended = undefined;
    latest = undefined;
    render();
    stopFeed = supervisor.subscribeLiveApps(
        (next) => {
            // Somebody else signed in (or nobody is): what the page holds
            // of the account before is not theirs to see.
            if (feed && feed.user !== next.user) {
                $("activity").replaceChildren();
                latest = undefined;
            }
            feed = next;
            if (next.user) warmAhead(next);
            reached.answered ??= performance.now();
            if (next.connection === "open") reached.live ??= performance.now();
            if (next.block !== undefined && next.time !== undefined)
                latest = { block: next.block, time: next.time };
            render(next.notices);
        },
        (message) => {
            ended = { refused: message === notGranted, text: message };
            render();
        },
    );
};

// Someone signed in is likely to open one of their apps next: once the page
// has its first answer and the browser is idle, the supervisor is asked to
// fetch ahead what those apps are made of (their installed apps first, then
// the featured ones). Whether it does is the supervisor's to decide, and it
// never does for a visitor; this page is not even given the supervisor's
// frame for one (`connect`).
let askedAhead = false;
const warmAhead = (first: LiveFeed) => {
    if (askedAhead) return;
    askedAhead = true;
    const apps = [...new Set([...first.apps.map((a) => a.app), ...catalogue.keys()])].filter(
        (app) => app !== SELF,
    );
    const ask = () => void supervisor?.warm(apps);
    if ("requestIdleCallback" in window) window.requestIdleCallback(ask, { timeout: 5000 });
    else setTimeout(ask, 2000);
};

/** Starts one failed app again; the others, and the feed, are not touched. */
const retry = (app: string) =>
    supervisor
        ?.retryApp(app)
        .catch((e) =>
            flash(
                `${nameOf(app)} could not be tried again: ${e instanceof Error ? e.message : String(e)}`,
            ),
        );

/** Installs or removes an app at the user's word; the feed then shows it. */
const change = async (what: "install" | "remove", app: string) => {
    if (!supervisor || pending.has(app)) return;
    const name = nameOf(app);
    pending.add(app);
    render();
    try {
        await (what === "install"
            ? supervisor.installApp(app)
            : supervisor.removeApp(app));
    } catch (e) {
        flash(
            `${name} could not be ${what === "install" ? "installed" : "removed"}: ${e instanceof Error ? e.message : String(e)}`,
        );
    } finally {
        pending.delete(app);
        render();
    }
};

document.addEventListener("click", (event) => {
    const target = (event.target as Element).closest<HTMLElement>("[data-act]");
    if (!target) return;
    const app = target.closest<HTMLElement>("[data-app]")?.dataset.app;
    switch (target.dataset.act) {
        case "sign-in":
            // The accounts, to choose one or make one; back to this page.
            return void account.switchTo(undefined, here());
        case "install":
        case "remove":
            return void (app && change(target.dataset.act, app));
        case "retry":
            // The one app, by itself.
            return void (app && retry(app));
        case "resubscribe":
            return subscribe();
    }
});

$("stats").addEventListener("toggle", renderStats);
setInterval(renderClock, 1000);

// The header says "Home" (index.html), with the account's name at the
// right. It does not show the root domain: this page is not served from
// it. The network's real name will come from the branding service, through
// the supervisor; the page fetches nothing for it.

// The library that reaches the supervisor is asked for as this file runs
// (index.html names it as a module preload, so it is here already or on
// its way); nothing below waits for it to draw the placeholders.
const library = import("@psibase/common-lib");
// It may not load: the rejection is handled in `connect`.
library.catch(() => {});

let connected = false;
/**
 * Reaches the supervisor and subscribes to the feed. Called by main.ts once
 * the node has said someone is signed in: the supervisor's frame sends a
 * visitor to sign in, so it is never made for one.
 */
/**
 * The way to the dock (gofractally/psibase#2444, an experiment), for someone signed in, on a network that has it:
 * asked of this page's own service (`installed`: the dock's site has a front page). No dock: no link.
 */
const showDesktopLink = () => {
    const link = document.getElementById("desktop-link") as HTMLAnchorElement | null;
    if (!link) return;
    void fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `query { dock: installed(account: "${DOCK_APP}") }` })
        .then((reply) => reply.json())
        .then((answer: { data?: { dock?: unknown } }) => {
            if (answer.data?.dock !== true) return;
            link.href = account.links.desktop();
            link.hidden = false;
        })
        .catch(() => undefined);
};

export const connect = () => {
    if (connected) return;
    connected = true;
    showDesktopLink();
    setTimeout(() => {
        slow = true;
        renderStatus();
    }, 10000);
    library
        .then(({ getSupervisor, clientPlugin, LIVE_APPS_NOT_GRANTED }) => {
            notGranted = LIVE_APPS_NOT_GRANTED;
            supervisor = getSupervisor({ progress: false }); // this page says "Connecting…" itself
            subscribe();
            // The network's apps, from this page's own client plugin
            // (gofractally/psibase#2438): only here, so only for someone
            // signed in. A visitor's page has no plugin and no section.
            showApps(clientPlugin() as unknown as AppsPlugin, $("network-apps"), location);
        })
        .catch(() => {
            // The supervisor's library could not be loaded: the page stays
            // on its placeholders, saying it is connecting.
            slow = true;
            renderStatus();
        });
};
