// HOME'S QUESTION WHEN AN APP ASKS TO ACT IN THE BACKGROUND, AND ITS SWITCHES, WITH FAULTS PLANTED: which checks of
// the walk of the dummy-hooks page (background-mock.mjs) does each fault turn red, and is there a fault for every
// check? How it is run, and what it says: mock-faults.mjs.
//
//   node e2e/background-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/** The question's view, its style sheet, the rules, and the rows of Settings. */
const TSX = "src/background.tsx";
const CSS = "src/background.css";
const CORE = "src/background-core.ts";
const ROWS = "src/background-settings.ts";
/** Home's own style sheet: the rows of Settings, and every press, are drawn with it. */
const DOCK = "src/dock.css";
/** The dummy-hooks page's own: what it hands the rows of Settings. */
const MOCK = "src/launcher-mock.tsx";
/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- where the sheet is, and what it says ----
    { name: "the sheet stands over the bar", file: CSS, find: "#bg-ask { --bg-w: 520px; position: absolute; top: 0;", put: "#bg-ask { --bg-w: 520px; position: absolute; top: calc(-1 * var(--bar-h));" },
    { name: "the sheet stays at the page's top, however far the page is scrolled", file: CSS, find: ".bg-ask-root { position: sticky;", put: ".bg-ask-root { position: relative;" },
    { name: "the dimmed ground is only as tall as the sheet's words", file: CSS, find: "height: var(--bg-stage-h, 100%); display: flex;", put: "height: auto; display: flex;" },
    { name: "the title bar names the app by its account", file: TSX, find: `<b id="bg-ask-app">{app.name}</b>`, put: `<b id="bg-ask-app">{up.app}</b>` },
    { name: "the title bar has no mark of the app", file: TSX, find: `                <Mark app={{ app: up.app, name: app.name, about: "", icon: app.icon }} />\n`, put: "" },
    { name: "the title bar does not say what is asked", file: TSX, find: `                    <small id="bg-ask-what">{BACKGROUND_NAME}</small>\n`, put: "" },
    { name: "Home's name for what is asked is another", file: CORE, find: `BACKGROUND_NAME = "Background activity"`, put: `BACKGROUND_NAME = "Background sending"` },
    { name: "Home adds a sentence of its own under the reason", file: TSX, find: `                <p id="bg-ask-reason">{up.reason}</p>\n`, put: `                <p id="bg-ask-reason">{up.reason}</p>\n                <p>The app can then act for you while you are away.</p>\n` },
    { name: "a reason is cut after forty characters", file: TSX, find: `<p id="bg-ask-reason">{up.reason}</p>`, put: `<p id="bg-ask-reason">{up.reason.slice(0, 40)}</p>` },
    { name: "the reason is put in the page as markup", file: TSX, find: `<p id="bg-ask-reason">{up.reason}</p>`, put: `<p id="bg-ask-reason" dangerouslySetInnerHTML={{ __html: up.reason }} />` },
    { name: `"Not now" is drawn as a primary press too`, file: TSX, find: `<button id="bg-ask-not-now" className="press quiet"`, put: `<button id="bg-ask-not-now" className="press"` },
    // ---- how it looks ----
    { name: "the sheet is dark whatever the device is set to", file: CSS, find: "padding: 16px 14px 14px; background: var(--bar); color: var(--text);", put: "padding: 16px 14px 14px; background: #151923; color: #e8eaf0;" },
    { name: "the sheet is light whatever the device is set to", file: CSS, find: "padding: 16px 14px 14px; background: var(--bar); color: var(--text);", put: "padding: 16px 14px 14px; background: #ffffff; color: #14171f;" },
    { name: "the reason has the ground's colour", file: CSS, find: "#bg-ask-reason { margin: 0 0 16px;", put: "#bg-ask-reason { color: var(--bar); margin: 0 0 16px;" },
    { name: "on a narrow screen the sheet keeps its side margins", file: CSS, find: `body[data-width="narrow"] #bg-ask { padding: 0; }\n`, put: "" },
    { name: "a long name is kept on one line", file: CSS, find: "#bg-ask > header b { display: block; font-size: 14px; line-height: 1.3; overflow-wrap: anywhere; }", put: "#bg-ask > header b { display: block; font-size: 14px; line-height: 1.3; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }" },
    { name: "a reason is kept on one line", file: CSS, find: "font-size: 15px; line-height: 1.45; overflow-wrap: anywhere; }", put: "font-size: 15px; line-height: 1.45; white-space: nowrap; }" },
    { name: "on a phone a press is as small as on a desk", file: DOCK, find: `body[data-width="narrow"] .press { min-height: 44px; padding: 10px 16px; }\n`, put: "" },
    { name: "on a phone the × is as small as on a desk", file: CSS, find: `body[data-width="narrow"] #bg-ask .ask-x { width: 44px; height: 44px; }\n`, put: "" },
    { name: "the sheet slides on a device set to reduce motion", file: CSS, find: "@media (prefers-reduced-motion: reduce) { #bg-ask > header, #bg-ask-body { animation: none; } }", put: "" },
    // ---- the keyboard, and what is under the sheet ----
    { name: "the keyboard is not taken to the sheet", file: TSX, find: "        if (which) head.current?.focus({ preventScroll: true });", put: "        void which;" },
    { name: "the keyboard is not given back when the sheet goes", file: TSX, find: "            if (were?.isConnected) were.focus({ preventScroll: true });\n", put: "            void were;\n" },
    { name: "what is under the sheet is not told to stand back", file: TSX, find: "        under.current(true);\n", put: "" },
    { name: "what was under the sheet stands back still when the sheet is gone", file: TSX, find: "            under.current(false);\n", put: "" },
    { name: "a press on the dimmed ground closes the sheet", file: TSX, find: `<section id="bg-ask" role="dialog" aria-modal="true" aria-labelledby="bg-ask-app" aria-describedby="bg-ask-reason">`, put: `<section id="bg-ask" role="dialog" aria-modal="true" aria-labelledby="bg-ask-app" aria-describedby="bg-ask-reason" onClick={(event) => event.target === event.currentTarget && questions.answer("undecided")}>` },
    { name: "Escape does not close the sheet", file: TSX, find: `            if (event.key !== "Escape") return;`, put: `            if (event.key !== "Esc") return;` },
    { name: "the × does nothing", file: TSX, find: `aria-label={BACKGROUND_WORDS.close} onClick={() => questions.answer("undecided")}>`, put: `aria-label={BACKGROUND_WORDS.close} onClick={() => undefined}>` },
    { name: "an error is thrown when a sheet comes up, after it is drawn", file: TSX, find: "        under.current(true);\n", put: `        under.current(true);\n        queueMicrotask(() => {\n            throw new Error("planted");\n        });\n` },
    // ---- the answers ----
    { name: "closed, the supervisor is told nothing", file: CORE, find: "                void hooks.backgroundAnswer(up, answer, shown);\n", put: "" },
    { name: "closed is said as Not now", file: CORE, find: "void hooks.backgroundAnswer(up, answer, shown);", put: `void hooks.backgroundAnswer(up, "not-now", shown);` },
    { name: "the answers are never drawn dim", file: CSS, find: "#bg-ask .row .press { animation: bg-held 1.25s steps(1, end); }", put: "" },
    { name: "the answers are drawn whole before they are taken", file: CSS, find: "#bg-ask .row .press { animation: bg-held 1.25s steps(1, end); }", put: "#bg-ask .row .press { animation: bg-held .3s steps(1, end); }" },
    { name: "an answer is taken at once", file: CORE, find: "            if (shown < BACKGROUND_HOLD_MS) return false;\n", put: "" },
    { name: "the moment is counted from the first question that came", file: CORE, find: "            since = now();", put: "            since = since || now();" },
    { name: "the next question's answers are drawn as the first's were", file: TSX, find: `<div className="row" key={which}>`, put: `<div className="row">` },
    { name: `"Allow" is said as Not now`, file: TSX, find: `onClick={() => questions.answer("allow")}>`, put: `onClick={() => questions.answer("not-now")}>` },
    { name: `"Not now" is said as Allow`, file: TSX, find: `<button id="bg-ask-not-now" className="press quiet" type="button" onClick={() => questions.answer("not-now")}>`, put: `<button id="bg-ask-not-now" className="press quiet" type="button" onClick={() => questions.answer("allow")}>` },
    // ---- one at a time ----
    { name: "a question that comes takes the place of the one that is up", file: CORE, find: "        line = [...line, event];", put: "        line = [event, ...line];" },
    { name: "a question that is over stays up", file: CORE, find: `if (event.kind === "dock-background-over") return gone(event);`, put: `if (event.kind === "dock-background-over") return;` },
    { name: "a question that is over is answered as closed", file: CORE, find: `        if (event.kind === "dock-background-over") return gone(event);\n`, put: `        if (event.kind === "dock-background-over") {\n            void hooks.backgroundAnswer(event, "undecided", 0);\n            return gone(event);\n        }\n` },
    { name: "answered, the questions that waited are dropped", file: CORE, find: "                    return drawn();\n                }\n                gone(up);", put: "                    return drawn();\n                }\n                line = [];\n                drawn();" },
    // ---- the switches ----
    { name: "the switches have no group name", file: ROWS, find: `              el("div", { class: "head" }, el("span", {}, BACKGROUND_NAME)),\n`, put: "" },
    { name: "the group's name is there when nobody asked", file: ROWS, find: "    rows.length\n        ? [", put: "    rows.length >= 0\n        ? [" },
    { name: "an app is shown by its account", file: ROWS, find: `el("div", {}, name, el("small"`, put: `el("div", {}, row.app, el("small"` },
    { name: "an app's reason is not shown", file: ROWS, find: `el("small", {}, row.reason)`, put: `el("small", {}, "")` },
    { name: "a switch has no mark of its app", file: ROWS, find: `}, mark, el("div"`, put: `}, el("div"` },
    { name: "every switch says it is on", file: ROWS, find: `"aria-checked": String(row.on)`, put: `"aria-checked": "true"` },
    { name: "every switch is drawn off", file: ROWS, find: "class: `switch${row.on ? \" on\" : \"\"}`", put: `class: "switch"` },
    { name: "a switch is no button", file: ROWS, find: `el("button", { class: "item switch-row", type: "button", role: "switch",`, put: `el("div", { class: "item switch-row", role: "switch",` },
    { name: "the switches are in the reverse of the list's order", file: ROWS, find: "...rows.map((row) => {", put: "...[...rows].reverse().map((row) => {" },
    { name: "a press on a switch asks for what it already is", file: CORE, find: "hooks.backgroundSet(app, !row.on)", put: "hooks.backgroundSet(app, row.on)" },
    { name: "a press only ever turns a switch on", file: CORE, find: "hooks.backgroundSet(app, !row.on)", put: "hooks.backgroundSet(app, true)" },
    { name: "the page is not told the list is another", file: CORE, find: "        rows = now.data ?? [];\n        changed();", put: "        rows = now.data ?? [];" },
    { name: "in Settings a row's words are kept on one line", file: DOCK, find: "#settings .item > div { flex: 1; min-width: 0; overflow-wrap: anywhere; }", put: "#settings .item > div { flex: 1; min-width: 0; white-space: nowrap; }" },
    { name: "an error is thrown whenever the switches are drawn", file: ROWS, find: "    rows.length\n        ? [", put: `    (queueMicrotask(() => {\n        throw new Error("planted");\n    }),\n    rows.length)\n        ? [` },
    // ---- the dummy-hooks page's own ----
    { name: "the page lists an app that never asked", file: MOCK, find: "backgroundRows(el, switches.rows(), (app)", put: `backgroundRows(el, [...switches.rows(), { app: "chat", on: false, reason: "", at: 0 }], (app)` },
    { name: "the page does not ask when a switch is pressed", file: MOCK, find: "    if (turned?.dataset.app) return void switches.press(turned.dataset.app);\n", put: "    if (turned?.dataset.app) return;\n" },
];

await faultRun({ faults: FAULTS, walk: "background-mock.mjs", me: "background-faults.mjs", scratchName: "background-view-faults" });
