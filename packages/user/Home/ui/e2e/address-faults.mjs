// address-faults.mjs: FAULTS PLANTED IN HOW HOME'S PAGE KEEPS THE ADDRESS AND THE VIEW TOGETHER (src/main.ts), each
// built as Home's own page on the dummy hooks (vite.played.config.mts) and walked by address-views.mjs on its made-up
// network, which must turn red. The engine, and how a run is read, is mock-faults.mjs.
//
//   node e2e/address-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
//
// A fault is one change of the sources that leaves every name and signature as it is. It is planted in a COPY of the
// page's sources (index.html, opener.html and src/, in a scratch folder inside this package's .tmp), never in the
// tree's own files; the scratch folder is removed when the run ends, however it ends.
import { faultRun } from "./mock-faults.mjs";

const MAIN = "src/main.ts";

const FAULTS = [
    // ---- a press on an icon ----
    {
        name: "the App Store's icon opens nothing",
        file: MAIN,
        find: "            closePanel();\n            // (THE STORE'S ICON IS AN APP'S ICON LIKE ANY OTHER",
        put: "            closePanel();\n            if (app === STORE_APP) return draw();\n            // (THE STORE'S ICON IS AN APP'S ICON LIKE ANY OTHER",
    },
    {
        name: "an app's icon opens nothing but the store's",
        file: MAIN,
        find: "            closePanel();\n            // (THE STORE'S ICON IS AN APP'S ICON LIKE ANY OTHER",
        put: "            closePanel();\n            if (app !== STORE_APP) return draw();\n            // (THE STORE'S ICON IS AN APP'S ICON LIKE ANY OTHER",
    },
    // ---- the tab's history ----
    {
        name: "an app brought to the front takes the place of the entry the person was at",
        file: MAIN,
        find: '    if (push && url !== `${location.pathname}${location.search}${location.hash}`) history.pushState(null, "", url);\n    opened(desk, app, route);',
        put: '    if (push && url !== `${location.pathname}${location.search}${location.hash}`) history.replaceState(null, "", url);\n    opened(desk, app, route);',
    },
    {
        name: "Back to the dock's own address leaves the app in front",
        file: MAIN,
        find: "    } else {\n        drawDesktop();\n        showDesktop(false);\n    }\n});",
        put: "    } else drawDesktop();\n});",
    },
    {
        name: "Forward to an app whose page is loaded shows the home screen",
        file: MAIN,
        find: "    else if (at) {\n        // The frame is where the browser put it",
        put: "    else if (at && !frames.has(at.app)) {\n        // The frame is where the browser put it",
    },
    // ---- an address, loaded by itself ----
    {
        name: "an app's address, loaded by itself, shows the home screen",
        file: MAIN,
        find: "    const at = parse(location.pathname, location.search, location.hash);\n    if (at) show(at.app, at.path, false);\n    const as = who;",
        put: "    const at = parse(location.pathname, location.search, location.hash);\n    if (at && !at.app) show(at.app, at.path, false);\n    const as = who;",
    },
    // ---- nothing thrown ----
    {
        name: "an error is thrown whenever an app is brought to the front",
        file: MAIN,
        find: "    save();\n    draw();\n    keyboardTo(app);\n};",
        put: '    save();\n    draw();\n    keyboardTo(app);\n    queueMicrotask(() => {\n        throw new Error("planted");\n    });\n};',
    },
];

await faultRun({ faults: FAULTS, walk: "address-views.mjs", me: "address-faults.mjs", scratchName: "address-faults", documents: ["index.html", "opener.html"], config: "vite.played.config.mts", env: { root: "HOME_PLAYED_ROOT", out: "HOME_PLAYED_OUT" } });
