// Plants faults, one at a time, in the rule of when the page of another app's question is drawn and when it takes a
// press or a key (ask-hold.ts), in what does the rule to the sheet and the frame (ask-hold-frame.ts), in what holds
// the answers of the dock's OWN questions (answer-hold.ts), and in what the two sheets that keep their own hold do
// when they are told that their answers moved (background-core.ts, signed-core.ts `moved`), and says which tests
// each turns red.
//
//   node src/ask-hold.faults.mjs [rule|frame|answers|background|signed]      (from packages/user/Home/ui; Node 22, offline)
//
// A fault here is what a careless edit makes: every function keeps its name and what it takes, and does the wrong
// thing. Each part, what it imports and its tests are copied to a scratch folder of this run's own, inside this
// package (so that the tests' imports resolve) and outside `src` (so that no other run of the suite meets them); each
// fault is put into a copy of its own, ONE run of the tests goes over all the copies (four at a time at most), and the
// folder is removed when the run ends, however it ends. What a copy imports from beside it that is not copied with it
// is read from `src` itself, as it is: only the part has the fault. The files in `src` are never changed. A fault that leaves
// every test green is a hole in the tests, and a test no fault turns red shows nothing: either is printed and the run
// fails. (The form of src/open-apps.faults.mjs.)
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.resolve(here, "..");

const DRAWN = "if (greetedAt === undefined || height === undefined || changedAt === undefined) return { shown: false, held: true, height, again: undefined };";
const UNLOADED = "if (loadedAt === undefined) return { shown: true, held: true, height, again: undefined };";
const SINCE = "const free = Math.max(loadedAt, greetedAt, changedAt) + sheet.holdMs;";
const ENDS = "return now < free ? { shown: true, held: true, height, again: free } : { shown: true, held: false, height, again: undefined };";
const TAKEN = "if (sheet.gone || tall === undefined || tall === sheet.height) return sheet;";
const CHANGED = "return { ...sheet, height: tall, changedAt: now, ...(over ? { freed: true as const } : {}) };";
const KEYED = "return stands.shown && (!stands.held || sheet.freed === true);";
const FREE_ONCE = "const over = !sheetStands(sheet, now).held;";
const KEPT = "...(over ? { freed: true as const } : {})";
const LOADED = "(sheet.loadedAt !== undefined ? sheet : { ...sheet, loadedAt: now });";
const GREETED = "(sheet.greetedAt !== undefined ? sheet : { ...sheet, greetedAt: now });";

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const HOME_HOLD = "export const ASK_HOLD_MS = STANDING_MS + 200;";
const COMING = "if (!sheet.cameIn) return { shown: true, held: true, height, again: undefined };";
const RULE_FAULTS = [
    ["the hold is lifted while the sheet still comes in", `    ${COMING}\n`, ""],
    ["a sheet that is still coming in is to be looked at again when the hold's time is up, as if a clock could end it", COMING, COMING.replace("again: undefined", "again: Math.max(loadedAt, greetedAt, changedAt) + sheet.holdMs")],
    ["that the sheet has come in is not kept", "(sheet.cameIn ? sheet : { ...sheet, cameIn: true });", "(sheet.cameIn ? sheet : { ...sheet });"],
    ["Home's hold is shorter than the time a page's own buttons must have stood", HOME_HOLD, "export const ASK_HOLD_MS = STANDING_MS - 200;"],
    ["Home's hold is the time a page's own buttons must have stood, with no margin of Home's", HOME_HOLD, "export const ASK_HOLD_MS = STANDING_MS;"],
    ["Home's hold lasts ten times its margin longer", HOME_HOLD, "export const ASK_HOLD_MS = STANDING_MS + 2000;"],
    ["the page is drawn at its hello, whatever was said of its height", DRAWN, "if (greetedAt === undefined) return { shown: false, held: true, height, again: undefined };\n    if (height === undefined || changedAt === undefined) return { shown: true, held: true, height, again: undefined };"],
    ["a page that is not drawn takes a press", DRAWN, DRAWN.replace("held: true", "held: false")],
    ["a height said before the hello does not count: the page is not drawn", DRAWN, DRAWN.replace("changedAt === undefined)", "changedAt === undefined || changedAt < greetedAt)")],
    ["the page is drawn for a height, before its hello is taken", DRAWN, "if (height === undefined || changedAt === undefined) return { shown: false, held: true, height, again: undefined };\n    if (greetedAt === undefined) return { shown: true, held: true, height, again: undefined };"],
    ["the page is not drawn before its frame's load is heard", UNLOADED, "if (loadedAt === undefined) return { shown: false, held: true, height, again: undefined };"],
    ["the page takes a press without its frame's load having been heard", UNLOADED, "if (loadedAt === undefined) return now < Math.max(greetedAt, changedAt) + sheet.holdMs ? { shown: true, held: true, height, again: Math.max(greetedAt, changedAt) + sheet.holdMs } : { shown: true, held: false, height, again: undefined };"],
    ["the hold is counted from the frame's load alone (the hold of before)", SINCE, "const free = loadedAt + sheet.holdMs;"],
    ["the hold does not count the hello", SINCE, "const free = Math.max(loadedAt, changedAt) + sheet.holdMs;"],
    ["the hold does not count the load", SINCE, "const free = Math.max(greetedAt, changedAt) + sheet.holdMs;"],
    ["the hold is counted from the first of the three, not the last", SINCE, "const free = Math.min(loadedAt, greetedAt, changedAt) + sheet.holdMs;"],
    ["the hold ends a millisecond early", ENDS, ENDS.replace("now < free ?", "now + 1 < free ?")],
    ["the hold lasts a millisecond too long", ENDS, ENDS.replace("now < free ?", "now <= free ?")],
    ["the hold is half as long", SINCE, "const free = Math.max(loadedAt, greetedAt, changedAt) + sheet.holdMs / 2;"],
    ["when to look again is said from now, not from when the sheet last moved", ENDS, ENDS.replace("again: free }", "again: now + sheet.holdMs }")],
    ["when to look again is not said", ENDS, ENDS.replace("again: free }", "again: undefined }")],
    ["a free page is said to be looked at again", ENDS, ENDS.replace("held: false, height, again: undefined }", "held: false, height, again: free }")],
    ["a changed height does not hold the page again", CHANGED, CHANGED.replace("changedAt: now", "changedAt: sheet.changedAt ?? now")],
    ["a height that changes while the page is held does not start the hold again (counted from the first change)", CHANGED, CHANGED.replace("changedAt: now", "changedAt: sheet.changedAt !== undefined && now < sheet.changedAt + sheet.holdMs ? sheet.changedAt : now")],
    ["only a taller sheet holds the page again", CHANGED, CHANGED.replace("changedAt: now", "changedAt: sheet.height !== undefined && tall < sheet.height ? (sheet.changedAt ?? now) : now")],
    ["a changed height holds the page and is not given to the sheet", CHANGED, CHANGED.replace("height: tall", "height: sheet.height ?? tall")],
    ["the height the sheet has, said again, holds the page again", TAKEN, "if (sheet.gone || tall === undefined) return sheet;"],
    ["the height is compared as the page said it, not as the sheet has it", TAKEN, "if (sheet.gone || tall === undefined || said === sheet.height) return sheet;"],
    ["what is not a height gives the sheet its least", TAKEN, "if (sheet.gone) return sheet;\n    if (tall === undefined) return sheet.height === undefined ? { ...sheet, height: 160, changedAt: now } : sheet;\n    if (tall === sheet.height) return sheet;"],
    ["what is not a height holds the page again", TAKEN, "if (sheet.gone || tall === sheet.height) return sheet;\n    if (tall === undefined) return sheet.changedAt === undefined ? sheet : { ...sheet, changedAt: now };"],
    ["the height is taken as the page said it, out of the sheet's bounds", "const tall = sheetHeight(said);", "const tall = sheetHeight(said) === undefined ? undefined : (said as number);"],
    ["a load heard again starts the hold again", LOADED, "({ ...sheet, loadedAt: now });"],
    ["a hello heard again starts the hold again", GREETED, "({ ...sheet, greetedAt: now });"],
    ["a page that went elsewhere is drawn again", "if (sheet.gone) return { shown: false, held: true, height, again: undefined };\n", ""],
    ["a page that went elsewhere is not drawn, and takes a press", "if (sheet.gone) return { shown: false, held: true, height, again: undefined };", "if (sheet.gone) return { shown: false, held: false, height, again: undefined };"],
    ["a page that went elsewhere gives the sheet the height it says after", TAKEN, "if (tall === undefined || tall === sheet.height) return sheet;"],
    ["the first hold lets the keys through: a page that is drawn may have them", KEYED, "return stands.shown;"],
    ["a later hold takes the keys from the page", KEYED, "return stands.shown && !stands.held;"],
    ["only a page that was held again may have the keys", KEYED, "return stands.shown && sheet.freed === true;"],
    ["a page that is not drawn may have the keys it had", KEYED, "return !stands.held || sheet.freed === true;"],
    ["that the page was free once is not kept", KEPT, "...(over ? {} : {})"],
    ["a height that changes while the page is first held ends the first hold", FREE_ONCE, "const over = true;"],
    ["a height that changes while the page is held again makes that its first hold", KEPT, "freed: over || undefined"],
];

const HEIGHT = 'if (stands.height !== undefined) at.sheet.style.setProperty("--ask-h", `${stands.height}px`);';
const COVER = 'if (stands.shown) delete at.frame.dataset.waiting;\n        else at.frame.dataset.waiting = "1";';
const PARK = "if (at.keys() === at.frame) at.bar.focus({ preventScroll: true });";
const OUT = "if (!keyed) park();";
const MOVED = "if (!over && !keyed) park();";
const TAKES = "keyed = sheetKeyed(sheet, now) && at.pressable();";
const INERT = 'at.frame.toggleAttribute("inert", !keyed);';
const WAIT = "waits = stands.held && !sheet.gone;";
const HAD = "const had = keyed;";
const PRESSED = "if (!over && waits) press.preventDefault();";
const FREED = "if (keyed && !had) {";
const WHERE = "if (on === null || on === at.frame || on === at.bar || on === at.nowhere) {";
const KEYS = "at.frame.focus({ preventScroll: true });";
const AGAIN = "if (stands.again !== undefined) timer = at.clock.later(look, stands.again - now);";
const WAITED = "moving++;\n                    one.finished.then(ended, ended);";
const FRAME_FAULTS = [
    ["the sheet is taken for come in as it is made, before anybody said it is up", "let sheet = sheetOpened(at.holdMs);", "let sheet = sheetCameIn(sheetOpened(at.holdMs));"],
    ["what moves the frame's boxes is not waited for", WAITED, ""],
    ["what was taken back is waited for for ever", WAITED, "moving++;\n                    one.finished.then(ended);"],
    ["what never ends is waited for", "                    if (one.effect?.getComputedTiming().endTime === Number.POSITIVE_INFINITY) continue;\n", ""],
    ["the first of what moves to end frees the page", "let moving = 1;", "let moving = 0;"],
    ["only the frame's own box is asked what moves it, not what that box is in", "for (let box = at.frame.parentElement; box; box = box.parentElement)", "for (let box = at.frame.parentElement; box; box = null)"],
    ["a sheet nothing moves never comes in", "                }\n            ended();", "                }"],
    ["a sheet that came down is still watched", "        up() {\n            if (over) return;\n", "        up() {\n"],
    ["the frame is uncovered before the sheet has its height", `${HEIGHT}\n        ${COVER}`, `${COVER}\n        ${HEIGHT}`],
    ["the height is not given to the sheet", `        ${HEIGHT}\n`, ""],
    ["the height is given without its unit", HEIGHT, HEIGHT.replace("${stands.height}px", "${stands.height}")],
    ["the frame is never covered", COVER, "delete at.frame.dataset.waiting;"],
    ["the frame is never uncovered", COVER, 'at.frame.dataset.waiting = "1";'],
    ["a page that was drawn and went elsewhere stays uncovered", COVER, COVER.replace("else at.frame", "else if (!shown) at.frame")],
    ["the pointer is held and the keys are let through (inert only while the page is not drawn)", INERT, 'at.frame.toggleAttribute("inert", !stands.shown || !at.pressable());'],
    ["the frame is never without press and key", INERT, 'at.frame.toggleAttribute("inert", false);'],
    ["the frame never takes a press again", INERT, 'at.frame.toggleAttribute("inert", true);'],
    ["the keys are left in a page that went elsewhere with them in it", `        ${OUT}\n`, ""],
    ["a later hold makes the frame inert", INERT, 'at.frame.toggleAttribute("inert", !keyed || stands.held);'],
    ["a later hold takes the keys from the page to the title bar", OUT, "if (!keyed || stands.held) park();"],
    ["a later hold gives the keys to the frame at its end, although they were elsewhere", HAD, "const had = keyed && !(waits && !stands.held);"],
    ["a later hold holds the keys as the first does: the page may have them only while the sheet does not say wait", TAKES, "keyed = !stands.held && at.pressable();"],
    ["the first hold lets the keys through: the page may have them as soon as it is drawn", TAKES, "keyed = stands.shown && at.pressable();"],
    ["the keys are taken out of a page that may have them", OUT, "park();"],
    ["the frame is made inert before the keys are taken out of it", `${OUT}\n        ${INERT}`, `${INERT}\n        ${OUT}`],
    ["the keys are taken to the title bar from whatever has them", PARK, "at.bar.focus({ preventScroll: true });"],
    ["the keys are taken to the title bar without telling the browser to scroll nothing for it", PARK, "if (at.keys() === at.frame) at.bar.focus();"],
    ["keys a held page took by itself are left in it", MOVED, "if (over) return;"],
    ["keys a page took by itself are taken back only while the sheet says wait and the page is drawn (not before it is drawn, not where it may not be pressed)", MOVED, "if (!over && waits && shown) park();"],
    ["keys a page took while its sheet is held again are taken back", MOVED, "if (!over && (!keyed || waits)) park();"],
    ["keys are taken back from a page that may have them", MOVED, "if (!over) park();"],
    ["keys are taken back from the page of a sheet that came down", MOVED, "if (!keyed) park();"],
    ["the sheet does not say wait while the page is held", WAIT, "waits = false;"],
    ["the sheet says wait for ever", WAIT, "waits = true;"],
    ["the sheet says wait for a page that went elsewhere", WAIT, "waits = stands.held;"],
    ["a later hold lets the pointer through: the sheet says wait only while it holds the keys too", WAIT, "waits = stands.held && !sheet.gone && !keyed;"],
    ["a press on the held sheet's body takes the keys from what has them", PRESSED, "if (over) return;"],
    ["a press on the sheet's body is kept from the keys where the sheet does not say wait", PRESSED, "if (!over) press.preventDefault();"],
    ["a press on the sheet's body is kept from the keys after the sheet came down", PRESSED, "if (waits) press.preventDefault();"],
    ["a press on the sheet's body is kept from the keys only while the sheet is held again", PRESSED, "if (!over && waits && keyed) press.preventDefault();"],
    ["a press on the sheet's body is kept from the keys only while the sheet is first held", PRESSED, "if (!over && waits && !keyed) press.preventDefault();"],
    ["a page that may not be pressed takes presses after the hold", TAKES, "keyed = sheetKeyed(sheet, now);"],
    ["the keys are given to the page as soon as it is drawn, during the hold", FREED, "if ((first || (keyed && !had)) && at.pressable()) {"],
    ["the keys are given to the page as a later hold begins, from where the person had left them to nobody", FREED, "if ((keyed && !had) || (keyed && stands.held)) {"],
    ["the keys are not given when the first hold ends", FREED, "if (keyed && !had && first) {"],
    ["the keys are given only where the sheet no longer says wait: not to a page whose first hold was over when it was looked at late", FREED, "if (keyed && !had && !stands.held) {"],
    ["the keys are given without telling the browser to scroll nothing for it", KEYS, "at.frame.focus();"],
    ["the frame has the keys and the page's own window is not given the focus", "                at.frame.contentWindow?.focus();\n", ""],
    ["the page's own window is given the focus before the frame has the keys", `${KEYS}\n                at.frame.contentWindow?.focus();`, `at.frame.contentWindow?.focus();\n                ${KEYS}`],
    ["the keys are taken from wherever the person put them", WHERE, "if (on !== undefined) {"],
    ["the keys are not given back from the title bar, where a hold puts them", WHERE, "if (on === null || on === at.frame || on === at.nowhere) {"],
    ["the keys are not given where they were left to nobody (the body)", WHERE, "if (on === null || on === at.frame || on === at.bar) {"],
    ["the keys are not given where nothing has them", WHERE, "if (on === at.frame || on === at.bar || on === at.nowhere) {"],
    ["the sheet is not looked at again when the hold's time is up", `        ${AGAIN}\n`, ""],
    ["the look is made the hold's time after the last LOOK, not when the hold ends", AGAIN, "if (stands.again !== undefined) timer = at.clock.later(look, at.holdMs);"],
    ["a look that waits is not taken back when another is asked for", "        at.clock.never(timer);\n        timer = undefined;\n", ""],
    ["the page is said to be drawn at every look", "if (first) at.drawn?.();", "if (stands.shown) at.drawn?.();"],
    ["the page is never said to be drawn", "if (first) at.drawn?.();", "if (first && !stands.shown) at.drawn?.();"],
    ["whether the page is drawn is not said", "            return shown;", "            return false;"],
    ["after the sheet came down the frame is still worked on", "        if (over) return;\n        at.clock.never(timer);", "        at.clock.never(timer);"],
    ["the sheet that came down still says wait", '            at.sheet.classList.toggle("hold", false);\n', ""],
    ["the look that waits outlives the sheet", "            over = true;\n            at.clock.never(timer);", "            over = true;"],
    ["the frame's load is not passed on to the rule", "loaded: () => heard(sheetLoaded(sheet, at.clock.now())),", "loaded: () => heard(sheet),"],
    ["the hello is not passed on to the rule", "greeted: () => heard(sheetGreeted(sheet, at.clock.now())),", "greeted: () => heard(sheet),"],
    ["what the page says of its height is not passed on to the rule", "said: (said) => heard(sheetSaid(sheet, said, at.clock.now())),", "said: () => heard(sheet),"],
    ["that the page went elsewhere is not passed on to the rule", "gone: () => heard(sheetGone(sheet)),", "gone: () => heard(sheet),"],
    ["what happened is kept and the sheet is not looked at for it", "        sheet = next;\n        look();", "        sheet = next;"],
    ["the rule is asked with no hold at all", "let sheet = sheetOpened(at.holdMs);", "let sheet = sheetOpened(0);"],
    ["a sheet comes up with the height of the sheet before", '    at.sheet.style.removeProperty("--ask-h");\n', ""],
];

// ---- the dock's own questions: when one of their answers takes a press (answer-hold.ts) ----
const A_MARK = 'if (held) one.setAttribute(HELD, "true");\n            else one.removeAttribute(HELD);';
const A_EDGE = 'held = edge === "moved";\n        mark();';
const A_KEYS = "if (has === was.from || has === null || has === undefined || has === at.nowhere) was.to()?.focus({ preventScroll: true });";
const A_IS = "return on !== null && on !== undefined && answers().includes(on as AnswerControl) ? on : undefined;";
const A_ON = "(target as { closest?(selector: string): unknown } | null)?.closest?.(MARKED);";
const A_TAKES = "watch?.look();\n        return !held;";
const A_CLICK = "if (!answer(event.target) || takes()) return;\n        event.preventDefault();\n        event.stopPropagation();";
const A_OWN = "const own = !answer(event.target) && (event.target as { closest?(selector: string): unknown } | null)?.closest?.(CONTROL);";
const A_DOWN = "if (up !== undefined && !own && !takes()) event.preventDefault();";
const A_KEY = 'if (event.repeat === true && (event.key === "Enter" || event.key === " ") && answer(event.target)) event.preventDefault();';
const A_SAME = "if (question === up) watch?.look();";
const A_NEW = "watch?.stop();\n                up = question;\n                held = true;";
const A_FIRST = "first = question === undefined ? undefined : how.keys;";
const A_WATCH = "standing(answers, how.ms ?? STANDING_MS, told, at.parts);";
const A_END = "over = true;\n            watch?.stop();";
const M_WATCH = 'standing(at.answers, 0, (edge) => void (edge === "moved" && at.moved()), at.parts);';
const ANSWER_FAULTS = [
    ["a held answer is not marked", A_MARK, "one.removeAttribute(HELD);"],
    ["an answer that has stood stays marked", A_MARK, 'one.setAttribute(HELD, "true");'],
    ["a held answer is marked with no word (which says nothing to who reads the mark)", A_MARK, A_MARK.replace('"true"', '""')],
    ["an answer never comes free", A_EDGE, A_EDGE.replace('edge === "moved"', "true")],
    ["a move the watch tells of does not hold the answers", A_EDGE, A_EDGE.replace('edge === "moved"', "false")],
    ["what the watch tells is kept and the answers are not marked for it until the page draws again", A_EDGE, 'held = edge === "moved";'],
    ["the keys are given at the end of every hold, not of the first alone", "        first = undefined;\n        const has = at.keys();", "        const has = at.keys();"],
    ["the keys are not given from the dock's own place for them", A_KEYS, A_KEYS.replace("has === was.from || ", "")],
    ["the keys are not given where nothing has them (null)", A_KEYS, A_KEYS.replace("has === null || ", "")],
    ["the keys are not given where nothing has them (none)", A_KEYS, A_KEYS.replace("has === undefined || ", "")],
    ["the keys are not given where the body has them", A_KEYS, A_KEYS.replace(" || has === at.nowhere", "")],
    ["the keys are taken from wherever the person put them", A_KEYS, "was.to()?.focus({ preventScroll: true });"],
    ["the keys are given without telling the browser to scroll nothing for it", A_KEYS, A_KEYS.replace("focus({ preventScroll: true })", "focus()")],
    ["the keys are given as the question is drawn, during its first hold", A_FIRST, `${A_FIRST}\n                how.keys?.to()?.focus({ preventScroll: true });`],
    ["a question's place for the keys is the one of the question before", A_FIRST, "first = first ?? how.keys;"],
    ["an answer of another element is held as this one's", A_IS, "return on !== null && on !== undefined ? on : undefined;"],
    ["only a press on the answer's own element counts, not one on what is in it", A_ON, "target;"],
    ["the place is not looked at as a press comes", A_TAKES, "return !held;"],
    ["every press is taken", A_TAKES, "watch?.look();\n        return true;"],
    ["no press is ever taken", A_TAKES, "watch?.look();\n        return false;"],
    ["a held press is kept from its doing and still told to who hears after", A_CLICK, A_CLICK.replace("\n        event.stopPropagation();", "")],
    ["a held press is not told on, and its doing is not kept from", A_CLICK, A_CLICK.replace("\n        event.preventDefault();", "")],
    ["the close is held as an answer is", A_CLICK, A_CLICK.replace("!answer(event.target) || ", "")],
    ["a press made with another button of the pointer is not held: the middle one follows a held link", '        ["auxclick", click],\n', ""],
    ["a press that begins on a held answer takes the keys", `        ${A_DOWN}\n`, ""],
    ["a press that begins on an answer that has stood is kept from the keys too", A_DOWN, "if (!own) event.preventDefault();"],
    ["a press that begins on anything in the element is kept from the keys while the answers are held, on its close too", A_DOWN, "if (!takes()) event.preventDefault();"],
    ["a press that begins on a held answer is stopped on its way, and may take the keys", A_DOWN, "if (!own && !takes()) event.stopPropagation();"],
    ["a press that begins beside the held answers, on the element's own ground, takes the keys", A_DOWN, "if (answer(event.target) && !takes()) event.preventDefault();"],
    ["with no question up a press that begins on the element's ground is kept from the keys all the same", A_DOWN, "if (!own && !takes()) event.preventDefault();"],
    ["the dock's own place for the keys is taken for a control: a press there while the answers are held takes the keys", '[tabindex]:not([tabindex="-1"])', "[tabindex]"],
    ["nothing with a tabindex is a control: a press on what a person's Tab reaches is kept from the keys while the answers are held", ', [tabindex]:not([tabindex="-1"])', ""],
    ["a held answer is taken for a control that is none: a press that begins on it takes the keys", A_OWN, A_OWN.replace("!answer(event.target) && ", "")],
    ["a key that was down already presses an answer", `        ${A_KEY}\n`, ""],
    ["a key pressed now is kept from an answer as one that was down is", A_KEY, A_KEY.replace("event.repeat === true && ", "")],
    ["a held-down Enter presses an answer", A_KEY, A_KEY.replace('(event.key === "Enter" || event.key === " ")', 'event.key === " "')],
    ["a held-down Space presses an answer", A_KEY, A_KEY.replace('(event.key === "Enter" || event.key === " ")', 'event.key === "Enter"')],
    ["every key that was down is kept from an answer, not Enter and Space alone", A_KEY, A_KEY.replace('(event.key === "Enter" || event.key === " ") && ', "")],
    ["a key that was down is kept from the close too", A_KEY, A_KEY.replace(" && answer(event.target)", "")],
    ["what is heard in the element is heard after the others, not before", "for (const [type, run] of hears) at.within.addEventListener(type, run, true);", "for (const [type, run] of hears) at.within.addEventListener(type, run, false);"],
    ["a press is not heard", '        ["click", click],\n', ""],
    ["a press's beginning is not heard", '        ["mousedown", down],\n', ""],
    ["a key is not heard", '        ["keydown", key],\n', ""],
    ["the end of a motion in the element is not looked at", '        ["animationend", ended],\n', ""],
    ["a motion in the element that was taken back is not looked at", '        ["animationcancel", ended],\n', ""],
    ["the end of a change that glides is not looked at", '        ["transitionend", ended],\n', ""],
    ["a change that glides and was taken back is not looked at", '        ["transitioncancel", ended],\n', ""],
    ["the end of a motion is heard and the place is not looked at", "const ended = () => watch?.look();", "const ended = () => undefined;"],
    ["the page's word that it drew is not looked at for a move", A_SAME, "if (question === up) void 0;"],
    ["another question in the same element is taken for the one before", A_SAME, "if (question !== undefined && up !== undefined) watch?.look();"],
    ["the watch of the question before is left running", A_NEW, A_NEW.replace("watch?.stop();\n                ", "")],
    ["another question is not held from its drawing: it has what the last one's answers had", A_NEW, A_NEW.replace("\n                held = true;", "")],
    ["a question's own figure is not kept: the pages' is used", A_WATCH, A_WATCH.replace("how.ms ?? STANDING_MS", "STANDING_MS")],
    ["a question that says no figure is held twice the pages' moment", A_WATCH, A_WATCH.replace("how.ms ?? STANDING_MS", "how.ms ?? STANDING_MS * 2")],
    ["a question that says no figure is held half the pages' moment", A_WATCH, A_WATCH.replace("how.ms ?? STANDING_MS", "how.ms ?? STANDING_MS / 2")],
    ["what is drawn is not marked when the page says it drew", "            }\n            mark();\n", "            }\n"],
    ["the page's word that something around the answers changed is not looked at", "        look() {\n            watch?.look();\n        },", "        look() {},"],
    ["an element that is done with still takes a question", "            if (over) return;\n", ""],
    ["the watch outlives the element", A_END, "over = true;"],
    ["an element that is done with still hears what happens in it", "            for (const [type, run] of hears) at.within.removeEventListener(type, run, true);\n", ""],
    ["a sheet's answers are held by the watch for the pages' moment: a move within it is not told", M_WATCH, M_WATCH.replace("at.answers, 0,", "at.answers, STANDING_MS,")],
    ["a sheet is told when its answers have stood, not when they moved", M_WATCH, M_WATCH.replace('edge === "moved"', 'edge === "still"')],
    ["a sheet is told at every word of the watch", M_WATCH, M_WATCH.replace('edge === "moved" && ', "")],
    ["a sheet's answers are not looked at for what the page hears", "const looks = () => watch.look();", "const looks = () => undefined;"],
    ["a sheet hears what happens in the page after the others, not before", "for (const type of hears) at.page.addEventListener(type, looks, true);", "for (const type of hears) at.page.addEventListener(type, looks, false);"],
    ["a sheet's answers are not looked at as a press comes", 'const hears: MovesHeard[] = ["click", "animationend",', 'const hears: MovesHeard[] = ["animationend",'],
    ["a sheet's answers are not looked at when a motion ends", '"click", "animationend", "animationcancel",', '"click", "animationcancel",'],
    ["a sheet's answers are not looked at when a motion is taken back", '"animationend", "animationcancel", "transitionend",', '"animationend", "transitionend",'],
    ["a sheet's answers are not looked at when a change that glides ends", '"animationcancel", "transitionend", "transitioncancel"];', '"animationcancel", "transitioncancel"];'],
    ["a sheet's answers are not looked at when a change that glides is taken back", '"transitionend", "transitioncancel"];', '"transitionend"];'],
    ["a sheet's word that it drew is not looked at", "        look: () => watch.look(),", "        look: () => undefined,"],
    ["a sheet that is done with still hears what happens in the page", "            for (const type of hears) at.page.removeEventListener(type, looks, true);\n", ""],
    ["a sheet's watch outlives it", "            watch.stop();\n", ""],
];

// ---- the two sheets that keep their own hold: told that their answers moved (background-core.ts, signed-core.ts) ----
const KEPT_MOVED = "if (!line[0]) return;\n            hold();\n            drawn();";
/** (`figure`: the sheet's one figure, by its name in that file.) */
const movedFaults = (figure) => [
    ["a move is not heeded", KEPT_MOVED, "void 0;"],
    ["a move draws the hold anew and does not start its time anew", KEPT_MOVED, "if (!line[0]) return;\n            moment++;\n            drawn();"],
    ["a move starts the hold's time anew and the view is not told: nothing is drawn anew", KEPT_MOVED, "if (!line[0]) return;\n            hold();"],
    ["a move starts the time anew under the same moment: the view has nothing new to draw", KEPT_MOVED, "if (!line[0]) return;\n            since = now();\n            drawn();"],
    ["a move that comes while the answers are held is not counted", KEPT_MOVED, `if (!line[0] || now() - since < ${figure}) return;\n            hold();\n            drawn();`],
    ["with no question up a move starts a moment all the same, and the view is told to draw", KEPT_MOVED, "hold();\n            drawn();"],
    // (What a walk no longer sees by itself: the sheet comes down moving, and its coming to rest is a move.)
    ["with no word of a move, the hold is counted from when the question came, not from when the sheet came into view", "            if (!visible || !line[0]) return;\n            hold();\n", "            if (!visible || !line[0]) return;\n"],
];
/** The parts: the file the faults go into, what is copied with it of what it imports from beside it, and its tests. */
const SETS = [
    { name: "rule", model: "ask-hold.ts", beside: ["ask-sheet.ts"], tests: "ask-hold.test.ts", faults: RULE_FAULTS },
    { name: "frame", model: "ask-hold-frame.ts", beside: ["ask-hold.ts", "ask-sheet.ts"], tests: "ask-hold-frame.test.ts", faults: FRAME_FAULTS },
    { name: "answers", model: "answer-hold.ts", beside: [], tests: "answer-hold.test.ts", faults: ANSWER_FAULTS },
    { name: "background", model: "background-core.ts", beside: [], tests: "background-moved.test.ts", faults: movedFaults("BACKGROUND_HOLD_MS") },
    { name: "signed", model: "signed-core.ts", beside: [], tests: "signed-moved.test.ts", faults: movedFaults("SIGNED_HOLD_MS") },
];
/** `node src/ask-hold.faults.mjs rule`: one part only. */
const only = process.argv[2];
const sets = SETS.filter((set) => !only || set.name === only);
if (!sets.length) throw new Error(`no such part: ${only} (${SETS.map((set) => set.name).join(", ")})`);

mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
const PREFIX = path.join(pkg, ".tmp", "ask-hold-faults-");
const scratch = mkdtempSync(PREFIX);
const clean = () => {
    // (Only this run's own folder, made above.)
    if (scratch.startsWith(PREFIX) && scratch.length > PREFIX.length) rmSync(scratch, { recursive: true, force: true });
};
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => (clean(), process.exit(130)));

/** A copy's text: what it imports from outside this package by a path from `src` (the library's files) is read from where that path leads from here. */
const OUTSIDE = '"../../../CommonApi/';
const fromHere = (text) => text.replaceAll(OUTSIDE, `"${path.resolve(here, "../../../CommonApi")}/`);
/** And what it imports from beside it that is not among the files `copied` with it is read from `src` itself. */
const fromSrc = (text, copied) => text.replace(/(from |import )"\.\/([^"]+)"/g, (all, lead, name) => (copied.includes(`${name}.ts`) || copied.includes(name) ? all : `${lead}"${path.join(here, name)}"`));
const tag = (set, n) => `${set.name}-${String(n).padStart(3, "0")}`;
let holes = 0;
/** The tests no planted fault has turned red: a test that stays here shows nothing. */
const idle = [];
try {
    for (const set of sets) {
        const source = readFileSync(path.join(here, set.model), "utf8");
        // (Copy 000 is the part as it is: every test must be green there.)
        const copies = [source, ...set.faults.map(([what, as, faulty]) => {
            const times = source.split(as).length - 1;
            if (times !== 1) throw new Error(`"${what}": the text to change is in ${set.model} ${times} times, not once:\n${as}`);
            return source.replace(as, () => faulty);
        })];
        copies.forEach((model, n) => {
            // (Under `src`, where this package's own configuration of the tests looks for them.)
            const dir = path.join(scratch, "src", tag(set, n));
            mkdirSync(dir, { recursive: true });
            const copied = [set.model, ...set.beside, set.tests];
            writeFileSync(path.join(dir, set.model), fromSrc(fromHere(model), copied));
            for (const file of [...set.beside, set.tests]) writeFileSync(path.join(dir, file), fromSrc(fromHere(readFileSync(path.join(here, file), "utf8")), copied));
        });
    }
    const report = path.join(scratch, "report.json");
    const run = spawnSync("yarn", ["vitest", "run", "--root", scratch, "--maxWorkers=4", "--minWorkers=1", "--reporter=json", `--outputFile=${report}`], { cwd: pkg, encoding: "utf8", timeout: 600_000, maxBuffer: 64 * 1024 * 1024 });
    if (run.error) throw run.error;
    let results;
    try {
        results = JSON.parse(readFileSync(report, "utf8")).testResults;
    } catch {
        throw new Error(`the tests did not run:\n${run.stdout}\n${run.stderr}`);
    }
    for (const set of sets) {
        /** The tests of copy `n`, each by its whole name: all of them, and the failed ones. */
        const of = (n) => {
            const file = results.find((one) => path.basename(path.dirname(one.name)) === tag(set, n) && path.basename(one.name) === set.tests);
            // (A fault that keeps the file from loading turns every test of it red: that is said as such.)
            if (!file) throw new Error(`copy ${tag(set, n)} was not run:\n${run.stderr}`);
            if (!file.assertionResults.length) return { every: [], failed: ["(the file did not load)"], broken: file.message ?? "" };
            return { every: file.assertionResults.map((test) => test.fullName), failed: file.assertionResults.filter((test) => test.status !== "passed").map((test) => test.fullName) };
        };
        const sound = of(0);
        if (sound.broken !== undefined) throw new Error(`${set.tests} does not load before any fault is planted:\n${sound.broken}`);
        if (sound.failed.length) throw new Error(`${set.tests} is red before any fault is planted: ${sound.failed.join("; ")}`);
        console.log(`\n${set.model}  (${set.tests})\nno fault planted: every test green\n`);
        let left = sound.every.slice();
        set.faults.forEach(([what], at) => {
            const { failed, broken } = of(at + 1);
            // (A copy that does not load is not a fault a test saw: the fault is badly made.)
            if (broken !== undefined) throw new Error(`"${what}": the copy with this fault does not load:\n${broken}`);
            if (!failed.length) holes++;
            left = left.filter((name) => !failed.includes(name));
            console.log(`${failed.length ? "RED  " : "GREEN"} ${what}`);
            for (const name of failed) console.log(`        -> ${name}`);
        });
        idle.push(...left.map((name) => `${set.tests}: ${name}`));
    }
} finally {
    clean();
}
console.log(holes ? `\n${holes} FAULT(S) NO TEST SAW` : "\nevery planted fault turned a test red");
console.log(idle.length ? `${idle.length} TEST(S) NO PLANTED FAULT TURNED RED:\n${idle.map((name) => `        ${name}`).join("\n")}` : "every test was turned red by a planted fault");
process.exit(holes || idle.length ? 1 : 0);
