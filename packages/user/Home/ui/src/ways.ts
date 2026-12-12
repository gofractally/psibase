// THE PAGE `/ways.html`: "Ways to use <network>" (ways-core.ts has every word of it and why).
//
// A DOCUMENT OF ITS OWN, not a part of the dock's page: it has no bar and puts nothing in one. It is reached from
// the dock (a link in Settings; "How to build it" in the sheet "Improve your experience") and goes back to it with
// one link. It asks the network nothing and holds no session: what it shows is the same for everybody. How it looks is the person's choice, as
// for every page (`/common/preferences.js`, the first script of ways.html).
import { howTo, installing } from "./how";
import { type Level, type LevelSeen, levelOf, nextLevel } from "./pwa-core";
import { type Claims, type Mode, type WayId, APP, COLUMNS, COLUMN_NAMES, COMPARE, COMPARE_NOTE, LEAD, MODES, NOT_BUILT, UNCHECKED_NOTE, networkOf, titleOf, uncheckedHere, way } from "./ways-core";
import "./ways.css";

type Child = Node | string;
const el = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string> = {}, ...children: Child[]) => {
    const node = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) node.setAttribute(name, value);
    node.append(...children);
    return node;
};

const list = (kind: "gets" | "costs", lines: readonly string[]) => el("ul", { class: `w-${kind}` }, ...lines.map((line) => el("li", {}, line)));
const claims = (said: Claims) => [el("p", { class: "w-what" }, said.what), el("p", { class: "w-for" }, el("b", {}, "Good for: "), said.goodFor), list("gets", said.gets), list("costs", said.costs)];

const now = () => el("p", { class: "w-now" }, "You are here");
const next = () => el("p", { class: "w-next" }, "The next step up");

let seenNow: LevelSeen;
const draw = (seen: LevelSeen) => {
    seenNow = seen;
    const network = networkOf(location.hostname);
    const using = levelOf(seen);
    const above = nextLevel(using);
    // (A level a device can be at is a card, or a mode the app has; the mode that is not built is nobody's level.)
    const tags = (id: Level | "state") => (using === id ? [now()] : above === id ? [next()] : []);
    const marks = (id: Level | "state"): Record<string, string> => (using === id ? { "data-now": "" } : above === id ? { "data-next": "" } : {});
    document.title = titleOf(network);
    const card = (id: WayId, ...more: Child[]) => el("section", { class: "w-card", id: `way-${id}`, ...marks(id) }, el("h2", {}, way(id).title), ...tags(id), ...more);
    // HOW IT IS INSTALLED, shown for this browser and device beside what is gained (how.ts: the one example, the
    // dock's sheet and Settings show the same). In the desktop app there is nothing to install from: no example.
    const installed = card("installed", using === "web" || using === "installed" ? el("div", { class: "w-cols" }, el("div", {}, ...claims(way("installed"))), howTo(network)) : el("div", {}, ...claims(way("installed"))));
    const mode = (m: Mode) =>
        el(
            "section",
            { class: "w-mode", id: `way-${m.id}`, ...marks(m.id), ...(m.built ? {} : { "data-unbuilt": "" }) },
            el("h3", {}, m.title),
            ...(m.built ? tags(m.id) : [el("p", { class: "w-unbuilt" }, NOT_BUILT)]),
            el("p", { class: "w-brief" }, m.brief),
            ...(m.built ? [...claims(m.built), el("pre", {}, el("code", {}, m.built.run))] : []),
        );
    const app = el(
        "section",
        { class: "w-card w-app", id: "way-app" },
        el("h2", {}, APP.title),
        el("p", { class: "w-what" }, APP.what),
        el("div", { class: "w-modes" }, ...MODES.map(mode)),
        // NOT A LINK: there is nothing to download, and the button's place says where the source is instead.
        el("div", { class: "w-act w-build", id: "way-build" }, el("b", {}, APP.action), el("pre", {}, el("code", {}, `cd ${APP.path}\n${APP.build}`)), el("small", {}, APP.note)),
    );
    const table = el(
        "table",
        {},
        el("thead", {}, el("tr", {}, el("td", {}), ...COLUMNS.map((id) => el("th", { scope: "col" }, COLUMN_NAMES[id])))),
        el("tbody", {}, ...COMPARE.map((row) => el("tr", {}, el("th", { scope: "row" }, row.what), ...COLUMNS.map((id) => el("td", { "data-way": COLUMN_NAMES[id] }, row.cells[id]))))),
    );
    document.body.replaceChildren(
        el(
            "main",
            {},
            el("a", { class: "w-back", href: "/" }, "‹ Home"),
            el("h1", {}, titleOf(network)),
            el("p", { class: "w-lead" }, LEAD),
            ...(uncheckedHere(seen) ? [el("p", { class: "w-warn", id: "unchecked" }, UNCHECKED_NOTE)] : []),
            el("div", { class: "w-cards" }, card("web", ...claims(way("web"))), installed, app),
            el("h2", { class: "w-side" }, "Side by side"),
            el("div", { class: "w-compare" }, table),
            el("p", { class: "w-note" }, COMPARE_NOTE),
        ),
    );
    // (An address that names a part of the page, which was not there when the browser looked for it.)
    if (location.hash.length > 1) document.getElementById(location.hash.slice(1))?.scrollIntoView();
};

// (Drawn at once with what the browser says; again if this page's own reply turns out to be marked by the app.)
const seen = (light: string | null): LevelSeen => ({ userAgent: navigator.userAgent, standalone: installing.installed(), light });
draw(seen(null));
fetch(location.pathname, { method: "HEAD", cache: "no-store" })
    .then((reply) => reply.headers.get("Psibase-Light"))
    .then((light) => light && draw(seen(light)))
    .catch(() => {});
// (The browser offered its install question, or the app was installed: the example is another.)
installing.onChange(() => draw({ ...seenNow, standalone: installing.installed() }));
