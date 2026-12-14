// THE PAGE `/ways.html`: "Ways to use <network>" (ways-core.ts has every word of it and why).
//
// A DOCUMENT OF ITS OWN, not a part of the dock's page: it has no bar and puts nothing in one. It is reached from
// the dock (a link in Settings; "How to build it" in the sheet "Improve your experience") and goes back to it with
// one link. It shows the network's name and logo as this device kept them (brand.ts) and, to an account that is signed in, the
// list of the desktop app's downloads in the network's Files (downloads.ts); for a visitor it asks nothing of another app. Its words differ only by browser and device. How it looks is the person's choice, as
// for every page (`/common/preferences.js`, the first script of ways.html).
import { whoOf } from "./asks";
import { brand } from "./brand";
import { downloadBlock, downloads } from "./downloads";
import { deviceNow, howTo, installing, shellKept } from "./how";
import { type Level, type LevelSeen, installedGains, keepsOf, levelOf, nextLevel } from "./pwa-core";
import { type Claims, type Mode, type WayId, APP, COLUMNS, COMPARE, COMPARE_NOTE, INSTALLED_NOTE, LEAD, MODES, NOT_BUILT, UNCHECKED_NOTE, columnName, networkOf, say, titleOf, titleOfWay, uncheckedHere, way } from "./ways-core";
import "./ways.css";

type Child = Node | string;
const el = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string> = {}, ...children: Child[]) => {
    const node = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) node.setAttribute(name, value);
    node.append(...children);
    return node;
};

/** Who "the provider" is: the network's root host. Every line of ways-core.ts is shown through `told` (its `say`). */
const host = networkOf(location.hostname);
const told = (line: string) => say(line, host);
const list = (kind: "gets" | "costs", lines: readonly string[]) => el("ul", { class: `w-${kind}` }, ...lines.map((line) => el("li", {}, told(line))));
const claimsOf = (said: Claims) => [el("p", { class: "w-what" }, told(said.what)), el("p", { class: "w-for" }, el("b", {}, "Good for: "), told(said.goodFor)), list("gets", said.gets), list("costs", said.costs)];

const now = () => el("p", { class: "w-now" }, "You are here");
const next = () => el("p", { class: "w-next" }, "The next step up");

let seenNow: LevelSeen;
let scrolled = false;
/** The parts of the page that are drawn again by themselves. */
const again: { installed?: () => void; download?: () => void } = {};
const draw = (seen: LevelSeen) => {
    seenNow = seen;
    // (The network by its own name, where its profile says one: brand.ts.)
    const network = brand.name ?? host;
    const device = deviceNow();
    const using = levelOf(seen);
    const above = nextLevel(using);
    // (A level a device can be at is a card, or a mode the app has; the mode that is not built is nobody's level.)
    const tags = (id: Level | "state") => (using === id ? [now()] : above === id ? [next()] : []);
    const marks = (id: Level | "state"): Record<string, string> => (using === id ? { "data-now": "" } : above === id ? { "data-next": "" } : {});
    document.title = titleOf(network);
    // (The installed card is called what installing is called on this device, with the technical name small beside it.)
    const card = (id: WayId, ...more: Child[]) =>
        el("section", { class: "w-card", id: `way-${id}`, ...marks(id) }, el("h2", {}, titleOfWay(id, device), ...(id === "installed" ? [" ", el("small", { class: "w-pwa" }, INSTALLED_NOTE)] : [])), ...tags(id), ...more);
    // HOW IT IS INSTALLED, shown for this browser and device beside what is gained (how.ts: the one example, the
    // dock's sheet and Settings show the same). In the desktop app there is nothing to install from: no example.
    // (THE FIRST REASON FIRST, said for this browser: what a tab forgets and the installed app keeps. pwa-core.ts.)
    const keeps = keepsOf(device);
    const claims = (said: Claims) => {
        const nodes = claimsOf(said);
        if (said !== way("installed")) return nodes;
        // (After the lead, what only the worker gives is said only where it holds the shell; the lesser points last.)
        nodes[2].replaceChildren(
            el("li", { class: "w-lead", id: "way-keeps" }, el("b", {}, keeps.title), " ", keeps.text),
            ...installedGains(shellKept()).map((gain) => el("li", gain.lesser ? { class: "w-lesser" } : {}, gain.text)),
        );
        return nodes;
    };
    const makeInstalled = () => card("installed", using === "web" || using === "installed" ? el("div", { class: "w-cols" }, el("div", {}, ...claims(way("installed"))), howTo(network)) : el("div", {}, ...claims(way("installed"))));
    const installed = makeInstalled();
    // ONLY THE PART THAT CHANGED IS DRAWN AGAIN (the browser offered its install question a moment after the load;
    // the list of downloads came): the page under the reader's eyes stays where it is.
    again.installed = () => document.getElementById("way-installed")?.replaceWith(makeInstalled());
    again.download = () => {
        document.getElementById("way-download")?.toggleAttribute("hidden", !downloads.shown());
        document.getElementById("get-downloads")?.replaceWith(downloadBlock({ id: "get", build: { href: "#way-build", words: APP.how } }));
    };
    const mode = (m: Mode) =>
        el(
            "section",
            { class: "w-mode", id: `way-${m.id}`, ...marks(m.id), ...(m.built ? {} : { "data-unbuilt": "" }) },
            el("h3", {}, m.title),
            ...(m.built ? tags(m.id) : [el("p", { class: "w-unbuilt" }, NOT_BUILT)]),
            el("p", { class: "w-brief" }, told(m.brief)),
            ...(m.built ? [...claims(m.built), el("pre", {}, el("code", {}, m.built.run))] : []),
        );
    const app = el(
        "section",
        { class: "w-card w-app", id: "way-app" },
        el("h2", {}, APP.title),
        el("p", { class: "w-what" }, told(APP.what)),
        el("div", { class: "w-modes" }, ...MODES.map(mode)),
        // THE DOWNLOAD for this platform, from the network's Files (downloads.ts: the sheet's same block), where one is
        // published; and how it is built from source, which is the way on every other platform.
        // (ONLY FOR AN ACCOUNT THAT IS SIGNED IN: a visitor's page asks nothing of the network's Files, and the part is not there.)
        el("div", { class: "w-get", id: "way-download", ...(downloads.shown() ? {} : { hidden: "" }) }, el("h3", {}, "Download"), downloadBlock({ id: "get", build: { href: "#way-build", words: APP.how } })),
        el("div", { class: "w-act w-build", id: "way-build" }, el("b", {}, APP.action), el("pre", {}, el("code", {}, `cd ${APP.path}\n${APP.build}`)), el("small", {}, APP.note)),
    );
    const table = el(
        "table",
        {},
        el("thead", {}, el("tr", {}, el("td", {}), ...COLUMNS.map((id) => el("th", { scope: "col" }, columnName(id, device))))),
        el("tbody", {}, ...COMPARE.map((row) => el("tr", {}, el("th", { scope: "row" }, row.what), ...COLUMNS.map((id) => el("td", { "data-way": columnName(id, device) }, told(row.cells[id])))))),
    );
    document.body.replaceChildren(
        el(
            "main",
            {},
            el("a", { class: "w-back", href: "/" }, "‹ Home"),
            el("h1", {}, titleOf(network)),
            el("p", { class: "w-lead" }, LEAD),
            ...(uncheckedHere(seen) ? [el("p", { class: "w-warn", id: "unchecked" }, told(UNCHECKED_NOTE))] : []),
            el("div", { class: "w-cards" }, card("web", ...claims(way("web"))), installed, app),
            el("h2", { class: "w-side" }, "Side by side"),
            el("div", { class: "w-compare" }, table),
            el("p", { class: "w-note" }, COMPARE_NOTE),
        ),
    );
    // (An address that names a part of the page, which was not there when the browser looked for it. ONCE: a page
    // drawn again under a reader is not moved.)
    if (!scrolled && location.hash.length > 1) document.getElementById(location.hash.slice(1))?.scrollIntoView();
    scrolled = true;
};

// (Drawn at once with what the browser says; again if this page's own reply turns out to be marked by the app.)
const seen = (light: string | null): LevelSeen => ({ userAgent: navigator.userAgent, standalone: installing.installed(), light });
draw(seen(null));
fetch(location.pathname, { method: "HEAD", cache: "no-store" })
    .then((reply) => reply.headers.get("Psibase-Light"))
    .then((light) => light && draw(seen(light)))
    .catch(() => {});
// (The browser offered its install question, or the app was installed: the example is another.)
installing.onChange(() => {
    // (Installed from this very page: the level is another, and so are the marks of every card. Else the one card.)
    if (installing.installed() !== seenNow.standalone) return draw({ ...seenNow, standalone: installing.installed() });
    again.installed?.();
});
// (The list of downloads came, or the network's own name did.)
let downloadsSaid = downloads.said();
downloads.onChange(() => {
    if (downloads.said() === downloadsSaid) return;
    downloadsSaid = downloads.said();
    again.download?.();
});
brand.onChange(() => draw(seenNow));
// WHO THIS PAGE IS OPEN AS: the node's word at this host (`/common/whoami`, Home's own). The downloads are listed
// for an account; for a visitor, or where the node does not say, they are not asked for.
fetch("/common/whoami", { cache: "no-store" })
    .then((reply) => (reply.ok ? reply.json() : undefined))
    .then((answer) => downloads.openAs(whoOf(answer)))
    .catch(() => {});
