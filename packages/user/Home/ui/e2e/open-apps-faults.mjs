// THE OPEN APPS IN THE NETWORK'S PANEL, WITH FAULTS PLANTED: which checks of the walk of the dummy-hooks page
// (open-apps-mock.mjs) does each fault turn red, and is there a fault for every check? How it is run, and what it
// says: mock-faults.mjs.
//
//   node e2e/open-apps-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/** Which apps are open, their order, and what a close takes away. */
const OPEN = "src/open-apps.ts";
/** The panel as drawn. */
const PANEL = "src/net-panel.ts";
/** What is left of the stars of before. */
const STARS = "src/starred.ts";
/** Home's own style sheet. */
const DOCK = "src/dock.css";
/** The dummy-hooks page's own: what stands around the panel there. */
const MOCK = "src/launcher-mock.tsx";
/** What is under an open panel: the one rule both pages call. */
const UNDER = "src/panel-stage.ts";

const LIST = "return [...recent.filter((app) => deps.books.frames.has(app)), ...framed.filter((app) => !recent.includes(app))];";
const SEEN = "recent = [front, ...recent.filter((other) => other !== front)];";
const ENDS = "if (wasFront) deps.home();\n            else deps.draw();";
const ROWS = `...panel.open.map((app) => el("div", { class: "open-row" }, opens(app, "item", el("span", { class: "name" }, app.name)), close(app)))`;
const CELLS = `...panel.open.map((app) => el("div", { class: "open-cell" }, opens(app, "cell", el("span", {}, app.name)), close(app)))`;
const NONE = "const apps = !panel.open.length\n        ? [homeRow()]";
const GROUND = "    background: var(--bar); border: 1px solid var(--line); border-radius: 12px; box-shadow: var(--shadow);";
const FIRST = "const first = [...new Set(starred)].flatMap((name) => apps.filter((app) => app.app === name).slice(0, 1));";
const BOTH = "return [...first, ...apps.filter((app) => !first.includes(app))];";

/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- which apps are listed, and in what order ----
    { name: "the list is in the order the frames were made, not the most recent first", file: OPEN, find: LIST, put: "return framed;" },
    { name: "an app that has a frame is missing from the list (it was never in front)", file: OPEN, find: LIST, put: "return recent.filter((app) => deps.books.frames.has(app));" },
    { name: "the apps that were never in front come before those that were", file: OPEN, find: LIST, put: "return [...framed.filter((app) => !recent.includes(app)), ...recent.filter((app) => deps.books.frames.has(app))];" },
    { name: "an app brought to the front again keeps its old place", file: OPEN, find: SEEN, put: "if (!recent.includes(front)) recent = [front, ...recent];" },
    { name: "the app in front goes last", file: OPEN, find: SEEN, put: "recent = [...recent.filter((other) => other !== front), front];" },
    { name: "wide: the open apps are drawn in the opposite order", file: PANEL, find: ROWS, put: ROWS.replace("...panel.open.map(", "...[...panel.open].reverse().map(") },
    { name: "a phone: the open apps are drawn in the opposite order", file: PANEL, find: CELLS, put: CELLS.replace("...panel.open.map(", "...[...panel.open].reverse().map(") },
    { name: "a wide window gets the grid, a phone the list", file: PANEL, find: "        : panel.narrow\n", put: "        : !panel.narrow\n" },
    { name: "a phone: Home is the grid's last cell", file: PANEL, find: `home("cell", el("span", {}, "Home")), ${CELLS})]`, put: `${CELLS}, home("cell", el("span", {}, "Home")))]` },
    { name: "wide: Home's row stands over the open apps", file: PANEL, find: `, el("div", { class: "rule" }), homeRow()];`, put: `];\n    if (panel.open.length && !panel.narrow) apps.unshift(homeRow(), el("div", { class: "rule" }));` },

    // ---- which is marked ----
    { name: "the app in front is not marked", file: PANEL, find: `class: \`\${cls}\${inFront(app) ? " on" : ""}\`, type: "button", "data-open"`, put: `class: cls, type: "button", "data-open"` },
    { name: "the app in front is not said to be the current one", file: PANEL, find: `...(inFront(app) ? { "aria-current": "true" } : {}) }`, put: "}" },
    { name: "every open app is marked as the one in front", file: PANEL, find: "const inFront = (app: PanelApp) => app.app === panel.front;", put: "const inFront = (_app: PanelApp) => true;" },
    { name: "Home is marked while an app is in front", file: PANEL, find: `\${panel.front === undefined ? " on" : ""}`, put: " on" },
    { name: "Home is never marked", file: PANEL, find: `\${panel.front === undefined ? " on" : ""}`, put: "" },
    { name: "a marked row is drawn as any other", file: DOCK, find: ".item.on { background: var(--hi); }", put: ".item.on { }" },
    { name: "a phone: a marked cell has no ground of its own", file: DOCK, find: `body[data-width="narrow"] .cell.on { background: var(--hi); color: var(--text); }`, put: `body[data-width="narrow"] .cell.on { color: var(--text); }` },

    // ---- the close: where it is, what it is called ----
    { name: "wide: a row has no close", file: PANEL, find: ROWS, put: ROWS.replace(", close(app)))", "))") },
    { name: "a phone: a cell has no close", file: PANEL, find: CELLS, put: CELLS.replace(", close(app)))", "))") },
    { name: "wide: the close comes before the app's own button", file: PANEL, find: ROWS, put: `...panel.open.map((app) => el("div", { class: "open-row" }, close(app), opens(app, "item", el("span", { class: "name" }, app.name))))` },
    { name: "the close is not named for its app", file: PANEL, find: `"aria-label": closeLabel(app.name), title: closeLabel(app.name)`, put: `"aria-label": "Close", title: "Close"` },
    { name: "the close is not a button", file: PANEL, find: `el("button", { class: "close", type: "button", [NET_CLOSE]`, put: `el("span", { class: "close", [NET_CLOSE]` },
    { name: "the close is drawn only while the pointer is over its row", file: DOCK, find: ".close { flex: none; display: grid;", put: ".open-row:hover .close, .open-cell:hover .close { visibility: visible; }\n.close { visibility: hidden; flex: none; display: grid;" },
    { name: "a close's × is not drawn", file: DOCK, find: "background: none; color: var(--dim); font-size: 18px; line-height: 1; }", put: "background: none; color: transparent; font-size: 18px; line-height: 1; }" },
    { name: "a phone: a close's × is the colour of its round ground", file: DOCK, find: "background: var(--bar); color: var(--text); font-size: 15px;", put: "background: var(--bar); color: var(--bar); font-size: 15px;" },
    { name: "a phone: a close is smaller than a finger", file: DOCK, find: `body[data-width="narrow"] .close { width: 44px; height: 44px; font-size: 22px; }`, put: `body[data-width="narrow"] .close { width: 24px; height: 24px; font-size: 22px; }` },
    { name: "a phone: every close stands in the panel's corner, one over the other", file: DOCK, find: `body[data-width="narrow"] .open-cell { position: relative; min-width: 0; }`, put: `body[data-width="narrow"] .open-cell { min-width: 0; }` },
    { name: "a phone: a close is under its cell's own button", file: DOCK, find: `body[data-width="narrow"] .cell { display: grid; justify-items: center;`, put: `body[data-width="narrow"] .cell { position: relative; z-index: 1; display: grid; justify-items: center;` },
    { name: "a phone: a close hangs out of its cell", file: DOCK, find: "position: absolute; top: 0; right: 0; border-radius: 12px; background: none; }", put: "position: absolute; top: 0; right: -40px; border-radius: 12px; background: none; }" },

    // ---- what a press does ----
    { name: "a row's press names the app by its name, not its account", file: PANEL, find: `"data-open": app.app, title: app.about`, put: `"data-open": app.name, title: app.about` },
    { name: "every close closes the first open app", file: PANEL, find: "[NET_CLOSE]: app.app,", put: "[NET_CLOSE]: panel.open[0].app," },
    { name: "the close says which app by its name, not its account", file: PANEL, find: "[NET_CLOSE]: app.app,", put: "[NET_CLOSE]: app.name," },
    { name: "\"Get more apps\" is a press the page does not know", file: PANEL, find: `id: "net-store", "data-do": "net-store"`, put: `id: "net-store", "data-do": "net-shop"` },
    { name: "a close puts the panel away (the dummy-hooks page's own)", file: MOCK, find: "        open.close(closes.getAttribute(NET_CLOSE) ?? \"\");\n", put: "        open.close(closes.getAttribute(NET_CLOSE) ?? \"\");\n        closePanel();\n" },

    // ---- what is under the open panel: no key, and not read aloud; and it answers again when the panel is put away ----
    { name: "the stage under an open panel is never made inert", file: UNDER, find: `stage.toggleAttribute("inert", open);`, put: `stage.toggleAttribute("inert", false);` },
    { name: "the stage stays inert when the panel is put away", file: UNDER, find: `stage.toggleAttribute("inert", open);`, put: `if (open) stage.toggleAttribute("inert", true);` },
    { name: "the stage is not told that the panel is open (the dummy-hooks page's own)", file: MOCK, find: `    stageUnderPanel($("stage"), panelUp);\n`, put: "" },
    { name: "a press beside the panel leaves it open (the dummy-hooks page's own)", file: MOCK, find: "    if (!inPanel && panelUp) closePanel();\n", put: "" },

    // ---- what a close takes away ----
    { name: "close leaves the frame in the document", file: OPEN, find: "            frame.remove();\n", put: "" },
    { name: "close leaves the frame in the dock's record of frames", file: OPEN, find: "            frames.delete(app);\n", put: "" },
    { name: "close takes every app's frame out of the record", file: OPEN, find: "            frames.delete(app);\n", put: "            frames.clear();\n" },
    { name: "close leaves the page's title behind", file: OPEN, find: "        titles.delete(app);\n", put: "" },
    { name: "close leaves the page's height behind", file: OPEN, find: "        heights.delete(app);\n", put: "" },
    { name: "close leaves the page's hello behind (greeted)", file: OPEN, find: "        greeted.delete(app);\n", put: "" },
    { name: "close leaves the slot's word behind", file: OPEN, find: "        slots.delete(app);\n", put: "" },
    { name: "close takes the titles of every app", file: OPEN, find: "        titles.delete(app);\n", put: "        titles.clear();\n" },
    { name: "close of the app in front leaves the stage as it is: the home screen is not shown", file: OPEN, find: ENDS, put: "deps.draw();" },
    { name: "close of an app behind shows the home screen", file: OPEN, find: ENDS, put: "deps.home();" },
    { name: "the desk keeps the closed app's place (opened again, it is not at its first page)", file: OPEN, find: "            deps.unkept(app);\n", put: "" },
    { name: "an error is thrown after a close, when the app is gone", file: OPEN, find: "            deps.unkept(app);\n", put: `            deps.unkept(app);\n            queueMicrotask(() => {\n                throw new Error("planted");\n            });\n` },

    // ---- with no app open; the rest of the panel ----
    { name: "with no app open a sentence is drawn", file: PANEL, find: NONE, put: `const apps = !panel.open.length\n        ? [el("p", { class: "said" }, "No apps are open."), homeRow()]` },
    { name: "with no app open the empty list's rule is drawn", file: PANEL, find: NONE, put: "const apps = false\n        ? [homeRow()]" },
    { name: "with no app open Home is not there either", file: PANEL, find: NONE, put: "const apps = !panel.open.length\n        ? []" },
    { name: "the website is not the panel's last row", file: PANEL, find: "        ...panel.first,\n        ...apps,", put: `        ...panel.first,\n        el("a", { class: "item dim", href: panel.website.href, target: "_top" }, panel.website.label),\n        ...apps,` },
    { name: "drawing an open app's row reads what an app does not have (the page throws)", file: PANEL, find: `"data-open": app.app, title: app.about`, put: `"data-open": app.app, title: (app as unknown as { line: { text: string } }).line.text` },

    // ---- where the panel is, and how it looks ----
    { name: "wide: the panel lies over the bar", file: DOCK, find: ".panel { position: fixed; z-index: 26; top: calc(var(--top) + 4px);", put: ".panel { position: fixed; z-index: 26; top: 0;" },
    { name: "a phone: the panel comes up from the bottom", file: DOCK, find: "{ top: var(--top); left: 0; right: 0; width: auto; max-width: none;", put: "{ top: auto; bottom: 0; left: 0; right: 0; width: auto; max-width: none;" },
    { name: "a phone: the panel is a narrow box at the left", file: DOCK, find: "{ top: var(--top); left: 0; right: 0; width: auto; max-width: none;", put: "{ top: var(--top); left: 0; right: auto; width: 270px; max-width: none;" },
    { name: "the panel's ground is dark whatever the device says", file: DOCK, find: GROUND, put: GROUND.replace("var(--bar)", "#14181d") },
    { name: "the panel's ground is light whatever the device says", file: DOCK, find: GROUND, put: GROUND.replace("var(--bar)", "#ffffff") },

    // ---- the stars of before ----
    { name: "the seeding is applied to a home screen the person arranged", file: STARS, find: "const starred = settings && settings.launcher === undefined ? settings.favourites : undefined;", put: "const starred = settings ? settings.favourites : undefined;" },
    { name: "the seeding ignores the starred order (the starred first, in the dock's order)", file: STARS, find: FIRST, put: "const first = apps.filter((app) => starred.includes(app.app));" },
    { name: "the starred apps come last", file: STARS, find: BOTH, put: "return [...apps.filter((app) => !first.includes(app)), ...first];" },
    { name: "the apps that were not starred are lost", file: STARS, find: BOTH, put: "return first;" },
    { name: "the home screen is not seeded (the dummy-hooks page's own)", file: MOCK, find: "apps: seeded(apps, { ...(kept ? { launcher: kept } : {}), ...(starred ? { favourites: starred } : {}) }),", put: "apps," },
];

await faultRun({ faults: FAULTS, walk: "open-apps-mock.mjs", me: "open-apps-faults.mjs", scratchName: "open-apps-faults" });
