// WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE, WITH FAULTS PLANTED: which checks of the walk of the dummy-hooks
// page (approvals-mock.mjs) does each fault turn red, and is there a fault for every check? How it is run, and
// what it says: mock-faults.mjs.
//
//   node e2e/approvals-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/** The builders and their words, Home's style sheets, and the dummy-hooks page's pictures. */
const MADE = "src/approvals.ts";
const DOCK = "src/dock.css";
const ROLES = "src/roles.css";
const SAID = "src/background.css";
const MOCK = "src/approvals-mock.ts";
/** Another app's page in the dock's sheet: the rule, and what does it to the sheet and the frame. */
const RULE = "src/ask-hold.ts";
const FRAME = "src/ask-hold-frame.ts";
const DRAWN = "if (greetedAt === undefined || height === undefined || changedAt === undefined) return { shown: false, held: true, height, again: undefined };";
const SINCE = "const free = Math.max(loadedAt, greetedAt, changedAt) + sheet.holdMs;";
const CHANGED = "return { ...sheet, height: tall, changedAt: now };";
const HEIGHT = 'if (stands.height !== undefined) at.sheet.style.setProperty("--ask-h", `${stands.height}px`);';
const COVER = 'if (stands.shown) delete at.frame.dataset.waiting;\n        else at.frame.dataset.waiting = "1";';
const OUT = "if (!takes) park();";
const INERT = 'at.frame.toggleAttribute("inert", !takes);';
const MOVED = "if (!over && !takes) park();";
const FREED = "if (freed && takes) {";
const WHERE = "if (on === null || on === at.frame || on === at.bar || on === at.nowhere) {";
const OVER = '#ask.hold #ask-body::after { content: ""; position: absolute; inset: 0; z-index: 1; background: var(--card); opacity: .5; }';
const BODY = "#ask-body { position: relative; flex: 0 1 calc(var(--ask-h) + 1px);";
/** What the dock does when it hears that a page took the keys hides this from a walk: the unit tests hold it (src/ask-hold.faults.mjs). */
const TAKEN_BACK = "keys given to a held page are taken back as the dock hears that they left its document, before the walk's next key; the unit tests hold this fault";
const MEANS = 'el("small", { id: "host-means" }, `${ALLOWING_MEANS} ${HOST_WORDS.kept}`),';
const WHY = "why: `What follows is @${at.service}'s own page. It asks for ${at.forWhom} about what ${namedApp(at.asker.app, at.asker.name)} wants to send · ${at.path}`,";
const TITLE = "    const title = `Nothing was sent: ${name} said no`;";
/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- a host for an app's files ----
    { name: "the question names the app by its listing's name, raw", file: MADE, find: `el("b", {}, namedApp(at.app, at.name)),`, put: `el("b", {}, at.name || at.app),` },
    { name: "what allowing means is not in the question", file: MADE, find: `            ${MEANS}\n`, put: "" },
    { name: "what allowing means is behind a press", file: MADE, find: MEANS, put: `el("button", { class: "info", type: "button", "data-tip": ALLOWING_MEANS }),` },
    { name: "what allowing means is not drawn", file: DOCK, find: "#bar #host-means { display: block;", put: "#bar #host-means { display: none;" },
    { name: "what allowing means is in letters too small to read", file: DOCK, find: "#bar #host-means { display: block; margin-top: 6px; color: var(--soft); font-size: 12.5px;", put: "#bar #host-means { display: block; margin-top: 6px; color: var(--soft); font-size: 9px;" },
    { name: "both answers are drawn as the primary one", file: MADE, find: `el("button", { class: "press quiet", type: "button", "data-do": HOST_NO, ...hold }`, put: `el("button", { class: "press", type: "button", "data-do": HOST_NO, ...hold }` },
    { name: "on a phone the question is squeezed beside its answers", file: DOCK, find: `body[data-width="narrow"] #bar #host-ask { flex: 1 0 100%; }`, put: `body[data-width="narrow"] #bar #host-ask { flex: 1; }` },
    { name: "the answers are pushed out of the window", file: DOCK, find: "#bar #host-means { display: block;", put: "#bar .press { position: relative; left: 100vw; }\n#bar #host-means { display: block;" },
    // ---- a send in a role: the dock's own sheet ----
    { name: "the dock's sentence of what Approve does is not drawn", file: MADE, find: `    el("p", { id: "ask-approve-says" }, sheet.says),\n`, put: "" },
    { name: "the dock's sentence stands under the list", file: ROLES, find: "#ask-approve { width: 100%;", put: "#ask-approve { display: flex; flex-direction: column-reverse; width: 100%;" },
    { name: "the dock's sentence takes the whole window's height", file: ROLES, find: "#ask-approve-says { margin: 0; padding: 12px 16px 2px;", put: "#ask-approve-says { margin: 0; padding: 100vh 16px 2px;" },
    { name: "the list pushes Approve and Cancel out of the window", file: ROLES, find: "#ask-approve { width: 100%; max-height: min(46vh, 360px); overflow: auto;", put: "#ask-approve { width: 100%; min-height: 100vh; overflow: auto;" },
    { name: "an action's line is not set apart as the app's", file: MADE, find: `el("span", { class: "what app-said" }, action.line)`, put: `el("span", { class: "what" }, action.line)` },
    { name: "an action's line is in the dock's sentence", file: MADE, find: `el("p", { id: "ask-approve-says" }, sheet.says),`, put: 'el("p", { id: "ask-approve-says" }, `${sheet.says} ${sheet.actions.map((action) => action.line).join(", ")}`),' },
    { name: "an argument is open without a press", file: MADE, find: `el("details", {}, el("summary", {}, "Details")`, put: `el("details", { open: "" }, el("summary", {}, "Details")` },
    { name: "what somebody else wrote has no ground of its own", file: SAID, find: "border-radius: 0 8px 8px 0; background: var(--bg); color: var(--text); font-style: normal;", put: "border-radius: 0 8px 8px 0; background: none; color: var(--text); font-style: normal;" },
    { name: "what somebody else wrote has no rule down its edge", file: SAID, find: ".app-said { display: block; margin: 0; padding: 8px 12px; border-left: 3px solid var(--dim);", put: ".app-said { display: block; margin: 0; padding: 8px 12px; border-left: 0;" },
    // ---- a send in a role: a layer's own page ----
    { name: "the title bar does not say whose page follows", file: MADE, find: WHY, put: WHY.replace("What follows is @${at.service}'s own page. It asks", "It asks") },
    { name: "the title bar names the service by its listing's name, raw", file: MADE, find: `    app: namedApp(at.service, at.name),`, put: `    app: at.name,` },
    { name: "the service's page is drawn over the title bar", file: ROLES, find: "#ask #ask-layer { display: block; width: 100%; height: 300px;", put: "#ask #ask-layer { display: block; position: relative; margin-top: -120px; width: 100%; height: 300px;" },
    { name: "the service's page runs on under the dock's foot", file: ROLES, find: "#ask[data-own] #ask-layer { flex: 0 1 min(640px, calc(100vh - 230px)); height: auto; min-height: 120px; }", put: "#ask[data-own] #ask-layer { flex: none; height: 150vh; min-height: 120px; }" },
    { name: "the service's page is given a strip too low for a button of its own", file: ROLES, find: "#ask[data-own] #ask-layer { flex: 0 1 min(640px, calc(100vh - 230px)); height: auto; min-height: 120px; }", put: "#ask[data-own] #ask-layer { flex: 0 1 40px; height: auto; min-height: 0; }" },
    { name: "the service's page takes more than the window's height, and the dock's foot is pushed out", file: ROLES, find: "#ask[data-own] #ask-layer-box:not(:empty) { display: flex; flex-direction: column; flex: 0 1 auto; min-height: 0; }", put: "#ask[data-own] #ask-layer-box:not(:empty) { display: flex; flex-direction: column; flex: none; height: 150vh; }" },
    { name: "the service's page does not give way to the dock's foot", file: ROLES, find: "#ask[data-own] #ask-layer { flex: 0 1 min(640px, calc(100vh - 230px));", put: "#ask[data-own] #ask-layer { flex: 0 0 min(640px, calc(100vh - 230px));" },
    // ---- a send in a role that was refused ----
    { name: "the reason somebody gave is the window's title", file: MADE, find: TITLE, put: "    const title = typeof reason === \"string\" && reason ? reason : `Nothing was sent: ${name} said no`;" },
    { name: "the reason somebody gave is in the dock's title", file: MADE, find: TITLE, put: "    const title = `Nothing was sent: ${String(reason)}: ${name} said no`;" },
    { name: "who gave the reason stands under it", file: MADE, find: `el("small", { id: "ask-said-by" }, said.by), el("blockquote", { class: "app-said", id: "ask-said-text" }, said.text)`, put: `el("blockquote", { class: "app-said", id: "ask-said-text" }, said.text), el("small", { id: "ask-said-by" }, said.by)` },
    { name: "the reason is not said to be anybody's", file: MADE, find: "by: `${name}'s sign-in service gave this reason:`", put: `by: ""` },
    { name: "the reason is not set apart as somebody else's", file: MADE, find: `el("blockquote", { class: "app-said", id: "ask-said-text" }, said.text)`, put: `el("blockquote", { id: "ask-said-text" }, said.text)` },
    { name: "the reason pushes Close out of the window", file: ROLES, find: "#ask-said { display: grid; gap: 6px; }", put: "#ask-said { display: grid; gap: 6px; padding-top: 100vh; }" },
    // ---- another app's own page in the dock's sheet, played ----
    { name: "the page of a sheet is drawn at its hello, whatever was said of its height", file: RULE, find: DRAWN, put: "if (greetedAt === undefined) return { shown: false, held: true, height, again: undefined };\n    if (height === undefined || changedAt === undefined) return { shown: true, held: true, height, again: undefined };" },
    { name: "the page of a sheet is never uncovered", file: FRAME, find: COVER, put: 'at.frame.dataset.waiting = "1";' },
    { name: "the height a page says is not given to the sheet", file: FRAME, find: `        ${HEIGHT}\n`, put: "" },
    { name: "the sheet glides to a new height", file: DOCK, find: BODY, put: BODY.replace("{ position", "{ transition: flex-basis .12s ease-out; position") },
    { name: "the hold is lifted while the sheet still comes in", file: RULE, find: "    if (!sheet.cameIn) return { shown: true, held: true, height, again: undefined };\n", put: "" },
    { name: "what moves the boxes a sheet's frame is in is not waited for", file: FRAME, find: "moving++;\n                    one.finished.then(ended, ended);", put: "" },
    { name: "a sheet that nothing moves any more never comes in", file: FRAME, find: "let moving = 1;", put: "let moving = 2;" },
    { name: "a sheet does not hold its page at all", file: FRAME, find: "let sheet = sheetOpened(at.holdMs);", put: "let sheet = sheetOpened(0);" },
    { name: "a sheet's hold is a millisecond shorter than its time", file: RULE, find: SINCE, put: SINCE.replace("sheet.holdMs;", "sheet.holdMs - 1;") },
    { name: "a sheet's hold is a millisecond longer than its time", file: RULE, find: SINCE, put: SINCE.replace("sheet.holdMs;", "sheet.holdMs + 1;") },
    { name: "a changed height does not hold the page again", file: RULE, find: CHANGED, put: "return { ...sheet, height: tall, changedAt: sheet.changedAt ?? now };" },
    { name: "a height that changes while the page is held does not start the hold again (counted from the first change)", file: RULE, find: CHANGED, put: "return { ...sheet, height: tall, changedAt: sheet.changedAt !== undefined && now < sheet.changedAt + sheet.holdMs ? sheet.changedAt : now };" },
    { name: "a changed height holds the page and is not given to the sheet", file: RULE, find: CHANGED, put: "return { ...sheet, height: sheet.height ?? tall, changedAt: now };" },
    { name: "the pointer is held and the keys are let through", file: FRAME, find: `${OUT}\n        ${INERT}`, put: 'at.frame.toggleAttribute("inert", !stands.shown || !at.pressable());' },
    { name: "the keys are left in the page as a hold begins, in a frame that is inert", file: FRAME, find: `        ${OUT}\n`, put: "", unseen: "neither Playwright's Chromium nor its WebKit gives a key to the page of a frame that was made inert while it had them (Enter and Space then arrive on the dock's own body); the unit tests hold this fault" },
    { name: "keys a held page took by itself are left in it", file: FRAME, find: MOVED, put: "if (over) return;" },
    { name: "the keys are not given to the page when a hold ends", file: FRAME, find: FREED, put: "if (freed && takes && first) {" },
    { name: "the keys are given back to the page while a later hold lasts", file: FRAME, find: FREED, put: "if ((freed && takes) || (shown && stands.held && at.pressable())) {", unseen: TAKEN_BACK },
    { name: "the keys are given to the page as soon as it is drawn, during the hold", file: FRAME, find: FREED, put: "if ((first || freed) && at.pressable()) {", unseen: TAKEN_BACK },
    { name: "the keys are not given back from the title bar, where a hold puts them", file: FRAME, find: WHERE, put: "if (on === null || on === at.frame || on === at.nowhere) {" },
    { name: "the keys are taken from wherever the person put them", file: FRAME, find: WHERE, put: "if (on !== undefined) {" },
    { name: "the frame of a page that is free stays inert", file: FRAME, find: INERT, put: 'at.frame.toggleAttribute("inert", true);' },
    { name: "a press made while the sheet is held goes through the sheet to what is under it", file: DOCK, find: "#ask.hold iframe { pointer-events: none; }", put: "#ask.hold, #ask.hold iframe { pointer-events: none; }" },
    { name: "nothing of the sheet lies over the page while it is held", file: DOCK, find: OVER, put: "" },
    { name: "what lies over the held page takes a finger's touch and is not seen", file: DOCK, find: OVER, put: OVER.replace(" background: var(--card); opacity: .5;", "") },
    { name: "what lies over the held page is fully through: the page is seen whole", file: DOCK, find: OVER, put: OVER.replace("opacity: .5;", "opacity: 0;") },
    { name: "what lies over the held page hides it", file: DOCK, find: OVER, put: OVER.replace("opacity: .5;", "opacity: 1;") },
    { name: "the sign of the hold is not of the sheet's own ground", file: DOCK, find: OVER, put: OVER.replace("background: var(--card);", "background: #808080;") },
    { name: "the sign of the hold lies over the page's top edge only", file: DOCK, find: OVER, put: OVER.replace("inset: 0;", "inset: 0 0 auto 0; height: 3px;") },
    { name: "the sign of the hold stays when the page takes a press", file: DOCK, find: OVER, put: OVER.replace("#ask.hold #ask-body::after", "#ask #ask-body::after") },
    { name: "the sign of the hold takes room of its own above the page", file: DOCK, find: OVER, put: `${OVER}\n#ask.hold #ask-body::before { content: ""; display: block; height: 3px; }` },
    { name: "the sign of the hold moves", file: DOCK, find: OVER, put: OVER.replace("opacity: .5;", "opacity: .5; animation: sheet-down 1s linear infinite;") },
    { name: "a page that is free takes no press", file: DOCK, find: "#ask.hold iframe { pointer-events: none; }", put: "#ask iframe { pointer-events: none; }" },
    { name: "the sheet is centred in the stage, and its title bar moves as it grows", file: DOCK, find: "align-items: center; justify-content: flex-start; padding: 0 16px 16px;", put: "align-items: center; justify-content: center; padding: 0 16px 16px;" },
    { name: "the sheet's body does not give way to the stage", file: DOCK, find: BODY, put: BODY.replace("flex: 0 1 calc", "flex: 0 0 calc") },
    // ---- the dummy-hooks page's own ----
    { name: "an error is thrown whenever a picture is drawn", file: MOCK, find: `    if (!word) return;\n`, put: `    if (!word) return;\n    queueMicrotask(() => {\n        throw new Error("planted");\n    });\n` },
];

await faultRun({ faults: FAULTS, walk: "approvals-mock.mjs", me: "approvals-faults.mjs", scratchName: "approvals-view-faults" });
