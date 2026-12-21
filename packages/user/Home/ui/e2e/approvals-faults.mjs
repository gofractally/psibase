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
const CHANGED = "return { ...sheet, height: tall, changedAt: now, ...(over ? { freed: true as const } : {}) };";
const HEIGHT = 'if (stands.height !== undefined) at.sheet.style.setProperty("--ask-h", `${stands.height}px`);';
const COVER = 'if (stands.shown) delete at.frame.dataset.waiting;\n        else at.frame.dataset.waiting = "1";';
const OUT = "if (!keyed) park();";
const INERT = 'at.frame.toggleAttribute("inert", !keyed);';
const TAKES = "keyed = sheetKeyed(sheet, now) && at.pressable();";
const HAD = "const had = keyed;";
const WAIT = "waits = stands.held && !sheet.gone;";
const PRESSED = "if (!over && waits) press.preventDefault();";
const MOVED = "if (!over && !keyed) park();";
const FREED = "if (keyed && !had) {";
const WHERE = "if (on === null || on === at.frame || on === at.bar || on === at.nowhere) {";
const OVER = '#ask.hold #ask-body::after { content: ""; position: absolute; inset: 0; z-index: 1; background: var(--card); opacity: .5; }';
const BODY = "#ask-body { position: relative; flex: 0 1 calc(var(--ask-h) + 1px);";
/** The dock's own questions: what holds their answers. */
const ANSWER = "src/answer-hold.ts";
const A_MARK = 'if (held) one.setAttribute(HELD, "true");\n            else one.removeAttribute(HELD);';
const A_EDGE = 'held = edge === "moved";\n        mark();';
const A_TAKES = "watch?.look();\n        return !held;";
const A_CLICK = "if (!answer(event.target) || takes()) return;\n        event.preventDefault();\n        event.stopPropagation();";
const A_DOWN = "if (up !== undefined && !own && !takes()) event.preventDefault();";
const A_KEY = 'if (event.repeat === true && (event.key === "Enter" || event.key === " ") && answer(event.target)) event.preventDefault();';
const A_SAME = "if (question === up) watch?.look();";
const A_NEW = "watch?.stop();\n                up = question;\n                held = true;";
const A_WATCH = "standing(answers, how.ms ?? STANDING_MS, told, at.parts);";
const A_KEYS = "if (has === was.from || has === null || has === undefined || has === at.nowhere) was.to()?.focus({ preventScroll: true });";
const A_FIRST = "first = question === undefined ? undefined : how.keys;";
/** The browser's parts for a question's answers: the sizes that are watched. */
const PARTS = "src/answer-parts.ts";
const A_DRAWN = '[data-answers][aria-disabled="true"] { opacity: 0.6; cursor: default; }';
/** The two sheets that keep their own hold: what they do when they are told that their answers moved, and what tells them. */
const KEPT = [
    { what: "the question about background transactions", core: "src/background-core.ts", page: "src/background.tsx", css: "src/background.css", drawn: "animation: bg-held 1.25s steps(1, end);", early: "animation: bg-held .6s steps(1, end);", closed: 'if (answer === "undecided") {', late: 'if (answer === "undecided" && now() - since >= BACKGROUND_HOLD_MS) {' },
    { what: "the question about the record of what was sent", core: "src/signed-core.ts", page: "src/signed.tsx", css: "src/signed.css", drawn: "animation: signed-held 1.25s steps(1, end);", early: "animation: signed-held .6s steps(1, end);", closed: 'if (press === "closed") {', late: 'if (press === "closed" && now() - since >= SIGNED_HOLD_MS) {' },
];
const K_MOVED = "if (!line[0]) return;\n            hold();\n            drawn();";
const K_SAYS = "moved: () => questions.moved(),";
const K_KEYS = "    }, [which, refused]);";
const K_UP = "        under.current(true);\n";
/** What the dock does when it hears that a page took the keys hides this from a walk: the unit tests hold it (src/ask-hold.faults.mjs). */
const TAKEN_BACK = "keys given to a page that is first held are taken back as the dock hears that they left its document, before the walk looks; the unit tests hold this fault";
const MEANS = 'el("small", { id: "host-means" }, `${ALLOWING_MEANS} ${HOST_WORDS.kept}`),';
const WHY = "why: `What follows is @${at.service}'s own page. It asks for ${at.forWhom} about what ${namedApp(at.asker.app, at.asker.name)} wants to send · ${at.path}`,";
const TITLE = "    const title = `Nothing was sent: ${name} said no`;";
/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- a host for an app's files ----
    { name: "the question names the app by its listing's name, raw", file: MADE, find: `el("b", {}, namedApp(at.app, at.name)),`, put: `el("b", {}, at.name || at.app),` },
    { name: "what allowing means is not in the question", file: MADE, find: `        ${MEANS}\n`, put: "" },
    { name: "what allowing means is behind a press", file: MADE, find: MEANS, put: `el("button", { class: "info", type: "button", "data-tip": ALLOWING_MEANS }),` },
    { name: "what allowing means is not drawn", file: DOCK, find: "#bar #host-means { display: block;", put: "#bar #host-means { display: none;" },
    { name: "what allowing means is in letters too small to read", file: DOCK, find: "#bar #host-means { display: block; margin-top: 6px; color: var(--soft); font-size: 12.5px;", put: "#bar #host-means { display: block; margin-top: 6px; color: var(--soft); font-size: 9px;" },
    { name: "both answers are drawn as the primary one", file: MADE, find: `el("button", { class: "press quiet", type: "button", "data-do": HOST_NO, [ANSWERS]: "" }`, put: `el("button", { class: "press", type: "button", "data-do": HOST_NO, [ANSWERS]: "" }` },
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
    { name: "a changed height does not hold the page again", file: RULE, find: CHANGED, put: CHANGED.replace("changedAt: now", "changedAt: sheet.changedAt ?? now") },
    { name: "a height that changes while the page is held does not start the hold again (counted from the first change)", file: RULE, find: CHANGED, put: CHANGED.replace("changedAt: now", "changedAt: sheet.changedAt !== undefined && now < sheet.changedAt + sheet.holdMs ? sheet.changedAt : now") },
    { name: "a changed height holds the page and is not given to the sheet", file: RULE, find: CHANGED, put: CHANGED.replace("height: tall", "height: sheet.height ?? tall") },
    // (THE KEYS: while a sheet is FIRST held the page may not have them; held AGAIN, nothing is done about them.)
    { name: "a sheet that is first held lets the keys through: its page may have them as soon as it is drawn", file: FRAME, find: TAKES, put: "keyed = stands.shown && at.pressable();" },
    { name: "keys a page took by itself while its sheet is first held are left in it", file: FRAME, find: MOVED, put: "if (over) return;" },
    { name: "a sheet that is held again makes the frame of its page inert", file: FRAME, find: INERT, put: 'at.frame.toggleAttribute("inert", !keyed || stands.held);' },
    { name: "a sheet that is held again takes the keys from its page to its title bar", file: FRAME, find: OUT, put: "if (!keyed || stands.held) park();" },
    { name: "a sheet that is held again gives the keys to its page when that hold ends, although the person had them elsewhere", file: FRAME, find: HAD, put: "const had = keyed && !(waits && !stands.held);" },
    { name: "a sheet that is held again gives the keys to its page as that hold begins, although the person had them elsewhere", file: FRAME, find: FREED, put: "if ((keyed && !had) || (keyed && stands.held)) {" },
    { name: "keys a page took while its sheet is held again are taken back", file: FRAME, find: MOVED, put: "if (!over && (!keyed || waits)) park();" },
    { name: "a sheet that is held again lets the pointer through: it says wait only while it holds the keys too", file: FRAME, find: WAIT, put: "waits = stands.held && !sheet.gone && !keyed;" },
    { name: "a press on the held sheet takes the keys from what has them", file: FRAME, find: PRESSED, put: "if (over) return;" },
    { name: "the keys are not given to the page when its first hold ends", file: FRAME, find: FREED, put: "if (keyed && !had && first) {" },
    { name: "the keys are given to the page as soon as it is drawn, while it is first held", file: FRAME, find: FREED, put: "if ((first || (keyed && !had)) && at.pressable()) {", unseen: TAKEN_BACK },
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
    // ---- the dock's own questions: when an answer takes a press (answer-hold.ts), and how a held one is drawn ----
    { name: "a held answer of the dock's own is not marked", file: ANSWER, find: A_MARK, put: "one.removeAttribute(HELD);" },
    { name: "a held answer of the dock's own is disabled besides: a button that had the keys loses them", file: ANSWER, find: A_MARK, put: 'if (held) one.setAttribute(HELD, "true");\n            else one.removeAttribute(HELD);\n            (one as unknown as { disabled: boolean }).disabled = held;' },
    { name: "an answer of the dock's own never comes free", file: ANSWER, find: A_EDGE, put: A_EDGE.replace('edge === "moved"', "true") },
    { name: "what the watch tells of the answers is kept, and they are not marked for it until the page draws again", file: ANSWER, find: A_EDGE, put: 'held = edge === "moved";' },
    { name: "every press on an answer of the dock's own is taken, held or not", file: ANSWER, find: A_TAKES, put: "watch?.look();\n        return true;" },
    { name: "no press on an answer of the dock's own is ever taken", file: ANSWER, find: A_TAKES, put: "watch?.look();\n        return false;" },
    { name: "a held press on an answer is kept from its doing, and the dock's page hears of it all the same", file: ANSWER, find: A_CLICK, put: A_CLICK.replace("\n        event.stopPropagation();", "") },
    { name: "a press that begins on a held answer takes the keys", file: ANSWER, find: `        ${A_DOWN}\n`, put: "" },
    { name: "a press that begins beside the held answers, on the question's own ground, takes the keys", file: ANSWER, find: A_DOWN, put: "if (answer(event.target) && !takes()) event.preventDefault();" },
    { name: "a key pressed now is kept from an answer, as one that was down already is", file: ANSWER, find: A_KEY, put: A_KEY.replace("event.repeat === true && ", "") },
    { name: "the dock's page says it drew, and the answers are not looked at for a move", file: ANSWER, find: A_SAME, put: "if (question === up) void 0;" },
    { name: "another question is not held from its drawing: it has what the last one's answers had", file: ANSWER, find: A_NEW, put: A_NEW.replace("\n                held = true;", "") },
    { name: "every drawing of the dock's page starts the answers' moment again, moved or not", file: ANSWER, find: A_SAME, put: "if (question === up && question === undefined) watch?.look();" },
    { name: "another question in the same element is taken for the one before", file: ANSWER, find: A_SAME, put: "if (question !== undefined && up !== undefined) watch?.look();" },
    { name: "a question's own figure is not kept: its answers are held for the pages' moment", file: ANSWER, find: A_WATCH, put: A_WATCH.replace("how.ms ?? STANDING_MS", "STANDING_MS") },
    { name: "the answers of the dock's own are held half as long", file: ANSWER, find: A_WATCH, put: A_WATCH.replace("how.ms ?? STANDING_MS", "(how.ms ?? STANDING_MS) / 2") },
    { name: "the answers of the dock's own are held twice as long", file: ANSWER, find: A_WATCH, put: A_WATCH.replace("how.ms ?? STANDING_MS", "(how.ms ?? STANDING_MS) * 2") },
    { name: "answers that came in moving are not looked at when that ends: their moment starts again when it is up", file: ANSWER, find: '        ["animationend", ended],\n', put: "" },
    { name: "a held answer of the dock's own is drawn as one that takes a press", file: DOCK, find: A_DRAWN, put: "" },
    { name: "a held answer of the dock's own is all but gone", file: DOCK, find: A_DRAWN, put: A_DRAWN.replace("opacity: 0.6;", "opacity: 0.1;") },
    { name: "a held answer of the dock's own is under the pointer that says press", file: DOCK, find: A_DRAWN, put: A_DRAWN.replace(" cursor: default;", "") },
    { name: "a held answer of the dock's own is drawn larger, and what stands beside it moves", file: DOCK, find: A_DRAWN, put: A_DRAWN.replace("cursor: default;", "cursor: default; padding: 12px 22px;") },
    { name: "a held answer of the dock's own gets a word, and is wider for it", file: DOCK, find: A_DRAWN, put: `${A_DRAWN}\n[data-answers][aria-disabled="true"]::after { content: " …"; }` },
    { name: "a held answer of the dock's own moves", file: DOCK, find: A_DRAWN, put: A_DRAWN.replace("cursor: default;", "cursor: default; animation: intro-dot 1s linear infinite;") },
    // ---- a host for files: its two answers ----
    { name: `"Allow" of the question about a host is not marked as an answer`, file: MADE, find: `"data-do": HOST_YES, [ANSWERS]: ""`, put: `"data-do": HOST_YES` },
    { name: `"Don't allow" of the question about a host is not marked as an answer`, file: MADE, find: `"data-do": HOST_NO, [ANSWERS]: ""`, put: `"data-do": HOST_NO` },
    // ---- a page of another network: its two answers ----
    { name: `"Open" of the question about a page of another network is not marked as an answer`, file: MADE, find: `"data-do": OUTSIDE_OPEN, [ANSWERS]: ""`, put: `"data-do": OUTSIDE_OPEN` },
    { name: `"Not now" of the question about a page of another network is not marked as an answer`, file: MADE, find: `"data-do": OUTSIDE_NO, [ANSWERS]: ""`, put: `"data-do": OUTSIDE_NO` },
    // ---- an app that asked again at once: its one answer, and its close ----
    { name: `"Block" of the offer to block an app is not marked as an answer`, file: MADE, find: `"data-do": BLOCK_YES, [ANSWERS]: ""`, put: `"data-do": BLOCK_YES` },
    { name: `"Not now" of the offer to block an app, its close, is marked as an answer and held with it`, file: MADE, find: `el("button", { class: "press quiet", type: "button", "data-do": BLOCK_NO }, words.no)`, put: `el("button", { class: "press quiet", type: "button", "data-do": BLOCK_NO, [ANSWERS]: "" }, words.no)` },
    { name: "the close control a phone has for the offer to block an app is marked as an answer and held with it", file: MADE, find: `"data-do": BLOCK_NO, "aria-label": words.no, title: words.no }`, put: `"data-do": BLOCK_NO, [ANSWERS]: "", "aria-label": words.no, title: words.no }` },
    { name: "while a question's answers are held every press in it is stopped, its close's too", file: ANSWER, find: A_CLICK, put: A_CLICK.replace("!answer(event.target) || takes()", "takes()") },
    // ---- a send in a role, the dock's own sheet: its one answer, the keys as it comes up, and what is opened in it ----
    { name: `"Approve" of the dock's own sheet is not marked as an answer`, file: MADE, find: `"data-do": "role-approve", id: ROLE_APPROVE_ID, [ANSWERS]: ""`, put: `"data-do": "role-approve", id: ROLE_APPROVE_ID` },
    { name: "the keys are given to the answer as its question is drawn, while it is first held", file: ANSWER, find: A_FIRST, put: `${A_FIRST}\n                how.keys?.to()?.focus({ preventScroll: true });` },
    { name: "the keys are never given to the answer", file: ANSWER, find: A_KEYS, put: "void has;" },
    { name: "the keys are not given to the answer from the dock's own place for them", file: ANSWER, find: A_KEYS, put: A_KEYS.replace("has === was.from || ", "") },
    { name: "the keys are not given to the answer where nothing has them", file: ANSWER, find: A_KEYS, put: A_KEYS.replace(" || has === at.nowhere", "") },
    { name: "the keys are taken to the answer from wherever the person put them", file: ANSWER, find: A_KEYS, put: "was.to()?.focus({ preventScroll: true });" },
    { name: "the keys are given to the answer at the end of every hold, not of the first alone", file: ANSWER, find: "        first = undefined;\n        const has = at.keys();", put: "        const has = at.keys();" },
    { name: "a key that was down before an answer had the keys presses it", file: ANSWER, find: `        ${A_KEY}\n`, put: "" },
    { name: "the sizes of the boxes a question stands in are not watched: an answer that moved by one is held only at the press", file: PARTS, find: "for (const box of boxes()) if (box) sizes.observe(box);", put: "void boxes;" },
    // ---- this browser and this page are entered as two accounts: the note's presses, each an answer ----
    { name: `a "Continue as" of the note about two accounts is not marked as an answer`, file: MADE, find: `"data-continue": press.account, [ANSWERS]: ""`, put: `"data-continue": press.account` },
    { name: `"Sign out" of the note about two accounts is not marked as an answer`, file: MADE, find: `"data-do": "sign-out", [ANSWERS]: ""`, put: `"data-do": "sign-out"` },
    // ---- an address that names an account that is not an app: the dock's one link to an account's own address ----
    { name: "the dock's link to an account's own address is not marked as an answer", file: MADE, find: `    link.setAttribute(ANSWERS, "");\n`, put: "" },
    { name: "a held press is not told on, and what the browser itself does with it is not kept from: a held link is followed", file: ANSWER, find: A_CLICK, put: A_CLICK.replace("\n        event.preventDefault();", "") },
    { name: "a press made with another button of the pointer is not held: the middle one follows a held link", file: ANSWER, find: `        ["auxclick", click],\n`, put: "" },
    // ---- a role that was left: the notice's one answer ----
    { name: `"OK" of the notice that a role was left is not marked as an answer`, file: MADE, find: `"data-do": "role-left-ok", id: "role-left-ok", [ANSWERS]: ""`, put: `"data-do": "role-left-ok", id: "role-left-ok"` },
    { name: "the notice's card, the dock's own place for the keys, cannot have them", file: MADE, find: `el("div", { class: "card", tabindex: "-1" }`, put: `el("div", { class: "card" }` },
    { name: "the dock's own place for the keys is taken for a control: a press on it while the answers are held takes the keys there", file: ANSWER, find: `[tabindex]:not([tabindex="-1"])`, put: "[tabindex]" },
    // ---- the two sheets that keep their own hold: their answers moved ----
    ...KEPT.flatMap((sheet) => [
        { name: `${sheet.what}: that its answers moved is not heeded`, file: sheet.core, find: K_MOVED, put: "void 0;" },
        { name: `${sheet.what}: answers that moved are drawn held anew, and the hold's time is not started anew`, file: sheet.core, find: K_MOVED, put: "if (!line[0]) return;\n            moment++;\n            drawn();" },
        { name: `${sheet.what}: its page does not say that its answers moved`, file: sheet.page, find: K_SAYS, put: "moved: () => undefined," },
        { name: `${sheet.what}: its title bar takes the keys again each time the hold starts anew`, file: sheet.page, find: K_KEYS, put: "    }, [which, refused, moment]);" },
        { name: `${sheet.what}: closing it with nothing decided is held as an answer is`, file: sheet.core, find: sheet.closed, put: sheet.late },
        { name: `${sheet.what}: its answers are drawn whole before they take a press`, file: sheet.css, find: sheet.drawn, put: sheet.early },
        // (The page of these two is not the one whose pictures the last fault of this list breaks: each has its own.)
        { name: `${sheet.what}: an error is thrown when it comes up, after it is drawn`, file: sheet.page, find: K_UP, put: `${K_UP}        queueMicrotask(() => {\n            throw new Error("planted");\n        });\n` },
    ]),
    { name: "a sheet that keeps its own hold is told that its answers moved at every look, moved or not", file: ANSWER, find: "const looks = () => watch.look();", put: "const looks = () => (watch.look(), at.moved());" },
    // ---- the dummy-hooks page's own ----
    { name: "an error is thrown whenever a picture is drawn", file: MOCK, find: `    if (!word) return;\n`, put: `    if (!word) return;\n    queueMicrotask(() => {\n        throw new Error("planted");\n    });\n` },
];

await faultRun({ faults: FAULTS, walk: "approvals-mock.mjs", me: "approvals-faults.mjs", scratchName: "approvals-view-faults" });
