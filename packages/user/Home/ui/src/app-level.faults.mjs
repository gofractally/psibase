// Plants faults, one at a time, in how the dock tells every app it carries how its window runs, and in the one call
// that opens "Improve your experience" over the app in front (app-level.ts), and says which tests each turns red.
// How it is run, and what it says: unit-faults.mjs. (The app's side of both is common-lib's:
// packages/user/CommonApi/common/packages/common-lib/test/dock-level.faults.mjs.)
//
//   node src/app-level.faults.mjs [level] [a word of a fault's name]      (from packages/user/Home/ui; Node 22, offline)
import { unitFaultRun } from "./unit-faults.mjs";

const FILE = "src/app-level.ts";

const GREETED = "greeted: (id: Id, level: Level) => void told.set(id, level),";
const EACH = "            for (const [id, had] of [...told]) {\n";
const GONE = "                if (!here.has(id)) told.delete(id);\n                else if (had !== level) {\n";
const TELLS = "                    told.set(id, level);\n                    out.push(id);\n";
const OUT = "            return out;\n";
const MS = "export const PRESS_MS = 5000;";
const STEP = `    !now.inFront ? "not-in-front" : !now.pressed || !(now.sinceOwn >= PRESS_MS) ? "no-press" : !now.offered ? "not-offered" : "open";`;
const NUMBER = `            if (typeof id !== "number" || !Number.isSafeInteger(id)) return;\n`;
const REFUSED = `            if (step !== "open") return deps.tell(app, { type: "improved", id, shown: false, why: step });\n`;
const BUSY = `            if (waits || !deps.open()) return deps.tell(app, { type: "improved", id, shown: false, why: "busy" });\n`;
const WAITS = "            waits = { app, id };\n";
const CLOSED = "            waits = undefined;\n            if (!asked) return undefined;\n";
const ANSWER = `            deps.tell(asked.app, { type: "improved", id: asked.id, shown: true });\n`;
const WHO = "            return asked.app;\n";

const FAULTS = [
    // ---- the level, told to every page ----
    ["a page that said hello is not noted", FILE, GREETED, "greeted: (_id: Id, _level: Level) => undefined,"],
    ["a page that said hello is noted with no level", FILE, GREETED, "greeted: (id: Id, _level: Level) => void told.set(id, undefined as never),"],
    ["a page that has not said hello is told of a change", FILE, EACH, "            for (const id of here) if (!told.has(id)) told.set(id, undefined as never);\n            for (const [id, had] of [...told]) {\n"],
    ["a page that is gone is told", FILE, GONE, "                if (had !== level) {\n"],
    ["a page that is gone is not forgotten", FILE, GONE, "                if (!here.has(id)) continue;\n                else if (had !== level) {\n"],
    ["a page is told the level it has", FILE, GONE, "                if (!here.has(id)) told.delete(id);\n                else if (had === level) {\n"],
    ["every page is told at every look, changed or not", FILE, GONE, "                if (!here.has(id)) told.delete(id);\n                else {\n"],
    ["a page told of a change is told it again at the next look", FILE, TELLS, "                    out.push(id);\n"],
    ["a change is noted and nobody is told", FILE, TELLS, "                    told.set(id, level);\n"],
    ["the pages are told last greeted first", FILE, OUT, "            return out.reverse();\n"],
    ["only the first page is told", FILE, OUT, "            return out.slice(0, 1);\n"],
    // ---- when the sheet is opened for an app ----
    ["an app that is not in front opens the sheet", FILE, STEP, STEP.replace(`!now.inFront ? "not-in-front" : `, "")],
    ["the sheet is opened where nobody pressed", FILE, STEP, STEP.replace("!now.pressed || ", "")],
    ["a press in the dock's own page counts as a press in the app", FILE, STEP, STEP.replace("!now.pressed || !(now.sinceOwn >= PRESS_MS)", "!now.pressed")],
    ["the time since the dock's own press is all that is asked: no press at all will do", FILE, STEP, STEP.replace("!now.pressed || !(now.sinceOwn >= PRESS_MS)", "!(now.sinceOwn >= PRESS_MS)")],
    ["a call is refused at the very end of the time a browser says a press lasts", FILE, STEP, STEP.replace("now.sinceOwn >= PRESS_MS", "now.sinceOwn > PRESS_MS")],
    ["the time a browser says a press lasts is taken for a second", FILE, MS, "export const PRESS_MS = 1000;"],
    ["the sheet is opened for no call at all", FILE, STEP, STEP.replace(`: "open";`, `: "not-offered";`)],
    ["the sheet is opened where the dock does not offer it", FILE, STEP, STEP.replace(`!now.offered ? "not-offered" : `, "")],
    ["the reason said is the press before who is in front", FILE, STEP, `    !now.pressed || !(now.sinceOwn >= PRESS_MS) ? "no-press" : !now.inFront ? "not-in-front" : !now.offered ? "not-offered" : "open";`],
    ["the reason said is the offer before the press", FILE, STEP, `    !now.inFront ? "not-in-front" : !now.offered ? "not-offered" : !now.pressed || !(now.sinceOwn >= PRESS_MS) ? "no-press" : "open";`],
    ["no press is said as: the dock does not offer it", FILE, STEP, STEP.replace(`? "no-press"`, `? "not-offered"`)],
    // ---- a call, and its answer ----
    ["a call with no number of its own is answered", FILE, NUMBER, ""],
    ["a call whose number is no whole number is taken", FILE, NUMBER, `            if (typeof id !== "number") return;\n`],
    ["a call that is not taken is not answered", FILE, REFUSED, `            if (step !== "open") return;\n`],
    ["a call that is not taken is answered as if the sheet had been shown", FILE, REFUSED, `            if (step !== "open") return deps.tell(app, { type: "improved", id, shown: true } as Improved);\n`],
    ["a call that is not taken opens the sheet all the same", FILE, REFUSED, `            if (step !== "open") return void (deps.open(), deps.tell(app, { type: "improved", id, shown: false, why: step }));\n`],
    ["a call that is not taken is answered with another call's number", FILE, REFUSED, REFUSED.replace("id, shown: false, why: step", "id: id + 1, shown: false, why: step")],
    ["a call that is not taken is answered without the reason", FILE, REFUSED, REFUSED.replace("why: step", `why: "busy"`)],
    ["a call that is not taken is answered to nobody in particular", FILE, REFUSED, REFUSED.replace("deps.tell(app, ", "deps.tell(undefined as never, ")],
    ["the sheet is not opened for a call that is taken", FILE, BUSY, BUSY.replace("waits || !deps.open()", "waits")],
    ["where the sheet may not be up, the app waits for a close that is not its own", FILE, BUSY, BUSY.replace("waits || !deps.open()", "waits || (deps.open(), false)")],
    ["a second call while the sheet is open takes the first one's place", FILE, BUSY, BUSY.replace("waits || !deps.open()", "(waits ? false : !deps.open())")],
    ["busy is said as: nobody pressed", FILE, BUSY, BUSY.replace(`why: "busy"`, `why: "no-press"`)],
    ["a call that opens the sheet is answered at once, before the person has closed it", FILE, WAITS, `            waits = { app, id };\n            deps.tell(app, { type: "improved", id, shown: true });\n`],
    ["who asked for the sheet is not kept", FILE, WAITS, ""],
    ["the close answers nobody", FILE, ANSWER, ""],
    ["the close says that the sheet was not shown", FILE, ANSWER, ANSWER.replace("shown: true", `shown: false, why: "busy"`)],
    ["the close answers with another call's number", FILE, ANSWER, ANSWER.replace("id: asked.id", "id: asked.id + 1")],
    ["every close answers the app that asked first", FILE, CLOSED, "            if (!asked) return undefined;\n"],
    ["the close does not say who the keyboard goes back to", FILE, WHO, "            return undefined;\n"],
];

unitFaultRun({ sets: [{ name: "level", tests: ["src/app-level.test.ts"], faults: FAULTS }], scratchName: "app-level-faults" });
