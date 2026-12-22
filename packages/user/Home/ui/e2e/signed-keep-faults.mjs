// HOME'S QUESTION BEFORE AN APP LOWERS HOW MUCH HISTORY THIS DEVICE KEEPS, WITH FAULTS PLANTED: which checks of the
// walk of the dummy-hooks page (signed-keep-mock.mjs) does each fault turn red, and is there a fault for every check?
// How it is run, and what it says: mock-faults.mjs. (The words and figures, the keeper of questions, the reader of the
// frame's messages and the dummy are held one assertion at a time by src/signed-keep.faults.mjs; here are the faults
// that a browser shows, and enough of those to hold every check of the walk.)
//
//   node e2e/signed-keep-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/** The question's view, its own style sheet, and its rules and words. */
const TSX = "src/signed-keep.tsx";
const CSS = "src/signed-keep.css";
const CORE = "src/signed-keep-core.ts";
/** The frame the sheet is drawn in: the one of Home's other question about the record. */
const FRAME = "src/signed.css";
/** The dummy-hooks page's own: what it hands the sheet, and what it notes. And the dummy that answers as the supervisor does. */
const MOCK = "src/launcher-mock.tsx";
const DUMMY = "src/hooks-dummy.ts";

const THROW = `queueMicrotask(() => {\n            throw new Error("planted");\n        });\n`;
const WAITS = "const waits = props.covered === true || (up !== undefined && props.turns !== undefined && !props.turns.mine(KEEP_SHEET, whichOf(up)));";
const DESCRIBED = `aria-describedby={refused ? "signed-keep-refused" : "signed-keep-changes signed-keep-today"}>`;
const DRAWN = `    if (!up || waits) return null;\n    const app = props.app(up.app);\n    return (\n        <section id="signed-ask" data-asks="keep"`;
const YES_PRESS = `                        <button id="signed-keep-yes" className="press" type="button" onClick={() => questions.answer("yes")}>
                            {KEEP_WORDS.yes}
                        </button>
`;
const NO_PRESS = `                        <button id="signed-keep-no" className="press quiet" type="button" onClick={() => questions.answer("no")}>
                            {KEEP_WORDS.no}
                        </button>
`;
const SHEET_GROUND = "padding: 16px 14px 0; background: var(--bar); color: var(--text);";
// ---- the keeper of questions (signed-keep-core.ts) ----
const HELD = "            if (entry.refused !== undefined || shown < SIGNED_HOLD_MS) return false;\n            if (press === \"no\") return no();";
const YES = "void hooks.signedKeepAnswer(asked, true, shown).catch(noAnswer).then(said);";
const NO_GOES = "                line = line.filter((one) => one !== entry);\n                drawn();\n                if (entry.refused === undefined || !GONE.includes(entry.refused)) void hooks.signedKeepAnswer(asked, false, shown).catch(() => undefined);\n                return true;";
const TOOK = "                if (word.ok) return void (entry.taken = true);\n                sending = false;\n                if (word.why !== \"too-soon\") entry.refused = word.why;";
const OVER = "line = line.filter((entry) => !(same(entry.shown, event) && entry.refused === undefined));";
const NEW_ONE = "        } else line = [...line, { shown: event }];\n        drawn();\n    };";
const FIRST_CHANGED = "        if (first?.shown !== view.up) {\n            sending = false;\n            if (first) hold();\n        }";
const DAYS = "(days === 0 ? NO_LIMIT : days === 1 ? \"1 day\" : `${countOf(days)} days`)";
const DAYS_LINE = `...(asked.keepDays !== was.keepDays ? [{ id: "days" as const, to: KEEP_WORDS.days(asked.keepDays), now: KEEP_WORDS.now(daysOf(was.keepDays)) }] : []),`;
const SPACE_LINE = `...(asked.quota !== was.quota ? [{ id: "space" as const, to: KEEP_WORDS.space(asked.quota), now: KEEP_WORDS.now(spaceOf(was.quota)) }] : []),`;
const NOTHING = "if (!shorter && !dates) return bytes ? `Today that would free ${sizeOf(bytes)}.` : KEEP_WORDS.nothing;";
// ---- the dummy (hooks-dummy.ts) ----
const AGAIN_OR_WRITE = "                if (more) afterAnswer(() => void putKeep(up.app, up.was, up.asked, more, true));\n                else {\n                    data.keep = { ...up.asked };";
// ---- the page (launcher-mock.tsx) ----

const FAULTS = [
    // ---- who asks ----
    { name: "the title bar keeps the name of the app that asked first", file: TSX, find: "const app = props.app(up.app);", put: "const app = props.app(((globalThis as { firstAsked?: string }).firstAsked ??= up.app));" },
    { name: "the title bar names the app by its account alone", file: TSX, find: `<b id="signed-ask-title">{app.name}</b>`, put: `<b id="signed-ask-title">{up.app}</b>` },
    { name: "the page hands the sheet the app's listing name, not the name Home gives it", file: MOCK, find: `under: under("keep"), app: (app) => ({ name: named(app), label: nameOf(app) })`, put: `under: under("keep"), app: (app) => ({ name: nameOf(app), label: nameOf(app) })` },
    { name: "the mark's letter is of the account", file: TSX, find: `name: app.label ?? up.app, about: ""`, put: `name: up.app, about: ""` },
    // ---- what the sheet says ----
    { name: "the question is another sentence", file: CORE, find: `asks: "Keep less history on this device?",`, put: `asks: "Keep less history?",` },
    { name: "in a line the present value stands first and the new one is in brackets", file: TSX, find: "<b>{change.to}</b> <span>({change.now})</span>", put: "<b>{change.now}</b> <span>({change.to})</span>" },
    { name: "the days are said though they stay", file: CORE, find: DAYS_LINE, put: DAYS_LINE.replace("asked.keepDays !== was.keepDays", "true") },
    { name: "the space is said though it stays", file: CORE, find: SPACE_LINE, put: SPACE_LINE.replace("asked.quota !== was.quota", "true") },
    { name: "no limit of days is said as 0 days", file: CORE, find: DAYS, put: "(days === 1 ? \"1 day\" : `${countOf(days)} days`)" },
    { name: "a count has no thousands apart", file: CORE, find: `export const countOf = (count: number): string => count.toLocaleString("en-US");`, put: "export const countOf = (count: number): string => String(count);" },
    { name: "a size has no place after the point", file: CORE, find: "(value >= 99.95 ? Math.round(value) : Math.round(value * 10) / 10)", put: "(Math.round(value))" },
    { name: "nothing to go is said as 0 transactions", file: CORE, find: NOTHING, put: "if (!shorter && !dates && bytes) return `Today that would free ${sizeOf(bytes)}.`;" },
    { name: "one transaction is said as 1 transactions", file: CORE, find: "(count === 1 ? \"1 transaction\" : `${countOf(count)} transactions`)", put: "(`${countOf(count)} transactions`)" },
    { name: "the question does not say the settings that hold", file: DUMMY, find: "return putKeep(app, { ...data.keep }, asked, removes, how.again === true);", put: "return putKeep(app, { keepDays: 0, quota: 0 }, asked, removes, how.again === true);" },
    // ---- its presses, and how it stands ----
    { name: "\"Not now\" is drawn as a primary press too", file: TSX, find: `<button id="signed-keep-no" className="press quiet"`, put: `<button id="signed-keep-no" className="press"` },
    { name: "\"Not now\" stands first", file: TSX, find: `${YES_PRESS}${NO_PRESS}`, put: `${NO_PRESS}${YES_PRESS}` },
    { name: "the list of what changes is wider than the sheet", file: CSS, find: "#signed-keep-changes { display: grid; gap: 4px;", put: "#signed-keep-changes { display: grid; width: 720px; gap: 4px;" },
    { name: "the sheet is told the height of its own root, which has none, not the stage's", file: TSX, find: "const tall = () => into.style.setProperty(\"--signed-stage-h\", `${stage?.clientHeight ?? 0}px`);", put: "const tall = () => into.style.setProperty(\"--signed-stage-h\", `${into.clientHeight}px`);" },
    { name: "the two answers scroll away with the words", file: FRAME, find: "#signed-ask .row { position: sticky; bottom: 0; display: flex;", put: "#signed-ask .row { position: static; display: flex;" },
    { name: "the two answers stand one under the other", file: FRAME, find: "#signed-ask .row { position: sticky; bottom: 0; display: flex; flex-wrap: wrap;", put: "#signed-ask .row { position: sticky; bottom: 0; display: flex; flex-direction: column;" },
    { name: "on a narrow window an answer is 30 points tall", file: FRAME, find: `body[data-width="narrow"] #signed-ask .row .press { flex: 1; }`, put: `body[data-width="narrow"] #signed-ask .row .press { flex: 1; min-height: 30px; padding: 4px 16px; }` },
    { name: "the sheet's dimmed ground ends above the stage's foot", file: FRAME, find: "height: var(--signed-stage-h, 100%);", put: "height: calc(var(--signed-stage-h, 100%) - 40px);" },
    { name: "the sheet hangs a little under the bar's lower edge", file: FRAME, find: "#signed-ask { --signed-w: 520px; position: absolute; top: 0;", put: "#signed-ask { --signed-w: 520px; position: absolute; top: 12px;" },
    // ---- a press, and where the page hears it (heard-press.mjs) ----
    { name: "the sheet's dimmed ground lets a press through to the icon under it", file: FRAME, find: "#signed-ask { --signed-w: 520px; position: absolute; top: 0;", put: "#signed-ask > * { pointer-events: auto; } #signed-ask { pointer-events: none; --signed-w: 520px; position: absolute; top: 0;" },
    { name: "\"Keep less\" moves away when the mouse comes over it", file: CSS, find: "#signed-keep-refused { padding-bottom: 6px; }", put: "#signed-keep-refused { padding-bottom: 6px; } #signed-keep-yes:hover { transform: translateX(-200vw); }" },
    { name: "the page does not count this sheet among its sheets", file: MOCK, find: `const SHEET_ROOTS = ["bg-root", "signed-root", "signed-keep-root"];`, put: `const SHEET_ROOTS = ["bg-root", "signed-root"];` },
    // ---- the device's scheme ----
    { name: "the present value is as loud as the new one", file: CSS, find: "#signed-keep-changes span { color: var(--dim); }", put: "#signed-keep-changes span { color: inherit; }" },
    { name: "the line that says the figures changed has the colour of its ground", file: CSS, find: "#signed-keep-again { padding-top: 8px; color: var(--warn); }", put: "#signed-keep-again { padding-top: 8px; color: var(--bar); }" },
    { name: "the sheet is dark whatever the device is set to", file: FRAME, find: SHEET_GROUND, put: "padding: 16px 14px 0; background: #151923; color: #e8eaf0;" },
    { name: "the sheet is light whatever the device is set to", file: FRAME, find: SHEET_GROUND, put: "padding: 16px 14px 0; background: #ffffff; color: #14171f;" },
    // ---- the moment in which the answers take no press ----
    { name: "a yes is taken the moment the question comes", file: CORE, find: HELD, put: HELD.replace("entry.refused !== undefined || shown < SIGNED_HOLD_MS", "entry.refused !== undefined") },
    { name: "a no is taken the moment the question comes", file: CORE, find: HELD, put: "            if (press === \"no\" && entry.refused === undefined) return no();\n            if (entry.refused !== undefined || shown < SIGNED_HOLD_MS) return false;" },
    { name: "the moment runs while the sheet waits its turn", file: TSX, find: `const say = () => questions.seen(!waits && document.visibilityState === "visible");`, put: `const say = () => questions.seen(document.visibilityState === "visible");` },
    { name: "new figures do not start the moment anew", file: CORE, find: FIRST_CHANGED, put: FIRST_CHANGED.replace("if (first) hold();", "if (first && !view.up) hold();") },
    { name: "the answers are not drawn anew for new figures", file: TSX, find: "<div className=\"row\" key={`${which} ${moment}`}>", put: `<div className="row" key="answers">` },
    // ---- the answers ----
    { name: "a yes is told as a no", file: CORE, find: YES, put: YES.replace("(asked, true, shown)", "(asked, false, shown)") },
    { name: "how long the question was in view is not told", file: CORE, find: YES, put: YES.replace("(asked, true, shown)", "(asked, true, 0)") },
    { name: "a no is told to nobody", file: CORE, find: NO_GOES, put: NO_GOES.replace("                if (entry.refused === undefined || !GONE.includes(entry.refused)) void hooks.signedKeepAnswer(asked, false, shown).catch(() => undefined);\n", "") },
    { name: "a no leaves the sheet up", file: CORE, find: NO_GOES, put: NO_GOES.replace("                line = line.filter((one) => one !== entry);\n", "") },
    { name: "closing is not taken before the moment", file: CORE, find: `if (press === "closed") return no();`, put: `if (press === "closed" && shown >= SIGNED_HOLD_MS) return no();` },
    { name: "a question that is over stays up", file: CORE, find: OVER, put: "" },
    { name: "the page's \"Ends\" does not end this question", file: MOCK, find: "            dummy.signedKeepOver(keepUp.ask);\n            return draw();", put: "            return draw();" },
    // ---- the question comes again ----
    { name: "where more would go the settings are written all the same", file: DUMMY, find: AGAIN_OR_WRITE, put: AGAIN_OR_WRITE.replace("if (more) afterAnswer", "if (more && !up) afterAnswer") },
    { name: "the question that is put again is not marked", file: DUMMY, find: AGAIN_OR_WRITE, put: AGAIN_OR_WRITE.replace("more, true)", "more, false)") },
    // ---- a yes that was not taken: the sheet has one press, and says nothing that would need another ----
    { name: "where no answer came the sheet says \"Try again\", which it has no press for", file: CORE, find: `, "no-answer": "No answer came. Close this, then choose again in the app." };`, put: " };" },
    { name: "a browser that keeps nothing is told to try again", file: CORE, find: `const WHY: Record<SignedWhy, string> = { ...SIGNED_WORDS.why, "not-asked"`, put: `const WHY: Record<SignedWhy, string> = { ...SIGNED_WORDS.why, unavailable: "It could not be kept. Try again.", "not-asked"` },
    { name: "the state where no answer comes is the browser that keeps nothing", file: MOCK, find: `rest === "-silent" ? "no-answer"`, put: `rest === "-silent" ? "unavailable"` },
    // ---- what is drawn: the title bar's shadow ----
    { name: "the title bar's shadow falls on the body under it", file: FRAME, find: "#signed-ask > header { clip-path: polygon(", put: "#signed-ask > header.no-such { clip-path: polygon(" },
    // ---- the sheet stays when the question comes again: only what it says changes ----
    { name: "the sheet goes as soon as the supervisor has taken the yes, and comes down anew", file: CORE, find: TOOK, put: TOOK.replace("if (word.ok) return void (entry.taken = true);", "if (word.ok) {\n                    sending = false;\n                    line = line.filter((one) => one !== entry);\n                    return drawn();\n                }") },
    { name: "the sheet is drawn anew for each number of the question", file: TSX, find: `<section id="signed-ask" data-asks="keep"`, put: `<section key={which} id="signed-ask" data-asks="keep"` },
    { name: "the question comes again at every yes", file: DUMMY, find: "                keepThen.delete(up.app);\n", put: "" },
    { name: "the page's hand cannot put the question as it comes again", file: DUMMY, find: "how.again === true);", put: "false);" },
    { name: "a question that comes again does not say so", file: TSX, find: "{up.again ? (", put: "{up.again && !up.ask ? (" },
    // ---- a yes that was not taken ----
    { name: "a refused yes leaves the question as it was", file: CORE, find: TOOK, put: TOOK.replace("if (word.why !== \"too-soon\") entry.refused = word.why;", "void 0;") },
    { name: "a yes not taken is said as a failure with no word on the history", file: CORE, find: `notKept: "Your history is kept as it was.",`, put: `notKept: "That did not work.",` },
    { name: "that a yes was not taken is not read out", file: TSX, find: `<p id="signed-keep-refused" role="alert">`, put: `<p id="signed-keep-refused">` },
    { name: "\"Close\" is drawn quiet", file: TSX, find: `<button id="signed-keep-done" className="press"`, put: `<button id="signed-keep-done" className="press quiet"` },
    { name: "\"Close\" is drawn dim for a moment, as an answer is", file: TSX, find: `<div className="row done">`, put: `<div className="row">` },
    { name: "the sentence that a yes was not taken is kept on one line", file: CSS, find: "#signed-keep-refused { padding-bottom: 6px; }", put: "#signed-keep-refused { padding-bottom: 6px; white-space: nowrap; }" },
    { name: "the keyboard is nowhere once the sheet says the yes was not taken", file: TSX, find: "    }, [which, refused]);", put: "    }, [which]);", unseen: { webkit: "a press with the mouse does not take the keyboard to a button there: it is still on the title bar" } },
    { name: "closing the sheet that says a yes was refused tells the supervisor nothing", file: CORE, find: NO_GOES, put: NO_GOES.replace("entry.refused === undefined || !GONE.includes(entry.refused)", "entry.refused === undefined") },
    // ---- the keyboard, and what is under the sheet ----
    { name: "the keyboard is not taken to the sheet", file: TSX, find: "        if (which) head.current?.focus({ preventScroll: true });", put: "        void which;" },
    { name: "the keyboard is not given back when the sheet goes", file: TSX, find: `            if (were?.isConnected && (!has || has === document.body || !has.isConnected || has.closest("#signed-ask"))) were.focus({ preventScroll: true });\n`, put: "            void [were, has];\n" },
    { name: "what is under the sheet is not told to stand back", file: TSX, find: "        under.current(true);\n", put: "" },
    { name: "a press on the dimmed ground closes the sheet", file: TSX, find: DESCRIBED, put: `${DESCRIBED.slice(0, -1)} onClick={(event) => event.target === event.currentTarget && questions.answer("closed")}>` },
    { name: "the sheet listens for a key called Esc", file: TSX, find: `if (event.key !== "Escape") return;`, put: `if (event.key !== "Esc") return;` },
    { name: "an error is thrown when the sheet comes up, after it is drawn", file: TSX, find: "        under.current(true);\n", put: `        under.current(true);\n        ${THROW}` },
    // ---- one sheet at a time, one question at a time ----
    { name: "the sheet does not wait its turn", file: TSX, find: WAITS, put: "const waits = props.covered === true;" },
    { name: "the sheet that waits its turn is drawn all the same, marked hidden", file: TSX, find: DRAWN, put: DRAWN.replace("if (!up || waits) return null;", "if (!up) return null;").replace(`<section id="signed-ask"`, `<section hidden={waits} id="signed-ask"`) },
    { name: "this sheet's questions are given no place among the dock's sheets", file: TSX, find: "const questions = keepQuestions(turns ? { signedKeepAnswer: hooks.signedKeepAnswer, signedKeepAsks: turns.hearing(KEEP_SHEET, hooks.signedKeepAsks) } : hooks, () => performance.now());", put: "const questions = keepQuestions(hooks, () => performance.now());" },
    { name: "the dock's other sheets are not told which question this sheet has up", file: TSX, find: "const unfollow = turns?.follow(KEEP_SHEET, questions);", put: "const unfollow = undefined as (() => void) | undefined;" },
    { name: "a second app's question takes the first one's place", file: CORE, find: NEW_ONE, put: NEW_ONE.replace("line = [...line, { shown: event }];", "line = [{ shown: event }, ...line];") },
];

await faultRun({ faults: FAULTS, walk: "signed-keep-mock.mjs", me: "signed-keep-faults.mjs", scratchName: "signed-keep-view-faults" });
