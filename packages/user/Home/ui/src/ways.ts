// THE PAGE `/ways.html`: "Ways to use <network>" (ways-core.ts has every word of it and why).
//
// A DOCUMENT OF ITS OWN, not a part of the dock's page: it has no bar and puts nothing in one. It is reached from
// the dock (a link in Settings and in the install card) and goes back to it with one link. It asks the network
// nothing and holds no session: what it shows is the same for everybody. How it looks is the person's choice, as
// for every page (`/common/preferences.js`, the first script of ways.html).
import { type LevelSeen, levelOf, nextLevel } from "./pwa-core";
import { type WayId, APP, COLUMNS, COLUMN_NAMES, COMPARE, LEAD, UNCHECKED_NOTE, networkOf, titleOf, uncheckedHere, way } from "./ways-core";
import "./ways.css";

type Child = Node | string;
const el = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string> = {}, ...children: Child[]) => {
    const node = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) node.setAttribute(name, value);
    node.append(...children);
    return node;
};

const list = (kind: "gets" | "costs", lines: readonly string[]) => el("ul", { class: `w-${kind}` }, ...lines.map((line) => el("li", {}, line)));

const body = (id: WayId) => {
    const w = way(id);
    return [el("p", { class: "w-what" }, w.what), el("p", { class: "w-for" }, el("b", {}, "Good for: "), w.goodFor), list("gets", w.gets), list("costs", w.costs)];
};

const now = () => el("p", { class: "w-now" }, "You are here");
const next = () => el("p", { class: "w-next" }, "The next step up");

const draw = (seen: LevelSeen) => {
    const network = networkOf(location.hostname);
    const using = levelOf(seen);
    const above = nextLevel(using);
    const tags = (id: WayId) => (using === id ? [now()] : above === id ? [next()] : []);
    const marks = (id: WayId): Record<string, string> => (using === id ? { "data-now": "" } : above === id ? { "data-next": "" } : {});
    document.title = titleOf(network);
    const card = (id: WayId) => el("section", { class: "w-card", id: `way-${id}`, ...marks(id) }, el("h2", {}, way(id).title), ...tags(id), ...body(id));
    const installed = card("installed");
    // (Installing is the dock's to do: its Settings have the press, where the browser allows one.)
    if (using === "web") installed.append(el("p", { class: "w-act" }, el("a", { class: "w-press", href: "/" }, "Install from Home"), el("small", {}, "In Home: the network menu, Install the app.")));
    const mode = (id: "light" | "full") =>
        el("section", { class: "w-mode", id: `way-${id}`, ...marks(id) }, el("h3", {}, way(id).title), ...tags(id), ...body(id), el("pre", {}, el("code", {}, APP.run[id])));
    const app = el(
        "section",
        { class: "w-card w-app", id: "way-app" },
        el("h2", {}, APP.title),
        el("p", { class: "w-what" }, APP.what),
        el("div", { class: "w-modes" }, mode("light"), mode("full")),
        // NOT A LINK: there is nothing to download, and the button's place says where the source is instead.
        el("div", { class: "w-act w-build" }, el("b", {}, APP.action), el("pre", {}, el("code", {}, `cd ${APP.path}\n${APP.build}`)), el("small", {}, APP.note)),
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
            el("div", { class: "w-cards" }, card("web"), installed, app),
            el("h2", { class: "w-side" }, "Side by side"),
            el("div", { class: "w-compare" }, table),
        ),
    );
};

const standalone = () => window.matchMedia("(display-mode: standalone)").matches || (navigator as { standalone?: boolean }).standalone === true;

// (Drawn at once with what the browser says; again if this page's own reply turns out to be marked by the app.)
const seen = (light: string | null): LevelSeen => ({ userAgent: navigator.userAgent, standalone: standalone(), light });
draw(seen(null));
fetch(location.pathname, { method: "HEAD", cache: "no-store" })
    .then((reply) => reply.headers.get("Psibase-Light"))
    .then((light) => light && draw(seen(light)))
    .catch(() => {});
