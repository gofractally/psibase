// HOME'S ACCOUNT MENU IN A WINDOW TOO SHORT FOR IT, WITH FAULTS PLANTED: which checks of the walk of the dummy-hooks
// page (account-menu-mock.mjs) does each fault turn red, and is there a fault for every check? How it is run, and
// what it says: mock-faults.mjs.
//
//   node e2e/account-menu-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/** Home's style sheet, and the dummy-hooks page's picture of the menu. */
const DOCK = "src/dock.css";
const MOCK = "src/account-menu-mock.ts";
/** The two lines of the style sheet that keep a panel in its room: every panel's, and a phone's. */
const WIDE = ".panel { position: fixed; z-index: 26; top: calc(var(--top) + 4px); width: 270px; max-width: calc(100vw - 16px); max-height: calc(100% - var(--top) - 12px); overflow: auto; overscroll-behavior: contain; padding: 6px;";
const PHONE = "top: var(--top); left: 0; right: 0; width: auto; max-width: none; max-height: calc(100% - var(--top) - env(safe-area-inset-bottom, 0px));";
const NO_FINGER = "Playwright's WebKit has no finger to drag: the wheel still moves the menu, and that is all it has";
/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- at every width ----
    { name: "the menu does not scroll: what does not fit is cut off", file: DOCK, find: WIDE, put: WIDE.replace("overflow: auto;", "overflow: hidden;") },
    // ---- a phone only ----
    { name: "on a phone the menu is as tall as what it holds", file: DOCK, find: PHONE, put: PHONE.replace(" max-height: calc(100% - var(--top) - env(safe-area-inset-bottom, 0px));", " max-height: none;") },
    { name: "on a phone the menu may be as tall as the window, the bar not taken off", file: DOCK, find: PHONE, put: PHONE.replace("max-height: calc(100% - var(--top) - env(safe-area-inset-bottom, 0px));", "max-height: 100%;") },
    { name: "on a phone the menu comes down over the bar", file: DOCK, find: PHONE, put: PHONE.replace("top: var(--top);", "top: 0;") },
    // ---- a wide window only ----
    { name: "on a wide window the menu is as tall as what it holds", file: DOCK, find: WIDE, put: WIDE.replace(" max-height: calc(100% - var(--top) - 12px);", "") },
    { name: "on a wide window the menu may be as tall as the window, the bar not taken off", file: DOCK, find: WIDE, put: WIDE.replace("max-height: calc(100% - var(--top) - 12px);", "max-height: 100%;") },
    { name: "on a wide window the menu comes down over the bar", file: DOCK, find: WIDE, put: WIDE.replace("top: calc(var(--top) + 4px);", "top: 0;") },
    // ---- a finger ----
    { name: "a finger on the menu moves nothing", file: DOCK, find: WIDE, put: WIDE.replace("overflow: auto;", "overflow: auto; touch-action: none;"), unseen: { webkit: NO_FINGER } },
    // ---- the dummy-hooks page's own ----
    { name: "a press on a row of the menu is not heard", file: MOCK, find: `closest<HTMLElement>("#panel-me button.item");`, put: `closest<HTMLElement>("#panel-me button.none");` },
    { name: "an error is thrown whenever the menu is drawn", file: MOCK, find: `    if (!state) return;\n`, put: `    if (!state) return;\n    queueMicrotask(() => {\n        throw new Error("planted");\n    });\n` },
];

await faultRun({ faults: FAULTS, walk: "account-menu-mock.mjs", me: "account-menu-faults.mjs", scratchName: "account-menu-faults" });
