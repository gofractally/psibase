// HOME'S QUESTION WHEN AN APP ASKS TO ACT IN THE BACKGROUND, ITS SWITCHES AND ITS NOTICES, WITH FAULTS PLANTED: which checks of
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
/** The block of the app's own words in the sheet, as the view writes it. */
const BLOCK = `                <blockquote id="bg-ask-reason" className="app-said">\n                    {up.reason}\n                </blockquote>\n`;
/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- where the sheet is, and what it says ----
    { name: "the sheet stands over the bar", file: CSS, find: "#bg-ask { --bg-w: 520px; position: absolute; top: 0;", put: "#bg-ask { --bg-w: 520px; position: absolute; top: calc(-1 * var(--bar-h));" },
    { name: "the sheet stays at the page's top, however far the page is scrolled", file: CSS, find: ".bg-ask-root { position: sticky;", put: ".bg-ask-root { position: relative;" },
    { name: "the dimmed ground is only as tall as the sheet's words", file: CSS, find: "height: var(--bg-stage-h, 100%); display: flex;", put: "height: auto; display: flex;" },
    { name: "the title bar names the app by its account", file: TSX, find: `<b id="bg-ask-app">{app.name}</b>`, put: `<b id="bg-ask-app">{up.app}</b>` },
    { name: "the title bar has no mark of the app", file: TSX, find: `                <Mark app={{ app: up.app, name: app.name, about: "", icon: app.icon }} />\n`, put: "" },
    { name: "the title bar does not say what is asked", file: TSX, find: `                    <small id="bg-ask-what">{BACKGROUND_NAME}</small>\n`, put: "" },
    { name: "Home's name for what is asked is another", file: CORE, find: `BACKGROUND_NAME = "Background transactions"`, put: `BACKGROUND_NAME = "Background sending"` },
    // ---- Home's own sentences, and the app's words set apart ----
    { name: "Home's sentence is missing", file: TSX, find: `                <p id="bg-ask-asks">{BACKGROUND_WORDS.asks(app.name)}</p>\n`, put: "" },
    { name: "Home's sentence names Home, not the app", file: TSX, find: `{BACKGROUND_WORDS.asks(app.name)}`, put: `{BACKGROUND_WORDS.asks("Home")}` },
    { name: "Home's sentence names no app", file: TSX, find: `{BACKGROUND_WORDS.asks(app.name)}`, put: `{BACKGROUND_WORDS.asks("")}` },
    { name: "the app's words come before Home's sentence", file: TSX, find: `                <p id="bg-ask-asks">{BACKGROUND_WORDS.asks(app.name)}</p>\n${BLOCK}`, put: `${BLOCK}                <p id="bg-ask-asks">{BACKGROUND_WORDS.asks(app.name)}</p>\n` },
    { name: "the app's words stand in place of Home's sentence", file: TSX, find: `<p id="bg-ask-asks">{BACKGROUND_WORDS.asks(app.name)}</p>`, put: `<p id="bg-ask-asks">{up.reason}</p>` },
    { name: "the app's words stand in a paragraph of Home's, not in a block of their own", file: TSX, find: BLOCK, put: `                <p id="bg-ask-reason">{up.reason}</p>\n` },
    { name: "the lines an app writes after its first stand under the block, as Home's", file: TSX, find: BLOCK, put: `                <blockquote id="bg-ask-reason" className="app-said">\n                    {up.reason.split("\\n")[0]}\n                </blockquote>\n                {up.reason\n                    .split("\\n")\n                    .slice(1)\n                    .filter(Boolean)\n                    .map((line, n) => (\n                        <p key={n}>{line}</p>\n                    ))}\n` },
    { name: "the block of the app's words has no ground and no rule of its own", file: CSS, find: "border-left: 3px solid var(--dim); border-radius: 0 8px 8px 0; background: var(--bg); ", put: "" },
    { name: "the line breaks an app writes are kept", file: CSS, find: "white-space: normal; overflow-wrap: anywhere; }", put: "white-space: pre-wrap; overflow-wrap: anywhere; }" },
    { name: "Home does not say that fuel may be used", file: TSX, find: `                <p id="bg-ask-fuel">{BACKGROUND_WORDS.fuel}</p>\n`, put: "" },
    { name: "Home does not say that the person will be notified", file: TSX, find: `                <p id="bg-ask-told">{BACKGROUND_WORDS.told}</p>\n`, put: "" },
    { name: "Home does not say where this is changed", file: TSX, find: `                <p id="bg-ask-change">{BACKGROUND_WORDS.change(backgroundWay())}</p>\n`, put: "" },
    { name: "the way to the switches names another section", file: CORE, find: `export const BACKGROUND_SECTION = "apps";`, put: `export const BACKGROUND_SECTION = "general";` },
    { name: "a reason is cut after forty characters", file: TSX, find: `                    {up.reason}\n`, put: `                    {up.reason.slice(0, 40)}\n` },
    { name: "the reason is put in the page as markup", file: TSX, find: BLOCK, put: `                <blockquote id="bg-ask-reason" className="app-said" dangerouslySetInnerHTML={{ __html: up.reason }} />\n` },
    { name: `"Not now" is drawn as a primary press too`, file: TSX, find: `<button id="bg-ask-not-now" className="press quiet"`, put: `<button id="bg-ask-not-now" className="press"` },
    // ---- how it looks ----
    { name: "the sheet is dark whatever the device is set to", file: CSS, find: "padding: 16px 14px 0; background: var(--bar); color: var(--text);", put: "padding: 16px 14px 0; background: #151923; color: #e8eaf0;" },
    { name: "the sheet is light whatever the device is set to", file: CSS, find: "padding: 16px 14px 0; background: var(--bar); color: var(--text);", put: "padding: 16px 14px 0; background: #ffffff; color: #14171f;" },
    { name: "the app's words have their block's colour", file: CSS, find: "background: var(--bg); color: var(--text); font-style: normal;", put: "background: var(--bg); color: var(--bg); font-style: normal;" },
    { name: "on a narrow screen the sheet keeps its side margins", file: CSS, find: `body[data-width="narrow"] #bg-ask { padding: 0; }\n`, put: "" },
    { name: "a long name is kept on one line", file: CSS, find: "#bg-ask > header b { display: block; font-size: 14px; line-height: 1.3; overflow-wrap: anywhere; }", put: "#bg-ask > header b { display: block; font-size: 14px; line-height: 1.3; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }" },
    { name: "a reason is kept on one line", file: CSS, find: "white-space: normal; overflow-wrap: anywhere; }", put: "white-space: nowrap; }" },
    { name: "on a phone a press is as small as on a desk", file: DOCK, find: `body[data-width="narrow"] .press { min-height: 44px; padding: 10px 16px; }\n`, put: "" },
    { name: "on a phone the × is as small as on a desk", file: CSS, find: `body[data-width="narrow"] #bg-ask .ask-x, body[data-width="narrow"] .bg-notice .ask-x { width: 44px; height: 44px; }`, put: `body[data-width="narrow"] .bg-notice .ask-x { width: 44px; height: 44px; }` },
    { name: "the sheet slides on a device set to reduce motion", file: CSS, find: "@media (prefers-reduced-motion: reduce) { #bg-ask > header, #bg-ask-body { animation: none; } }", put: "" },
    // ---- the keyboard, and what is under the sheet ----
    { name: "the keyboard is not taken to the sheet", file: TSX, find: "        if (which) head.current?.focus({ preventScroll: true });", put: "        void which;" },
    { name: "the keyboard is not given back when the sheet goes", file: TSX, find: "            if (were?.isConnected) were.focus({ preventScroll: true });\n", put: "            void were;\n" },
    { name: "what is under the sheet is not told to stand back", file: TSX, find: "        under.current(true);\n", put: "" },
    { name: "what was under the sheet stands back still when the sheet is gone", file: TSX, find: "            under.current(false);\n", put: "" },
    { name: "a press on the dimmed ground closes the sheet", file: TSX, find: `<section id="bg-ask" role="dialog" aria-modal="true" aria-labelledby="bg-ask-app" aria-describedby="bg-ask-asks bg-ask-reason">`, put: `<section id="bg-ask" role="dialog" aria-modal="true" aria-labelledby="bg-ask-app" aria-describedby="bg-ask-asks bg-ask-reason" onClick={(event) => event.target === event.currentTarget && questions.answer("undecided")}>` },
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
    { name: "an app's reason is not shown", file: ROWS, find: `el("small", { class: "app-said" }, row.reason)`, put: `el("small", { class: "app-said" }, "")` },
    { name: "in a row the app's words are among Home's", file: ROWS, find: `el("small", { class: "app-said" }, row.reason)`, put: `el("small", {}, row.reason)` },
    { name: "the group has no line of Home's", file: ROWS, find: `              el("p", { class: "said", id: "bg-group" }, BACKGROUND_WORDS.group),\n`, put: "" },
    { name: "Home's line is there when nobody asked", file: ROWS, find: "          ]\n        : [];", put: `          ]\n        : [el("p", { class: "said", id: "bg-group" }, BACKGROUND_WORDS.group)];` },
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
    // ---- the notices ----
    { name: "no notice when an app acts", file: CORE, find: "        start: () => hooks.backgroundActs(heard),", put: "        start: () => () => undefined," },
    { name: "the notice names Home, not the app", file: TSX, find: "{BACKGROUND_WORDS.acted(app.name, line.count)}", put: `{BACKGROUND_WORDS.acted("Home", line.count)}` },
    { name: "the notice has no mark of the app", file: TSX, find: `                        <Mark app={{ app: line.app, name: app.name, about: "", icon: app.icon }} />\n`, put: "" },
    { name: "the notice does not say when", file: CORE, find: "    return [time(line.last.at), ...(share", put: "    return [...(share" },
    { name: "the notice does not say the fuel", file: CORE, find: "...(share ? [BACKGROUND_WORDS.used(share)] : []), ", put: "" },
    { name: "a refusal is not said in the notice", file: CORE, find: ", ...(line.refused ? [BACKGROUND_WORDS.refused(line.refused, line.count)] : [])", put: "" },
    { name: "the app's words in the notice are among Home's", file: TSX, find: `{line.last.words ? <blockquote className="app-said">{line.last.words}</blockquote> : null}`, put: `{line.last.words ? <small>{line.last.words}</small> : null}` },
    { name: "several of one app are not folded into one line", file: CORE, find: "        const had = lines.find((one) => one.app === event.app);", put: "        const had = undefined as Noticed | undefined;" },
    { name: "the fuel of a line that stands for several is the last one's", file: CORE, find: `fuel: String(whole(had?.fuel ?? "0") + whole(event.fuel))`, put: "fuel: event.fuel" },
    { name: "the notice takes the keyboard", file: TSX, find: `<button className="ask-x" type="button" aria-label={BACKGROUND_WORDS.close} onClick={() => notices.close(line.app)}>`, put: `<button className="ask-x" type="button" autoFocus aria-label={BACKGROUND_WORDS.close} onClick={() => notices.close(line.app)}>` },
    { name: "the notice covers the bar", file: CSS, find: "#bg-notices { position: absolute; top: 8px;", put: "#bg-notices { position: absolute; top: -40px;" },
    { name: "the notice's × is out of the keyboard's reach", file: TSX, find: `<button className="ask-x" type="button" aria-label={BACKGROUND_WORDS.close} onClick={() => notices.close(line.app)}>`, put: `<button className="ask-x" type="button" tabIndex={-1} aria-label={BACKGROUND_WORDS.close} onClick={() => notices.close(line.app)}>` },
    { name: "the notice's × does nothing", file: TSX, find: "onClick={() => notices.close(line.app)}>", put: "onClick={() => undefined}>" },
    { name: "closing one line closes them all", file: CORE, find: "            lines = lines.filter((one) => one.app !== app);", put: "            lines = [];" },
    { name: "on a phone the notice's × is as small as on a desk", file: CSS, find: `body[data-width="narrow"] #bg-ask .ask-x, body[data-width="narrow"] .bg-notice .ask-x { width: 44px; height: 44px; }`, put: `body[data-width="narrow"] #bg-ask .ask-x { width: 44px; height: 44px; }` },
    { name: "the notices stand side by side", file: CSS, find: "width: min(400px, calc(100% - 24px)); display: grid; gap: 8px; }", put: "width: min(400px, calc(100% - 24px)); display: flex; gap: 8px; }" },
    { name: "an error is thrown whenever a notice is drawn", file: TSX, find: "    if (!lines.length) return null;\n", put: `    if (!lines.length) return null;\n    queueMicrotask(() => {\n        throw new Error("planted");\n    });\n` },
    { name: "the notices are light whatever the device is set to", file: CSS, find: "border: 1px solid var(--line); border-radius: 12px; background: var(--bar); color: var(--text);", put: "border: 1px solid var(--line); border-radius: 12px; background: #ffffff; color: #14171f;" },
    // ---- the dummy-hooks page's own ----
    { name: "the page's Acts takes every app that asked, on or off", file: MOCK, find: "const actors = () => dummy.data.background.filter((row) => row.on).map((row) => row.app).sort();", put: "const actors = () => dummy.data.background.map((row) => row.app).sort();" },
    { name: "the page lists an app that never asked", file: MOCK, find: "backgroundRows(el, switches.rows(), (app)", put: `backgroundRows(el, [...switches.rows(), { app: "chat", on: false, reason: "", at: 0 }], (app)` },
    { name: "the page does not ask when a switch is pressed", file: MOCK, find: "    if (turned?.dataset.app) return void switches.press(turned.dataset.app);\n", put: "    if (turned?.dataset.app) return;\n" },
];

await faultRun({ faults: FAULTS, walk: "background-mock.mjs", me: "background-faults.mjs", scratchName: "background-view-faults" });
