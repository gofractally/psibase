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
/** An app that asked again at once: what keeps the small bar's room over the window, and the dummy-hooks page's picture of it. */
const ROOM = "src/bar-room.ts";
const AGAIN = "src/second-ask-mock.ts";
const UNDER = `#ask, body[data-width="narrow"] #ask { padding-top: var(--bar-room, 0px); }`;
const WRITES = "ask.style.setProperty(BAR_ROOM, `${high}px`);";
const BODY = "#ask-body { position: relative; flex: 0 1 calc(var(--ask-h) + 1px);";
/** The one rule of the dock's holds, and how an answer that is held is drawn. */
const RULE = "src/hold.ts";
const OFF_LOOK = "button[data-held] { opacity: 0.6; cursor: default; }";
/** A page's frame, held (src/hold.ts `holdFrame`): how it is drawn, and the lines of what holds it. */
const HELD_LOOK = "iframe[data-held] { opacity: 0.6; }";
const HEARD = "            wait?.();\n            wait = at.later(out, 0);\n";
const GIVES = "        if (!over || !of.its || of.stays || (on !== undefined && on !== of.place)) return;\n";
const KEYBOARD_ON = "        return at && at !== document.body ? at : undefined;\n";
const HOLDS_FRAMES = `            if (off && place) for (const frame of ask.querySelectorAll("iframe")) if (!frames.has(frame)) frames.set(frame, holdFrame(frame, place, inOwnPage));\n`;
const UP_HELD = "        const letGo = holdFrame(frame, head, inOwnPage, true);\n";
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
    // (issue 3037: for a moment after the question appears its answers are off, look it, and come on by themselves)
    { name: "no hold is ever on: by the rule nothing is ever left of one", file: RULE, find: "    return left <= 0 ? 0 : left < ms ? left : ms;\n", put: "    return left <= 0 ? 0 : 0;\n" },
    { name: "the question's answers are held and not off: the keyboard stands on them", file: MADE, find: "    const hold = heldAs(held);\n", put: "    const hold = heldAs(held && false);\n" },
    { name: "an answer that is held is off and not marked: it is drawn as ever, as it was", file: RULE, find: `(on ? { disabled: "", [HELD]: "" } : {})`, put: `(on ? { disabled: "" } : {})` },
    { name: "an answer that is off is drawn as ever", file: DOCK, find: OFF_LOOK, put: "" },
    { name: "an answer that is off is pale, with the hand over it", file: DOCK, find: OFF_LOOK, put: "button[data-held] { opacity: 0.6; }" },
    { name: "an answer that is off is bigger than one that is on", file: DOCK, find: OFF_LOOK, put: "button[data-held] { opacity: 0.6; cursor: default; padding: 9px 22px; }" },
    { name: "the dummy-hooks page never draws the question's answers on", file: MOCK, find: "        afterHold(() => holdLeft(asked.since, performance.now(), HOLD_MS), inAWhile, fill);\n", put: "" },
    { name: "the dummy-hooks page keeps the question up after its answer", file: MOCK, find: "            bar.remove();\n", put: "" },
    { name: "the dummy-hooks page notes every answer twice", file: MOCK, find: `[...(JSON.parse(document.documentElement.dataset.hostAnswered ?? "[]") as string[]), does]`, put: `[...(JSON.parse(document.documentElement.dataset.hostAnswered ?? "[]") as string[]), does, does]` },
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
    // ---- an app asked again at once: the small bar has room of its own over the window (issue 3212) ----
    { name: "asked again: the bar lies over the window's title bar, as it did", file: DOCK, find: UNDER, put: "" },
    { name: "asked again: on a phone the bar lies over the title bar", file: DOCK, find: UNDER, put: "#ask { padding-top: var(--bar-room, 0px); }" },
    { name: "asked again: on a wide window the bar lies over the title bar", file: DOCK, find: UNDER, put: `body[data-width="narrow"] #ask { padding-top: var(--bar-room, 0px); }` },
    { name: "asked again: the window starts four pixels too high, under the bar's edge", file: ROOM, find: WRITES, put: "ask.style.setProperty(BAR_ROOM, `${high - 4}px`);" },
    { name: "asked again: the bar's height is taken without its padding", file: ROOM, find: "?.borderBoxSize[0]?.blockSize", put: "?.contentBoxSize[0]?.blockSize" },
    { name: "asked again: the bar's answers are pushed out of the window", file: DOCK, find: "#bar #block-offer b { font-weight: 600; }", put: "#bar #block-offer ~ button { position: relative; left: 100vw; }\n#bar #block-offer b { font-weight: 600; }" },
    { name: "asked again: the page's body is too low for its first answer", file: DOCK, find: BODY, put: "#ask-body { position: relative; flex: 0 1 80px;" },
    { name: "asked again: a page taller than the room does not give way", file: DOCK, find: BODY, put: "#ask-body { position: relative; flex: 0 0 calc(var(--ask-h) + 1px);" },
    // (issue 3037: the app's own page in the window, in a frame. The dock cannot turn its answers off: the frame is held, and the keyboard kept out of it.)
    { name: "a page's frame that is held is not inert: the pointer reaches the page", file: RULE, find: `        frame.toggleAttribute("inert", true);\n`, put: "" },
    { name: "a page's frame that is held is drawn as ever", file: DOCK, find: HELD_LOOK, put: "" },
    { name: "a page's frame that is held is not marked as held", file: RULE, find: "        frame.toggleAttribute(HELD, true);\n", put: "" },
    { name: "a page's frame keeps the mark of a hold that is over: it stays pale", file: RULE, find: "        frame.toggleAttribute(HELD, false);\n", put: "" },
    { name: "a page's frame stays inert when its hold is over", file: RULE, find: `        frame.toggleAttribute("inert", of.stays);\n`, put: `        frame.toggleAttribute("inert", true);\n` },
    { name: "the keyboard that stands in the page when its frame is held is left there", file: RULE, find: "        out();\n", put: "" },
    { name: "a page that takes the keyboard while its frame is held keeps it", file: RULE, find: HEARD, put: "            wait?.();\n" },
    { name: "a page that takes the keyboard while its frame is held keeps it for a second", file: RULE, find: HEARD, put: HEARD.replace("at.later(out, 0)", "at.later(out, 1000)") },
    { name: "the dock does not hear that a page took the keyboard", file: RULE, find: `        window.addEventListener("blur", heard);\n`, put: `        window.addEventListener("focus", heard);\n` },
    { name: "where the keyboard stands is never known to a frame's hold", file: RULE, find: KEYBOARD_ON, put: "        return at === null ? at : undefined;\n" },
    { name: "the keyboard is not the page's again when its frame's hold is over", file: RULE, find: GIVES, put: GIVES.replace("(on !== undefined && on !== of.place)", "on !== undefined") },
    { name: "the keyboard a hold took out of a page is not given back", file: RULE, find: "            mine.its = true;\n", put: "" },
    { name: "a page that was meant to have the keyboard after its frame's hold is not given it", file: RULE, find: "    if (meant) of.its = true;\n", put: "    void meant;\n" },
    { name: "asked again: the page's frame in a window that was moved is not held", file: ROOM, find: HOLDS_FRAMES, put: "" },
    { name: "asked again: the page's frame in a window that was moved is never let go", file: ROOM, find: "            for (const over of frames.values()) over();\n", put: "" },
    { name: "asked again: the dummy-hooks page's window does not come up held", file: AGAIN, find: UP_HELD, put: "        const letGo = () => undefined;\n        void head;\n" },
    { name: "asked again: the dummy-hooks page's window is held without end as it comes up", file: AGAIN, find: "            afterHold(() => holdLeft(since, performance.now(), HOLD_MS), inAWhile, () => letGo());\n", put: "            void since;\n" },
    { name: "asked again: the dummy-hooks page's sample page does not put the keyboard on its own answer", file: AGAIN, find: "    (keen ? `approve.focus();` : ``) +\n", put: "    (keen ? `` : ``) +\n" },
    { name: "asked again: the dummy-hooks page's sample page keeps no count of the keys it is given", file: AGAIN, find: "    `addEventListener(\"keydown\", () => { kept.${KEYS} = String(Number(kept.${KEYS} ?? \"0\") + 1); });` +\n", put: "" },
    { name: "asked again: the dummy-hooks page's sample page does not write which answer was pressed", file: AGAIN, find: "kept.${PRESSED} = JSON.stringify([...JSON.parse(kept.${PRESSED} ?? \"[]\"), id]);", put: "void id;" },
    { name: "asked again: a window that was moved is never marked as held", file: ROOM, find: "        ask.toggleAttribute(MOVED, true);\n", put: "" },
    { name: "asked again: the moment a moved window is held for never ends", file: ROOM, find: "                ask.toggleAttribute(MOVED, false);\n", put: "" },
    { name: "asked again: the moment after a second move never ends", file: ROOM, find: "                since = undefined;\n", put: "" },
    { name: "asked again: the window's own buttons are not turned off while it is held: the keyboard presses its close", file: ROOM, find: "    at.answersOff(ask);\n", put: "" },
    { name: "asked again: the window's own buttons are turned off once, when the page starts, and never after", file: ROOM, find: "        new MutationObserver(set).observe(ask, { attributes: true, attributeFilter: [MOVED], childList: true, subtree: true });\n", put: "" },
    { name: "asked again: the keyboard is not given back to the close when it is on again", file: ROOM, find: "            if (back?.isConnected && !back.disabled && (!document.activeElement || document.activeElement === document.body)) back.focus({ preventScroll: true });\n", put: "            void back;\n" },
    { name: "asked again: the dummy-hooks page's window stays up when its close is pressed", file: AGAIN, find: "            ask.remove();\n", put: "" },
    { name: "asked again: the dummy-hooks page brings no bar when the app asks once more", file: AGAIN, find: "        if (bar && document.getElementById(\"block-offer\")) bar.hidden = false;\n", put: "        void bar;\n" },
    { name: "asked again: the room of a bar that is gone is kept", file: ROOM, find: WRITES, put: "if (high) ask.style.setProperty(BAR_ROOM, `${high}px`);" },
    { name: "asked again: the dummy-hooks page does not keep the bar's room", file: AGAIN, find: "        barRoom(bar, ask, HOLD_MS, inPage);\n", put: "" },
    { name: "asked again: an error is thrown whenever its picture is drawn", file: AGAIN, find: `        if (!named) return;\n`, put: `        if (!named) return;\n        queueMicrotask(() => {\n            throw new Error("planted");\n        });\n` },
    // ---- the dummy-hooks page's own ----
    { name: "an error is thrown whenever a picture is drawn", file: MOCK, find: `    if (!word) return;\n`, put: `    if (!word) return;\n    queueMicrotask(() => {\n        throw new Error("planted");\n    });\n` },
];

await faultRun({ faults: FAULTS, walk: "approvals-mock.mjs", me: "approvals-faults.mjs", scratchName: "approvals-view-faults" });
