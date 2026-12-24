// Plants faults, one at a time, in the one rule of the dock's holds (hold.ts: what is left of a hold, the wait for its
// end, the dock's own answers turned off and on, a page's frame held) and in what holds the window of an approval
// that the small bar moved (bar-room.ts), and says which tests each turns red (test/planted.mjs has the way).
//
//   node src/hold.faults.mjs [hold|bar-room]        (from packages/user/Home/ui; Node 22, offline)
//
// EACH TEST OF THE TWO FILES HOLDS ONE THING (one `expect`): a test a fault turns red is that line turned red, and
// the line under it says how what was found differs from what was expected.
import { plant } from "./test/planted.mjs";

const LEFT = "    return left <= 0 ? 0 : left < ms ? left : ms;\n";
const COUNTED = "    const left = since + ms - now;\n";
const NOT_BEGUN = "    if (since === undefined) return Infinity;\n";
const WAITS = "        if (ms > 0) return void (Number.isFinite(ms) && (stop = later(look, Math.ceil(ms))));\n";
const OVER = "        waits = false;\n        over();\n";
const STOPS = "        waits = false;\n        stop?.();\n";
const LATER = "    const wait = setTimeout(does, ms);\n    return () => clearTimeout(wait);\n";
const AS = `(on ? { disabled: "", [HELD]: "" } : {})`;
const OFF = "        if (on && !answer.disabled) {\n            answer.disabled = true;\n            answer.toggleAttribute(HELD, true);\n";
const ON = "        } else if (!on && answer.hasAttribute(HELD)) {\n            answer.toggleAttribute(HELD, false);\n            answer.disabled = false;\n";
// ---- a page's frame, held ----
const SAID = `    if (held) held.stays = on;\n    else frame.toggleAttribute("inert", on);\n`;
const READ = `stays: frame.hasAttribute("inert")`;
const INERT = `        frame.toggleAttribute("inert", true);\n`;
const MARKED = "        frame.toggleAttribute(HELD, true);\n";
const OUT = "            if (kept.get(frame) !== mine || at.on() !== frame) return;\n";
const ITS = "            mine.its = true;\n";
const AT_START = "        out();\n";
const HEARD = "            wait?.();\n            wait = at.later(out, 0);\n";
const FREED = "            hearNoMore();\n            wait?.();\n";
const MEANT = "    if (meant) of.its = true;\n";
const ONCE = "        if (!runs) return;\n";
const LAST = "        if (--of.holds > 0) return;\n";
const FORGOT = "        kept.delete(frame);\n";
const UNMARKED = "        frame.toggleAttribute(HELD, false);\n";
const AS_WAS = `        frame.toggleAttribute("inert", of.stays);\n`;
const GIVES = "        if (!over || !of.its || of.stays || (on !== undefined && on !== of.place)) return;\n";
const TO_FRAME = "        frame.focus({ preventScroll: true });\n";
const TO_WINDOW = "        frame.contentWindow?.focus();\n";

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const HOLD_FAULTS = [
    // ---- the one rule ----
    ["no hold is ever on: nothing is ever left of one", LEFT, "    return left <= 0 ? 0 : 0;\n"],
    ["a hold is over a ms before its time", LEFT, LEFT.replace("left <= 0", "left <= 1")],
    ["a part of a ms that is left is nothing", COUNTED, "    const left = Math.floor(since + ms - now);\n"],
    ["held only while a whole ms is left", "holdLeft(since, now, ms) > 0;", "holdLeft(since, now, ms) >= 1;"],
    ["a hold that has not begun is over", NOT_BEGUN, "    if (since === undefined) return 0;\n"],
    ["a hold that has not begun has a whole hold left, and so an end", NOT_BEGUN, "    if (since === undefined) return ms;\n"],
    ["a clock that was set back holds for as long as it was set back", LEFT, "    return left <= 0 ? 0 : left;\n"],
    ["a time that is no number is a hold that is over", LEFT, LEFT.replace("left <= 0", "!(left > 0)")],
    // ---- the wait for its end ----
    ["the wait is a second, whatever is left", WAITS, WAITS.replace("Math.ceil(ms)", "1000")],
    ["it is over when the wait is up, whatever the rule says then", WAITS, WAITS.replace("later(look, Math.ceil(ms))", "later(() => over(), Math.ceil(ms))")],
    ["nobody is told that it is over", OVER, "        waits = false;\n"],
    ["it is said to be over each time a wait is up after its end", OVER, "        over();\n"],
    ["the wait asked for is what is left, a part of a ms too", WAITS, WAITS.replace("Math.ceil(ms)", "ms")],
    ["a hold that has not begun is waited for", WAITS, WAITS.replace("Number.isFinite(ms) && ", "")],
    ["a hold that is over already is waited for all the same", WAITS, WAITS.replace("if (ms > 0)", "if (ms >= 0)")],
    ["stopped, the wait is not given up", STOPS, "        waits = false;\n"],
    ["stopped, it is said to be over when the wait is up all the same", STOPS, "        stop?.();\n"],
    // ---- the page's own way to do a thing later ----
    ["later is at once", LATER, LATER.replace("setTimeout(does, ms)", "setTimeout(does, 0)")],
    ["later is never", LATER, LATER.replace("setTimeout(does, ms)", "setTimeout(() => undefined, ms)")],
    ["what was taken back is done all the same", LATER, LATER.replace("clearTimeout(wait)", "void wait")],
    // ---- the dock's own answers, off and on ----
    ["an answer a builder draws held is off and not marked", AS, `(on ? { disabled: "" } : {})`],
    ["an answer a builder draws held is marked and not off", AS, `(on ? { [HELD]: "" } : {})`],
    ["an answer a builder draws is off whether or not it is held", AS, `({ disabled: "", [HELD]: "" })`],
    ["held, an answer is off and not marked: it stays off for good", OFF, OFF.replace("            answer.toggleAttribute(HELD, true);\n", "")],
    ["held, an answer is marked and not off", OFF, OFF.replace("            answer.disabled = true;\n", "")],
    ["an answer that was off for a reason of its own is marked as held", OFF, OFF.replace("if (on && !answer.disabled) {", "if (on) {")],
    ["over, an answer keeps the mark", ON, ON.replace("            answer.toggleAttribute(HELD, false);\n", "")],
    ["over, an answer stays off", ON, ON.replace("            answer.disabled = false;\n", "")],
    ["over, every answer is turned on, the hold's or not", ON, ON.replace("} else if (!on && answer.hasAttribute(HELD)) {", "} else if (!on) {")],
    // ---- a page's frame, held: inert and marked ----
    ["a held frame is not inert: the pointer and Tab reach its page", INERT, ""],
    ["a held frame is not marked: it is not seen to be held", MARKED, ""],
    ["over, the frame keeps the mark", UNMARKED, ""],
    ["over, the frame stays inert", AS_WAS, `        frame.toggleAttribute("inert", true);\n`],
    ["over, the frame is not inert, whatever its own reasons", AS_WAS, `        frame.toggleAttribute("inert", false);\n`],
    ["whether the frame was inert for a reason of its own is not read", READ, "stays: false"],
    ["a reason of the frame's own that goes during the hold ends the hold's inert at once", SAID, SAID.replace("    else frame", "    frame")],
    ["what is said of the frame's own reasons during a hold is forgotten", SAID, SAID.replace("held.stays = on;", "return;")],
    ["a frame no hold keeps is not made inert when that is said", SAID, "    if (held) held.stays = on;\n"],
    ["a frame that was let go is still taken for held", FORGOT, ""],
    // ---- the keyboard is kept out ----
    ["the keyboard that stands in the frame as the hold begins is left there", AT_START, ""],
    ["the keyboard is taken to the dock's place from wherever it stands", OUT, "            if (kept.get(frame) !== mine) return;\n"],
    ["the page takes the keyboard during the hold: it is left there", HEARD, "            wait?.();\n"],
    ["the page takes the keyboard: it is taken out at once, not one task later", HEARD, "            out();\n"],
    ["the page takes the keyboard: it is taken out a second later", HEARD, HEARD.replace("at.later(out, 0)", "at.later(out, 1000)")],
    ["the page takes the keyboard: it is taken out the first time only", HEARD, HEARD.replace("wait = at.later", "wait ??= at.later")],
    ["heard twice before a task passed, both waits run", HEARD, "            wait = at.later(out, 0);\n"],
    ["the hold over, the dock goes on hearing", FREED, "            wait?.();\n"],
    ["the hold over, a wait that was asked for is not given up", FREED, "            hearNoMore();\n"],
    ["a wait that is up after the hold is over takes the keyboard out all the same", OUT, "            if (at.on() !== frame) return;\n"],
    // ---- the keyboard is the page's again ----
    ["a keyboard the dock took out is not the page's when the hold is over", ITS, ""],
    ["a page the keyboard was meant for is not given it", MEANT, ""],
    ["every page is given the keyboard when its hold is over", MEANT, "    of.its = true;\n"],
    ["the keyboard is given to the frame from wherever the person took it", GIVES, GIVES.replace(" || (on !== undefined && on !== of.place)", "")],
    ["the keyboard is not given from the dock's place", GIVES, GIVES.replace("(on !== undefined && on !== of.place)", "on !== undefined")],
    ["the keyboard is not given from nothing", GIVES, GIVES.replace("(on !== undefined && on !== of.place)", "on !== of.place")],
    ["the keyboard is given to a frame that is inert for a reason of its own", GIVES, GIVES.replace(" || of.stays", "")],
    ["a hold that ends with nothing to be given gives the keyboard", GIVES, GIVES.replace("!over || ", "")],
    ["the keyboard is given to the frame's window only", TO_FRAME, ""],
    ["the keyboard is given to the frame's element only", TO_WINDOW, ""],
    // ---- held by more than one hold ----
    ["the first hold to end lets the frame go", LAST, "        --of.holds;\n"],
    ["a hold that is ended twice ends twice", ONCE, ""],
    ["a second hold knows nothing of the first", "    if (!held) {\n", "    if (held || !held) {\n"],
    ["the keyboard is given only from the place of the hold that ended last", GIVES, GIVES.replace("on !== of.place", "on !== place")],
];

const WRITES = "        ask.style.setProperty(BAR_ROOM, `${high}px`);\n";
const SAME = "        if (high === room) return;\n";
const DOWN = "        if (ask.hidden) return;\n";
const MARKS = "        ask.toggleAttribute(MOVED, true);\n";
const RULE = "            () => holdLeft(since, at.now(), holdMs),\n";
const ENDS = "                since = undefined;\n                ask.toggleAttribute(MOVED, false);\n";
/** From where the room is kept to where the window is asked whether it is up. */
const START = "    let room = 0;\n";
const TO_UP = `${START}    /** When the window was last moved while it was up (nothing: it is not held). */\n    let since: number | undefined;\n    at.answersOff(ask);\n    at.watch(bar, (high) => {\n        // (Wider or narrower and as high as it was: nothing moved.)\n${SAME}        room = high;\n${WRITES}${DOWN}`;

const ROOM_FAULTS = [
    // ---- the room ----
    ["the room is rounded to a whole pixel", WRITES, "        ask.style.setProperty(BAR_ROOM, `${Math.round(high)}px`);\n"],
    ["nothing is written when the bar is gone", SAME, `        if (!high) return;\n${SAME}`],
    ["a height that did not change is taken as a move", SAME, ""],
    ["a window that is not up is left no room", `${WRITES}${DOWN}`, `${DOWN}${WRITES}`],
    // ---- the hold ----
    ["a moved window is never marked", MARKS, ""],
    ["the hold is not for the time handed in", RULE, RULE.replace("holdMs", "1000")],
    ["the hold's end does not end it", ENDS, "                since = undefined;\n"],
    ["a wait that is up ends the hold, whatever the rule says then", RULE, "            ((looks) => () => (looks++ ? 0 : holdMs))(0),\n"],
    ["held only when the bar comes, not when it goes", DOWN, "        if (ask.hidden || !high) return;\n"],
    ["after a hold is over, the next move's hold never ends", ENDS, "                ask.toggleAttribute(MOVED, false);\n"],
    ["moved again, the hold is counted from the first move", "        since = at.now();\n", "        since ??= at.now();\n"],
    ["moved again, a second wait is begun beside the first", "        if (waited) return;\n", ""],
    ["a window that is not up is held", DOWN, ""],
    ["whether the window is up is read once, at the start", TO_UP, TO_UP.replace(START, `${START}    const down = ask.hidden;\n`).replace(DOWN, "        if (down) return;\n")],
    // ---- the window's own buttons ----
    ["the page is not asked to keep the window's own buttons off", "    at.answersOff(ask);\n", ""],
    ["the page is asked again at every move", MARKS, `${MARKS}        at.answersOff(ask);\n`],
];

plant(
    "hold",
    [
        { name: "hold", model: "hold.ts", tests: "hold.test.ts", faults: HOLD_FAULTS },
        { name: "bar-room", model: "bar-room.ts", tests: "bar-room.test.ts", faults: ROOM_FAULTS },
    ],
    process.argv[2],
);
