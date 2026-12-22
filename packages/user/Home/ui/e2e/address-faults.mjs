// address-faults.mjs: FAULTS PLANTED IN HOW HOME'S PAGE KEEPS THE ADDRESS AND THE VIEW TOGETHER (src/main.ts,
// src/place.ts, src/settings-core.ts) AND IN THE SHARED LIBRARY'S PART OF IT (common-lib src/dock.ts: a framed page
// gets no entries of its own in the tab's history, and the dock is told). Each is built as Home's own page on the
// dummy hooks (vite.played.config.mts), or as the library's account module, and walked by address-views.mjs on its
// made-up network, which must turn red. The engine, and how a run is read, is mock-faults.mjs.
//
//   node e2e/address-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
//
// A fault is one change of the sources that leaves every name and signature as it is. It is planted in a COPY of the
// sources (the page's: index.html, opener.html and src/; the library's: its src/, the config that builds the account
// module and its package file; both in a scratch folder inside this package's .tmp), never in the tree's own files;
// the scratch folder is removed when the run ends, however it ends.
//
// `parts`: the parts of the walk a fault is walked on (the walk is long; a fault is in what only those parts go
// through). `unseen`: where one engine cannot show a fault, and why.
import path from "node:path";
import { fileURLToPath } from "node:url";

import { faultRun } from "./mock-faults.mjs";

const MAIN = "src/main.ts";
const PLACE = "src/place.ts";
const DOCK = "src/dock.ts";
const lib = (name, find, put, more = {}) => ({ name, library: true, file: DOCK, find, put, ...more });

const SAID = "                place.followed(placeOf(app, m.path), carriesOf(app), m.type === \"pushed\");";
const PUSHED = "        post({ type: \"pushed\", path: here(), title: document.title, entry: places.at });";
const STEPPED_LOAD = "    if (!made && elsewhere) loadAnew(at.app, frame, at.path, \"stepped\");\n    stampEntry(at.app);";

const FAULTS = [
    // ---- a press on an icon, a row of a menu, a link ----
    {
        name: "the App Store's icon opens nothing",
        file: MAIN,
        find: "            closePanel();\n            // (THE STORE'S ICON IS AN APP'S ICON LIKE ANY OTHER",
        put: "            closePanel();\n            if (app === STORE_APP) return draw();\n            // (THE STORE'S ICON IS AN APP'S ICON LIKE ANY OTHER",
        parts: "2",
    },
    {
        name: "an app's icon opens nothing but the store's",
        file: MAIN,
        find: "            closePanel();\n            // (THE STORE'S ICON IS AN APP'S ICON LIKE ANY OTHER",
        put: "            closePanel();\n            if (app !== STORE_APP) return draw();\n            // (THE STORE'S ICON IS AN APP'S ICON LIKE ANY OTHER",
        parts: "1,3,4,5,6",
    },
    { name: "a row of the bar's menu that names an app opens nothing", file: MAIN, find: '        return show(t.dataset.open, t.dataset.path, true, undefined, "pressed");', put: "        return;", parts: "8" },
    { name: "a link to a place of another app opens that app where it was", file: MAIN, find: "            return openFor(app, m.app, isRoute(m.path) ? m.path : undefined);", put: "            return openFor(app, m.app, undefined);", parts: "10" },
    { name: "the dock loads nothing a page asks it to", file: MAIN, find: '            return void loadAnew(app, page.frame, ruling.go, (m as { pressed?: unknown }).pressed === true ? "pressed" : "same");', put: "            return;", parts: "6" },
    // ---- the tab's history: the dock's own moves ----
    {
        name: "an app brought to the front takes the place of the entry the person was at",
        file: MAIN,
        find: "    if (push) place.moved(url, carriesOf(app));\n    opened(desk, app, route);",
        put: "    if (push) place.corrected(url, carriesOf(app));\n    opened(desk, app, route);",
        parts: "1,2,8",
    },
    { name: "Back to the dock's own address leaves the app in front", file: MAIN, find: "    if (!at) {\n        drawDesktop();\n        return showDesktop(false);\n    }\n    const frame = frames.get(at.app);", put: "    if (!at) return drawDesktop();\n    const frame = frames.get(at.app);", parts: "1,3,4,5,6,7" },
    {
        name: "Back or Forward to an app whose page is loaded shows the home screen",
        file: MAIN,
        find: "    const frame = frames.get(at.app);\n    // (Through `show` for one that is not loaded",
        put: "    const frame = frames.get(at.app);\n    if (frame) {\n        drawDesktop();\n        return showDesktop(false);\n    }\n    // (Through `show` for one that is not loaded",
        parts: "1,2,3,4,5,6,7,8,9",
    },
    // ---- an address, loaded by itself ----
    {
        name: "an app's address, loaded by itself, shows the home screen",
        file: MAIN,
        find: "    const at = addressed();\n    if (at) show(at.app, at.path, false);\n    const as = who;",
        put: "    const at = addressed();\n    if (at && !at.app) show(at.app, at.path, false);\n    const as = who;",
        parts: "1,2,3,4,5,6,9",
    },
    // ---- what a page says of its place ----
    { name: "the address does not follow what a page says of its place", file: MAIN, find: SAID, put: "", parts: "2,3,4,5,7,9" },
    { name: "a page's move within itself adds no entry", file: MAIN, find: SAID, put: SAID.replace('m.type === "pushed"', "false"), parts: "2,3,4,7,8" },
    { name: "every word a page says of its place adds an entry", file: MAIN, find: SAID, put: SAID.replace('m.type === "pushed"', "true"), parts: "9" },
    { name: "a page's move to the address the tab is at adds an entry", file: PLACE, find: "        write(url, carries, adds && url !== here());", put: "        write(url, carries, adds);", parts: "5" },
    { name: "a press on a link in a page adds no entry", file: MAIN, find: '(m as { pressed?: unknown }).pressed === true ? "pressed" : "same");', put: '(m as { pressed?: unknown }).pressed === true ? "same" : "same");', parts: "6" },
    // ---- Back and Forward inside an app ----
    { name: "Back to a place of the frame in front tells the page nothing", file: MAIN, find: '        tell(at.app, { type: "place", path: at.path, entry: n });\n', put: "", parts: "2,3,4,5" },
    { name: "Back inside an app loads its page again", file: MAIN, find: "    const made = carries.load !== undefined && carries.load === loadOf.get(frame);", put: "    const made = false && carries.load === loadOf.get(frame);", parts: "3,4,5" },
    { name: "the place told does not say which place of the page it is", file: MAIN, find: '        tell(at.app, { type: "place", path: at.path, entry: n });', put: '        tell(at.app, { type: "place", path: at.path, entry: 0 });', parts: "3" },
    { name: "a frame made since the entry is left where it is", file: MAIN, find: STEPPED_LOAD, put: "    stampEntry(at.app);", parts: "3,4,5,6" },
    { name: "a frame made since the entry is told the place of a document that is gone", file: MAIN, find: "    const made = carries.load !== undefined && carries.load === loadOf.get(frame);", put: "    const made = carries.load !== undefined;", parts: "6" },
    // ---- the keyboard ----
    {
        name: "Back or Forward brings a loaded app to the front and leaves the keyboard with the dock",
        file: MAIN,
        find: "    draw();\n    // (THE APP IN FRONT HAS THE KEYBOARD, by Back and Forward as by any other way to the front: `keyboardTo`.)\n    keyboardTo(at.app);\n});",
        put: "    draw();\n});",
        parts: "13",
    },
    // ---- Settings ----
    { name: "the address of Settings shows the home screen", file: MAIN, find: "const settingsWanted = () => (who && apart === undefined && !active && !desk.welcome ? settingsHere() : undefined);", put: "const settingsWanted = () => (who && apart === undefined && !active && !desk.welcome && !who ? settingsHere() : undefined);", parts: "12" },
    { name: "Settings takes the place of the entry the person was at", file: MAIN, find: "    if (!settingsHere()) place.moved(settingsAddress());", put: "    if (!settingsHere()) place.corrected(settingsAddress(), null);", parts: "12" },
    { name: "a section of Settings takes the place of the entry the person was at", file: MAIN, find: "        else place.moved(settingsAddress(section), narrow ? { settingsList: true } : null);", put: "        else place.corrected(settingsAddress(section), null);", parts: "12" },
    { name: "a section's address shows the first section", file: "src/settings-core.ts", find: "    return { section: isSection(at.word) ? at.word : SECTIONS[0].id, list: !narrow, back: narrow };", put: "    return { section: SECTIONS[0].id, list: !narrow, back: narrow };", parts: "12" },
    // ---- a page that floods ----
    // (TWO THINGS KEEP THE DOCK'S ADDRESS RIGHT AFTER A FLOOD, and either can be enough for this walk: the budget keeps
    // the dock's own writes clear of what the browser refuses, and a write that was refused all the same is tried
    // again, which is in time or not as the browser's ten seconds fall. The budget alone is held by src/place.test.ts,
    // where time is the test's own; here the fault is that BOTH are gone, which each engine shows (the walk's Chromium
    // is started with its own guard against a flood left on), and that the second is gone, which shows where the
    // browser counts the page's own frame with the dock's.)
    {
        name: "what is written for apps' pages has no budget, and a write the browser refused is not tried again",
        file: PLACE,
        find: "        if (spent.length >= PAGE_WRITES) return owe(",
        put: "        if (spent.length >= Infinity) return owe(",
        also: [{ file: PLACE, find: "        if (tries < RETRIES) owe({ url, carries, adds, page: false, tries: tries + 1 }, RETRY_MS);\n", put: "" }],
        parts: "11",
    },
    {
        name: "a write the browser refused is not tried again",
        file: PLACE,
        find: "        if (tries < RETRIES) owe({ url, carries, adds, page: false, tries: tries + 1 }, RETRY_MS);\n",
        put: "",
        parts: "11",
        unseen: { chromium: "Chromium counts each frame's writes by itself, and with the budget the dock's own never come near what it refuses" },
    },
    // ---- nothing thrown ----
    {
        name: "an error is thrown whenever an app is brought to the front",
        file: MAIN,
        find: "    save();\n    draw();\n    keyboardTo(app);\n};",
        put: '    save();\n    draw();\n    keyboardTo(app);\n    queueMicrotask(() => {\n        throw new Error("planted");\n    });\n};',
    },
    { name: "an error is thrown when Settings is opened", file: MAIN, find: "    if (!settingsHere()) place.moved(settingsAddress());\n    showDesktop(false);", put: '    if (!settingsHere()) place.moved(settingsAddress());\n    queueMicrotask(() => {\n        throw new Error("planted");\n    });\n    showDesktop(false);', parts: "12" },
    // ---- THE LIBRARY (common-lib src/dock.ts) ----
    lib("the library: a page's move within itself is said as its place written again", PUSHED, "        moved();", { parts: "2,3,4" }),
    lib(
        "the library: a page's `replaceState` is said as a move",
        "        places.write(state, url);\n        places.kept.set(places.at, state);\n        moved();",
        `        places.write(state, url);\n        places.kept.set(places.at, state);\n${PUSHED}`,
        { parts: "9" },
    ),
    lib("the library: a push made while the page is told a place is said as a move", "        if (places.told) return moved();\n", "", { parts: "10" }),
    lib("the library: a page that gave its own way to a place is sent `popstate` as well", "                    if (handler) return void (path !== here() && handler(path));", "                    if (handler && path !== here()) handler(path);", { parts: "4" }),
    lib("the library: a page told a place is not called by the way it gave", "                    if (handler) return void (path !== here() && handler(path));", "                    if (handler) return;", { parts: "4" }),
    lib("the library: a page told a place hears no `popstate`", '                    window.dispatchEvent(new PopStateEvent("popstate", { state: kept }));\n', "", { parts: "3" }),
    lib("the library: the address is not written for a place told", "                    places.write(kept, path);\n", "", { parts: "3" }),
    lib("the library: a place is told with nothing of what the page kept for it", "                    const kept = places.kept.get(places.at) ?? null;", "                    const kept = null;", { parts: "3" }),
    lib("the library: a press on a link is not said to be one", "        goShown(to.path, event.isTrusted);", "        goShown(to.path);", { parts: "6" }),
];

const here = path.dirname(fileURLToPath(import.meta.url));
await faultRun({
    faults: FAULTS,
    walk: "address-views.mjs",
    me: "address-faults.mjs",
    scratchName: "address-faults",
    documents: ["index.html", "opener.html"],
    config: "vite.played.config.mts",
    env: { root: "HOME_PLAYED_ROOT", out: "HOME_PLAYED_OUT" },
    library: { folder: path.join(here, "../../../CommonApi/common/packages/common-lib"), files: ["vite.account.config.ts", "tsconfig.json", "package.json"], config: "vite.account.config.ts", built: "dist/account.js", env: "ACCOUNT_JS" },
});
