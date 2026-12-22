// Plants faults, one at a time, in Home's side of HOW MUCH HISTORY THIS DEVICE KEEPS, and says which tests each turns
// red: the words and figures and the keeper of questions (signed-keep-core.ts), the sheet as drawn (signed-keep.tsx),
// what is read of the frame's messages (signed-wire.ts), and the dummy that stands in for the supervisor
// (hooks-dummy.ts). How it is run, and what it says: unit-faults.mjs.
//
//   node src/signed-keep.faults.mjs [a part's name] [a word of a fault's name]      (from packages/user/Home/ui; Node 22, offline)
import { unitFaultRun } from "./unit-faults.mjs";

const CORE = "src/signed-keep-core.ts";
const TSX = "src/signed-keep.tsx";
const WIRE = "src/signed-wire.ts";
const DUMMY = "src/hooks-dummy.ts";

// ---- signed-keep-core.ts: the figures ----
const BYTES = "if (bytes < 1024) return bytes === 1 ? \"1 byte\" : `${countOf(bytes)} bytes`;";
const ROUNDED = "(value >= 99.95 ? Math.round(value) : Math.round(value * 10) / 10)";
const UNIT_UP = "while (rounded(value) >= 1024 && unit < UNITS.length - 1) {";
const DAYS = "(days === 0 ? NO_LIMIT : days === 1 ? \"1 day\" : `${countOf(days)} days`)";
const DAYS_LINE = `...(asked.keepDays !== was.keepDays ? [{ id: "days" as const, to: KEEP_WORDS.days(asked.keepDays), now: KEEP_WORDS.now(daysOf(was.keepDays)) }] : []),`;
const SPACE_LINE = `...(asked.quota !== was.quota ? [{ id: "space" as const, to: KEEP_WORDS.space(asked.quota), now: KEEP_WORDS.now(spaceOf(was.quota)) }] : []),`;
const FREES = "const frees = bytes ? ` That frees ${sizeOf(bytes)}.` : \"\";";
const NOTHING = "if (!shorter && !dates) return bytes ? `Today that would free ${sizeOf(bytes)}.` : KEEP_WORDS.nothing;";
const ONE_PART = "return shorter ? `Today ${transactions(shorter)} would be kept in a shorter form.${frees}` : `Today ${transactions(dates)} would be kept only as ${theirDate(dates)}.${frees}`;";
const WHY = `const WHY: Record<SignedWhy, string> = { ...SIGNED_WORDS.why, "not-asked": "This question is no longer open.", "no-answer": "No answer came. Close this, then choose again in the app." };`;
// ---- signed-keep-core.ts: the keeper ----
const OVER = "line = line.filter((entry) => !(same(entry.shown, event) && entry.refused === undefined));";
const HAD = "const had = line.find((entry) => entry.shown.app === event.app && entry.shown.account === event.account && entry.refused === undefined);";
const NEW_ONE = "        } else line = [...line, { shown: event }];\n        drawn();\n    };";
const FIRST_CHANGED = "        if (first?.shown !== view.up) {\n            sending = false;\n            if (first) hold();\n        }";
const SEEN = "            if (visible === inView) return;\n            inView = visible;\n            if (!visible || !line[0]) return;\n            hold();\n            drawn();";
const SHOWN = "const shown = inView ? Math.round(now() - since) : 0;";
const NO_GOES = "                line = line.filter((one) => one !== entry);\n                drawn();\n                if (entry.refused === undefined || !GONE.includes(entry.refused)) void hooks.signedKeepAnswer(asked, false, shown).catch(() => undefined);\n                return true;";
const HELD = "            if (entry.refused !== undefined || shown < SIGNED_HOLD_MS) return false;\n            if (press === \"no\") return no();";
const STALE = "if (line[0] !== entry || entry.shown !== asked) return;";
const TOOK = "                if (word.ok) return void (entry.taken = true);\n                sending = false;\n                if (word.why !== \"too-soon\") entry.refused = word.why;";
/** The sheet whose yes was taken: only closing it is taken, and that tells the supervisor nothing. */
const TAKEN_CLOSED = "            if (entry.taken) {\n                if (press !== \"closed\") return false;\n                line = line.filter((one) => one !== entry);\n                drawn();\n                return true;\n            }";
const YES = "void hooks.signedKeepAnswer(asked, true, shown).catch(noAnswer).then(said);";

const CORE_FAULTS = [
    ["one byte is said as 1 bytes", CORE, BYTES, "if (bytes < 1024) return `${countOf(bytes)} bytes`;"],
    ["a size under 1,024 bytes is said in KB", CORE, BYTES, BYTES.replace("bytes < 1024", "bytes < 1")],
    ["a count has no thousands apart", CORE, `export const countOf = (count: number): string => count.toLocaleString("en-US");`, "export const countOf = (count: number): string => String(count);"],
    ["a size has no place after the point", CORE, ROUNDED, "(Math.round(value))"],
    ["a size of a hundred or more keeps a place after the point", CORE, ROUNDED, "(Math.round(value * 10) / 10)"],
    ["bytes are counted in thousands", CORE, "let value = bytes / 1024;", "let value = bytes / 1000;"],
    ["a whole size is written with a 0 after the point", CORE, "{ maximumFractionDigits: 1 }", "{ minimumFractionDigits: 1, maximumFractionDigits: 1 }"],
    ["1,024 of a unit is not said as one of the next", CORE, UNIT_UP, UNIT_UP.replace("rounded(value) >= 1024", "value >= 1024")],
    ["a size beyond the largest unit loses its unit", CORE, UNIT_UP, "while (rounded(value) >= 1024) {"],
    ["no limit of days is said as 0 days", CORE, DAYS, "(days === 1 ? \"1 day\" : `${countOf(days)} days`)"],
    ["one day is said as 1 days", CORE, DAYS, "(days === 0 ? NO_LIMIT : `${countOf(days)} days`)"],
    ["no limit of space is said as 0 bytes", CORE, "(bytes === 0 ? NO_LIMIT : sizeOf(bytes))", "(sizeOf(bytes))"],
    ["a space is said in whole megabytes only", CORE, "(bytes === 0 ? NO_LIMIT : sizeOf(bytes))", "(bytes === 0 ? NO_LIMIT : `${countOf(Math.floor(bytes / 2 ** 20))} megabytes`)"],
    // ---- what changes ----
    ["the present value stands first in a line", CORE, "`${change.to} (${change.now})`", "`${change.now} (${change.to})`"],
    ["the days are said though they stay", CORE, DAYS_LINE, DAYS_LINE.replace("asked.keepDays !== was.keepDays", "true")],
    ["the space is said though it stays", CORE, SPACE_LINE, SPACE_LINE.replace("asked.quota !== was.quota", "true")],
    ["the space is said before the days", CORE, `${SPACE_LINE}\n];`, `${SPACE_LINE}\n].reverse();`],
    ["a limit of days that is taken away is said as kept for no limit", CORE, "(asked === 0 ? \"No time limit\" : `Keep for ${daysOf(asked)}`)", "(`Keep for ${daysOf(asked)}`)"],
    ["a limit of space that is taken away is said as at most no limit", CORE, "(asked === 0 ? \"No space limit\" : `Use at most ${spaceOf(asked)}`)", "(`Use at most ${spaceOf(asked)}`)"],
    ["the present days are those asked for", CORE, "now: KEEP_WORDS.now(daysOf(was.keepDays))", "now: KEEP_WORDS.now(daysOf(asked.keepDays))"],
    ["the present space is that asked for", CORE, "now: KEEP_WORDS.now(spaceOf(was.quota))", "now: KEEP_WORDS.now(spaceOf(asked.quota))"],
    ["the present value is not said to be the present one", CORE, "now: (was: string) => `now: ${was}`,", "now: (was: string) => was,"],
    ["the line of the space is named for the days", CORE, `[{ id: "space" as const,`, `[{ id: "days" as const,`],
    // ---- what would go today ----
    ["what is left of a removed transaction is said to name its app", CORE, "const theirDate = (count: number) => `the date ${count === 1 ? \"it was\" : \"they were\"} sent`;", "const theirDate = (_count: number) => \"a line saying when and which app\";"],
    ["one transaction is said as 1 transactions", CORE, "(count === 1 ? \"1 transaction\" : `${countOf(count)} transactions`)", "(`${countOf(count)} transactions`)"],
    ["of one transaction, the date they were sent", CORE, "count === 1 ? \"it was\" : \"they were\"", "\"they were\""],
    ["what is freed is not said", CORE, FREES, "const frees = \"\";"],
    ["freed space is said where none is freed", CORE, FREES, "const frees = ` That frees ${sizeOf(bytes)}.`;"],
    ["nothing to go is said as 0 transactions", CORE, NOTHING, "if (!shorter && !dates && bytes) return `Today that would free ${sizeOf(bytes)}.`;"],
    ["space freed with no transaction counted is said as nothing", CORE, NOTHING, "if (!shorter && !dates) return KEEP_WORDS.nothing;"],
    ["that nothing would go is said in other words", CORE, `nothing: "Nothing would be removed today.",`, `nothing: "No change today.",`],
    ["where only one kind goes, the other kind's sentence is said", CORE, ONE_PART, ONE_PART.replace("return shorter ?", "return dates ?")],
    ["where both kinds go, the second count is the first", CORE, "and ${countOf(dates)} only as", "and ${countOf(shorter)} only as"],
    ["where both kinds go, only the first is said", CORE, "if (shorter && dates) return", "if (shorter && dates && false) return"],
    // ---- the fixed words ----
    ["the question is another sentence", CORE, `asks: "Keep less history on this device?",`, `asks: "Keep less history?",`],
    ["the yes is called Allow", CORE, `yes: "Keep less",`, `yes: "Allow",`],
    ["the no is called by another question's yes", CORE, `no: SIGNED_WORDS["not-now"],`, "no: SIGNED_WORDS.allow,"],
    ["the close is called Dismiss", CORE, "close: SIGNED_WORDS.close,", `close: "Dismiss",`],
    ["asked again, the line says something was removed", CORE, `again: "The figures changed. Nothing has been removed.",`, `again: "The figures changed.",`],
    ["a yes not taken is said as a failure with no word on the history", CORE, `notKept: "Your history is kept as it was.",`, `notKept: "That did not work.",`],
    ["a question that is open no longer is said in the other question's words", CORE, WHY, WHY.replace(` "not-asked": "This question is no longer open.",`, "")],
    ["where no answer came the sheet says \"Try again\", which it has no press for", CORE, WHY, WHY.replace(`, "no-answer": "No answer came. Close this, then choose again in the app."`, "")],
    ["a browser that keeps nothing is said in words of this file's own", CORE, WHY, WHY.replace("{ ...SIGNED_WORDS.why,", `{ ...SIGNED_WORDS.why, unavailable: "It could not be kept.",`)],
    // ---- the keeper ----
    ["a question that comes is kept and the view is not told", CORE, NEW_ONE, "        } else line = [...line, { shown: event }];\n    };"],
    ["a yes is taken the moment the question comes", CORE, HELD, HELD.replace("entry.refused !== undefined || shown < SIGNED_HOLD_MS", "entry.refused !== undefined")],
    ["a no is taken the moment the question comes", CORE, HELD, "            if (press === \"no\" && entry.refused === undefined) return no();\n            if (entry.refused !== undefined || shown < SIGNED_HOLD_MS) return false;"],
    ["the moment is one millisecond longer than the supervisor's", CORE, HELD, HELD.replace("shown < SIGNED_HOLD_MS", "shown <= SIGNED_HOLD_MS")],
    ["how long the question was in view is not told", CORE, YES, YES.replace("(asked, true, shown)", "(asked, true, 0)")],
    ["a yes is told as a no", CORE, YES, YES.replace("(asked, true, shown)", "(asked, false, shown)")],
    ["the time in view is told with its fraction", CORE, SHOWN, "const shown = inView ? now() - since : 0;"],
    ["a press out of view is taken", CORE, SHOWN, "const shown = Math.round(now() - since);"],
    ["the sheet goes before the supervisor has answered the yes", CORE, "            sending = true;\n", "            sending = true;\n            line = line.filter((one) => one !== entry);\n            drawn();\n"],
    ["while a yes is on its way another press is taken", CORE, "            if (sending) return false;\n", ""],
    // ---- a yes the supervisor took: the sheet stays until its next word ----
    ["the sheet goes as soon as the supervisor has taken the yes", CORE, TOOK, TOOK.replace("if (word.ok) return void (entry.taken = true);", "if (word.ok) {\n                    sending = false;\n                    line = line.filter((one) => one !== entry);\n                    return drawn();\n                }")],
    ["a question whose yes was taken takes another yes", CORE, TOOK, TOOK.replace("if (word.ok) return void (entry.taken = true);", "if (word.ok) return void (sending = false);")],
    ["a question whose yes was taken takes a no", CORE, TAKEN_CLOSED, TAKEN_CLOSED.replace(`if (press !== \"closed\") return false;`, `if (press === \"yes\") return false;`)],
    ["the supervisor's word that it is over leaves a sheet up whose yes was taken", CORE, OVER, OVER.replace("entry.refused === undefined", "entry.refused === undefined && !entry.taken")],
    ["the question that comes once more after a yes cannot be answered", CORE, "            delete had.taken;\n", ""],
    ["a sheet whose yes was taken cannot be closed", CORE, TAKEN_CLOSED, "            if (entry.taken) return false;"],
    ["closing a sheet whose yes was taken tells the supervisor no", CORE, TAKEN_CLOSED, TAKEN_CLOSED.replace("                line = line.filter((one) => one !== entry);", "                void hooks.signedKeepAnswer(entry.shown, false, 0).catch(() => undefined);\n                line = line.filter((one) => one !== entry);")],
    ["a no leaves the sheet up", CORE, NO_GOES, NO_GOES.replace("                line = line.filter((one) => one !== entry);\n", "")],
    ["a no is told to nobody", CORE, NO_GOES, NO_GOES.replace("                if (entry.refused === undefined || !GONE.includes(entry.refused)) void hooks.signedKeepAnswer(asked, false, shown).catch(() => undefined);\n", "")],
    ["closing is not taken before the moment", CORE, `if (press === "closed") return no();`, `if (press === "closed" && shown >= SIGNED_HOLD_MS) return no();`],
    ["a no that is refused or unanswered puts the sheet back", CORE, NO_GOES, NO_GOES.replace(".catch(() => undefined);", ".then((word) => word.ok || ((entry.refused = word.why), (line = [entry, ...line]), drawn()), () => ((entry.refused = \"no-answer\"), (line = [entry, ...line]), drawn()));")],
    ["refused as too soon, the sheet says a refusal", CORE, TOOK, TOOK.replace("if (word.why !== \"too-soon\") entry.refused = word.why;", "entry.refused = word.why;")],
    ["a refused yes leaves the question as it was", CORE, TOOK, TOOK.replace("if (word.why !== \"too-soon\") entry.refused = word.why;", "void 0;")],
    ["the sheet that says a yes was refused takes a yes again", CORE, HELD, HELD.replace("entry.refused !== undefined || shown < SIGNED_HOLD_MS", "shown < SIGNED_HOLD_MS")],
    ["closing the sheet that says a yes was refused tells the supervisor nothing", CORE, NO_GOES, NO_GOES.replace("entry.refused === undefined || !GONE.includes(entry.refused)", "entry.refused === undefined")],
    ["closing tells the supervisor no where it said the question is not asked", CORE, `const GONE: readonly SignedWhy[] = ["not-asked", "not-a-page"];`, `const GONE: readonly SignedWhy[] = ["not-a-page"];`],
    ["closing tells the supervisor no where the page is gone", CORE, `const GONE: readonly SignedWhy[] = ["not-asked", "not-a-page"];`, `const GONE: readonly SignedWhy[] = ["not-asked"];`],
    ["no word on a yes leaves the sheet as it was, with its yes on its way for ever", CORE, YES, YES.replace(".catch(noAnswer).then(said)", ".then(said, () => undefined)")],
    ["a question that is over stays up", CORE, OVER, ""],
    ["any question's end takes down the one that is up", CORE, OVER, "line = line.slice(1);"],
    ["a question is known by its number alone, whichever frame put it", CORE, "a.session === b.session && a.ask === b.ask", "a.ask === b.ask"],
    ["over takes down the sheet that says a yes was refused", CORE, OVER, "line = line.filter((entry) => !same(entry.shown, event));"],
    ["the answer to a question that is up no longer frees the press of the one that is", CORE, STALE, "if (entry.shown !== asked) return;"],
    ["a second app's question takes the first one's place", CORE, NEW_ONE, NEW_ONE.replace("line = [...line, { shown: event }];", "line = [{ shown: event }, ...line];")],
    ["the next question's moment is not started when it comes up", CORE, FIRST_CHANGED, FIRST_CHANGED.replace("if (first) hold();", "if (first && !view.up) hold();")],
    ["a yes on its way to the question before holds the new one's press", CORE, FIRST_CHANGED, FIRST_CHANGED.replace("            sending = false;\n", "")],
    ["the same app's question about another account's settings takes this one's place", CORE, HAD, HAD.replace(" && entry.shown.account === event.account", "")],
    ["a question that comes again stands in the line a second time", CORE, "        if (had) {\n            had.shown = event;", "        if (had && false) {\n            had.shown = event;"],
    ["a question that comes again is shown with the figures of before", CORE, "            had.shown = event;\n", "            void event;\n"],
    ["a question that comes again keeps the moment of the one before", CORE, "            had.shown = event;\n", "            had.shown = event;\n            if (had === line[0]) view = { ...view, up: event };\n"],
    ["a question that comes again has the supervisor told no to the one before", CORE, "            had.shown = event;\n", "            void hooks.signedKeepAnswer(had.shown, false, 0).catch(() => undefined);\n            had.shown = event;\n"],
    ["the answer to the question before takes the new one down", CORE, STALE, "if (line[0] !== entry) return;"],
    ["a question for an app whose refusal is shown takes the refusal's place", CORE, HAD, HAD.replace(" && entry.refused === undefined", "")],
    ["back in view, the moment goes on from before", CORE, SEEN, SEEN.replace("            hold();\n", "")],
    ["said to be in view while it is, the moment starts anew", CORE, SEEN, SEEN.replace("            if (visible === inView) return;\n", "")],
    ["stopped, the questions are still heard", CORE, "start: () => hooks.signedKeepAsks(heard),", "start: () => (hooks.signedKeepAsks(heard), () => undefined),"],
];

// ---- signed-keep.tsx ----
const FIGURES = `                    <ul id="signed-keep-changes">
                        {changesOf(up.was, up.asked).map((change) => (
                            <li key={change.id} data-setting={change.id}>
                                <b>{change.to}</b> <span>({change.now})</span>
                            </li>
                        ))}
                    </ul>
                    <p id="signed-keep-today">{todayOf(up.removes)}</p>
`;
const TODAY = `                    <p id="signed-keep-today">{todayOf(up.removes)}</p>\n`;
const YES_PRESS = `                        <button id="signed-keep-yes" className="press" type="button" onClick={() => questions.answer("yes")}>
                            {KEEP_WORDS.yes}
                        </button>
`;
const NO_PRESS = `                        <button id="signed-keep-no" className="press quiet" type="button" onClick={() => questions.answer("no")}>
                            {KEEP_WORDS.no}
                        </button>
`;
const WAITS = "const waits = props.covered === true || (up !== undefined && props.turns !== undefined && !props.turns.mine(KEEP_SHEET, whichOf(up)));";
const REFUSED_SAYS = "{KEEP_WORDS.notKept} {KEEP_WORDS.why[refused]}";
const VIEW_FAULTS = [
    ["with nobody asking an empty sheet is drawn", TSX, "    if (!up || waits) return null;", `    if (waits) return null;\n    if (!up) return <section id="signed-ask" />;`],
    ["the sheet is not in the frame of Home's question about the record", TSX, `<section id="signed-ask" data-asks="keep" role="dialog"`, `<section id="signed-keep" data-asks="keep" role="dialog"`],
    ["the sheet does not say which question it is", TSX, `<section id="signed-ask" data-asks="keep" role="dialog"`, `<section id="signed-ask" role="dialog"`],
    ["the title bar names the app by its account alone", TSX, `<b id="signed-ask-title">{app.name}</b>`, `<b id="signed-ask-title">{up.app}</b>`],
    ["the mark's letter is of the account", TSX, `name: app.label ?? up.app, about: ""`, `name: up.app, about: ""`],
    ["the title bar has no mark", TSX, `                <Mark app={{ app: up.app, name: app.label ?? up.app, about: "", icon: app.icon }} />\n`, ""],
    ["the body does not ask the question", TSX, `                    <h2 id="signed-keep-asks">{KEEP_WORDS.asks}</h2>\n`, ""],
    ["the sheet is not named by the question", TSX, `aria-labelledby="signed-ask-title signed-keep-asks"`, `aria-labelledby="signed-ask-title"`],
    ["the sheet is not described by what changes", TSX, `"signed-keep-changes signed-keep-today"`, `"signed-keep-today"`],
    ["in a line the present value stands out and the new one is in brackets", TSX, "<b>{change.to}</b> <span>({change.now})</span>", "<b>{change.now}</b> <span>({change.to})</span>"],
    ["the present value has no brackets", TSX, "<span>({change.now})</span>", "<span>{change.now}</span>"],
    ["a line is not named for its setting", TSX, "<li key={change.id} data-setting={change.id}>", "<li key={change.id}>"],
    ["the sheet has a line for a setting whatever it was", TSX, "{changesOf(up.was, up.asked).map((change) => (", "{changesOf({ keepDays: -1, quota: -1 }, up.asked).map((change) => ("],
    ["what would go today is not said", TSX, TODAY, ""],
    ["what would go today is said before what changes", TSX, FIGURES, `${TODAY}${FIGURES.replace(TODAY, "")}`],
    ["every question says that the figures changed", TSX, "{up.again ? (", "{up.again || up.ask ? ("],
    ["a question that comes again does not say so", TSX, "{up.again ? (", "{up.again && !up.ask ? ("],
    ["that the figures changed is not read out", TSX, `<p id="signed-keep-again" role="status">`, `<p id="signed-keep-again">`],
    ["\"Not now\" is drawn as a primary press too", TSX, `<button id="signed-keep-no" className="press quiet"`, `<button id="signed-keep-no" className="press"`],
    ["\"Keep less\" is drawn quiet", TSX, `<button id="signed-keep-yes" className="press"`, `<button id="signed-keep-yes" className="press quiet"`],
    ["\"Not now\" stands first", TSX, `${YES_PRESS}${NO_PRESS}`, `${NO_PRESS}${YES_PRESS}`],
    ["the × has no name", TSX, `<button id="signed-ask-x" className="ask-x" type="button" aria-label={KEEP_WORDS.close}`, `<button id="signed-ask-x" className="ask-x" type="button" aria-label=""`],
    ["the sheet is drawn over what stands over the stage", TSX, WAITS, WAITS.replace("props.covered === true || (", "(")],
    ["the sheet does not wait its turn", TSX, WAITS, "const waits = props.covered === true;"],
    ["the sheet has the other sheet's name among the dock's own", TSX, `export const KEEP_SHEET = "signed-keep";`, `export const KEEP_SHEET = "signed";`],
    ["the sheet never has its turn where sheets take turns", TSX, WAITS, WAITS.replace("!props.turns.mine(KEEP_SHEET, whichOf(up))", "true")],
    ["where a yes was not taken the sheet says the supervisor's word", TSX, REFUSED_SAYS, "{KEEP_WORDS.notKept} {refused}"],
    ["where a yes was not taken the sheet does not say that nothing changed", TSX, REFUSED_SAYS, "{KEEP_WORDS.why[refused]}"],
    ["where no answer came the sheet says what the other question's sheet says", TSX, REFUSED_SAYS, `{KEEP_WORDS.notKept} {refused === "no-answer" ? "No answer came. Try again." : KEEP_WORDS.why[refused]}`],
    ["that a yes was not taken is not read out", TSX, `<p id="signed-keep-refused" role="alert">`, `<p id="signed-keep-refused">`],
    ["the sheet that says a yes was not taken is described by the figures", TSX, `aria-describedby={refused ? "signed-keep-refused" : `, `aria-describedby={refused && false ? "signed-keep-refused" : `],
    ["\"Close\" is drawn quiet", TSX, `<button id="signed-keep-done" className="press"`, `<button id="signed-keep-done" className="press quiet"`],
    ["\"Close\" is drawn dim for a moment, as an answer is", TSX, `<div className="row done">`, `<div className="row">`],
    ["the question is still asked over a yes that was not taken", TSX, `                    <p id="signed-keep-refused" role="alert">`, `                    <h2 id="signed-keep-asks">{KEEP_WORDS.asks}</h2>\n                    <p id="signed-keep-refused" role="alert">`],
    ["where a yes was not taken the sheet still has its two answers", TSX, `                    <div className="row done">\n`, `${YES_PRESS}                    <div className="row done">\n`],
];

// ---- signed-wire.ts ----
const ASKED_HELD = `if (said?.kind !== "dock-signed-keep" || !isCount(said.session) || !isCount(said.ask) || typeof said.account !== "string" || !accountNamePattern.test(said.account) || typeof said.app !== "string" || !APP.test(said.app)) return undefined;`;
const KEEP_OF = "return isCount(two?.keepDays) && isCount(two.quota) ? { keepDays: two.keepDays, quota: two.quota } : undefined;";
const REMOVES_OF = "return isCount(three?.toPruned) && isCount(three.toRemembered) && isCount(three.bytes) ? { toPruned: three.toPruned, toRemembered: three.toRemembered, bytes: three.bytes } : undefined;";
const ALL_THREE = "return was && asked && removes ? { kind: \"dock-signed-keep\", session: said.session, ask: said.ask, app: said.app, account: said.account, was, asked, removes } : undefined;";
const OVER_OF = `return said?.kind === "dock-signed-keep-over" && isCount(said.session) && isCount(said.ask) ? { kind: "dock-signed-keep-over", session: said.session, ask: said.ask } : undefined;`;
const WIRE_FAULTS = [
    ["any kind of message is read as the question", WIRE, ASKED_HELD, ASKED_HELD.replace(`said?.kind !== "dock-signed-keep" || `, "")],
    ["nothing at all is read as if it were a message", WIRE, ASKED_HELD, ASKED_HELD.replace("said?.kind", "said!.kind")],
    ["the frame's number is not held to a count", WIRE, ASKED_HELD, ASKED_HELD.replace("!isCount(said.session) || ", "")],
    ["the question's number is not held to a count", WIRE, ASKED_HELD, ASKED_HELD.replace("!isCount(said.ask) || ", "")],
    ["the app is not held to a name", WIRE, ASKED_HELD, ASKED_HELD.replace(` || typeof said.app !== "string" || !APP.test(said.app)`, "")],
    ["the app is read by the account's rule", WIRE, ASKED_HELD, ASKED_HELD.replace("!APP.test(said.app)", "!accountNamePattern.test(said.app)")],
    ["a question with no account is read", WIRE, ASKED_HELD, ASKED_HELD.replace(` || typeof said.account !== "string"`, "")],
    ["the account is not held to a name", WIRE, ASKED_HELD, ASKED_HELD.replace(" || !accountNamePattern.test(said.account)", "")],
    ["the account is read by the app's rule", WIRE, ASKED_HELD, ASKED_HELD.replace("!accountNamePattern.test(said.account)", "!APP.test(said.account)")],
    ["a question without the settings that hold is read", WIRE, ALL_THREE, ALL_THREE.replace("was && asked && removes", "asked && removes")],
    ["a question without the settings asked for is read", WIRE, ALL_THREE, ALL_THREE.replace("was && asked && removes", "was && removes")],
    ["a question without what would go is read", WIRE, ALL_THREE, ALL_THREE.replace("was && asked && removes", "was && asked")],
    ["whatever the message holds is passed on", WIRE, ALL_THREE, "return was && asked && removes ? ({ ...said, was, asked, removes } as SignedKeepAsked) : undefined;"],
    ["the days are not held to a count", WIRE, KEEP_OF, KEEP_OF.replace("isCount(two?.keepDays) && isCount(two.quota)", "two && isCount(two.quota)")],
    ["the space is not held to a count", WIRE, KEEP_OF, KEEP_OF.replace("isCount(two?.keepDays) && isCount(two.quota)", "isCount(two?.keepDays)")],
    ["whatever the settings hold is passed on", WIRE, KEEP_OF, KEEP_OF.replace("{ keepDays: two.keepDays, quota: two.quota }", "(two as SignedKeep)")],
    ["how many would be kept shorter is not held to a count", WIRE, REMOVES_OF, REMOVES_OF.replace("isCount(three?.toPruned) && ", "three && ")],
    ["how many would be kept as their date is not held to a count", WIRE, REMOVES_OF, REMOVES_OF.replace(" && isCount(three.toRemembered)", "")],
    ["the space freed is not held to a count", WIRE, REMOVES_OF, REMOVES_OF.replace(" && isCount(three.bytes)", "")],
    ["whatever is said of what would go is passed on", WIRE, REMOVES_OF, REMOVES_OF.replace("{ toPruned: three.toPruned, toRemembered: three.toRemembered, bytes: three.bytes }", "(three as SignedRemoves)")],
    ["a figure of 0 is no figure", WIRE, "Number.isSafeInteger(value) && value >= 0;", "Number.isSafeInteger(value) && value > 0;"],
    ["the end of Home's other question is read as this one's", WIRE, OVER_OF, OVER_OF.replace(`said?.kind === "dock-signed-keep-over"`, `(said?.kind === "dock-signed-keep-over" || said?.kind === "dock-signed-over")`)],
    ["an end with no number of the frame is read", WIRE, OVER_OF, OVER_OF.replace(" && isCount(said.session)", "")],
    ["an end whose number is text is read", WIRE, OVER_OF, OVER_OF.replace(" && isCount(said.ask)", "")],
    ["whatever the end's message holds is passed on", WIRE, OVER_OF, OVER_OF.replace(`{ kind: "dock-signed-keep-over", session: said.session, ask: said.ask }`, "(said as SignedKeepOver)")],
];

// ---- hooks-dummy.ts ----
const READ = "const read = signedKeepAskedOf({ kind: \"dock-signed-keep\", session: SESSION, ask: lastKeepAsk + 1, app, account: data.account, was, asked, removes });";
const UP_ALREADY = "            const up = keepAsks.find((one) => one.app === app);\n            if (up) return up.ask;\n            if (how.then)";
const OVER_TOLD = "            keepAsks = keepAsks.filter((one) => one !== up);\n            tellKeep({ kind: \"dock-signed-keep-over\", session: up.session, ask });";
const IN_ORDER = `                if (yes && shown_ms < SHOWN_AT_LEAST_MS) return "too-soon";
                const up = keepAsks.find((one) => one.session === of.session && one.ask === of.ask);
                if (!up) return "not-asked";
`;
const UP_NO_MORE = "                keepAsks = keepAsks.filter((one) => one !== up);\n                // (A no changes nothing.)\n                if (!yes) return undefined;\n";
const AGAIN_OR_WRITE = "                if (more) afterAnswer(() => void putKeep(up.app, up.was, up.asked, more, true));\n                else {\n                    data.keep = { ...up.asked };";
/** After a yes that writes the settings, the question is said to be over, once the answer was had. */
const WRITTEN_OVER = `afterAnswer(() => tellKeep({ kind: "dock-signed-keep-over", session: up.session, ask: up.ask }));`;
const NOTED = `turned("signedKeepAnswer", { session: of.session, ask: of.ask, yes, shown_ms }, () => {`;
const DUMMY_FAULTS = [
    ["the question does not say the settings that hold", DUMMY, "return putKeep(app, { ...data.keep }, asked, removes, how.again === true);", "return putKeep(app, { keepDays: 0, quota: 0 }, asked, removes, how.again === true);"],
    ["every question has the same number", DUMMY, "        lastKeepAsk = read.ask;\n", ""],
    ["an app whose question is up is asked about a second time", DUMMY, UP_ALREADY, "            if (how.then)"],
    ["a question that Home's reader would drop is told all the same", DUMMY, READ, READ.replace("const read = signedKeepAskedOf(", "const read: SignedKeepAsked | undefined = (").replace(" removes });", " removes } as SignedKeepAsked);")],
    ["whoever stopped listening is still told", DUMMY, "return () => void keepHeard.delete(onEvent);", "return () => undefined;"],
    ["a question that is over is said to be over again", DUMMY, OVER_TOLD, OVER_TOLD.replace("            keepAsks = keepAsks.filter((one) => one !== up);\n", "")],
    ["a question that is over is over in silence", DUMMY, OVER_TOLD, "            keepAsks = keepAsks.filter((one) => one !== up);"],
    ["started anew, the questions that were up are over in silence", DUMMY, "            for (const one of wereKeep) tellKeep({ kind: \"dock-signed-keep-over\", session: one.session, ask: one.ask });\n", ""],
    ["started anew, the questions that were up stay up", DUMMY, "            const wereKeep = keepAsks;\n            keepAsks = [];", "            const wereKeep = keepAsks;"],
    ["a yes writes nothing", DUMMY, AGAIN_OR_WRITE, AGAIN_OR_WRITE.replace("data.keep = { ...up.asked };", "void 0;")],
    ["a yes that writes the settings is not said to be over", DUMMY, WRITTEN_OVER, "void 0;"],
    ["a yes that writes the settings is said to be over before it is answered", DUMMY, WRITTEN_OVER, `tellKeep({ kind: "dock-signed-keep-over", session: up.session, ask: up.ask });`],
    ["a yes where more would go is said to be over before the question comes again", DUMMY, AGAIN_OR_WRITE, AGAIN_OR_WRITE.replace("afterAnswer(() => void putKeep(up.app, up.was, up.asked, more, true));", `afterAnswer(() => (tellKeep({ kind: "dock-signed-keep-over", session: up.session, ask: up.ask }), void putKeep(up.app, up.was, up.asked, more, true)));`)],
    ["a yes is taken however soon it came", DUMMY, IN_ORDER, IN_ORDER.replace(`                if (yes && shown_ms < SHOWN_AT_LEAST_MS) return "too-soon";\n`, "")],
    ["whether the question is up is looked at before how soon the yes came", DUMMY, IN_ORDER, `                const up = keepAsks.find((one) => one.session === of.session && one.ask === of.ask);
                if (!up) return "not-asked";
                if (yes && shown_ms < SHOWN_AT_LEAST_MS) return "too-soon";
`],
    ["a yes that does not say how long is taken", DUMMY, `                if (typeof of.ask !== "number" || (yes && (typeof shown_ms !== "number" || Number.isNaN(shown_ms)))) return "not-a-line";\n`, ""],
    ["a no writes the settings", DUMMY, UP_NO_MORE, UP_NO_MORE.replace("                if (!yes) return undefined;\n", "")],
    ["an answered question stays up", DUMMY, UP_NO_MORE, UP_NO_MORE.replace("                keepAsks = keepAsks.filter((one) => one !== up);\n", "")],
    ["an answer is matched by the question's number alone", DUMMY, IN_ORDER, IN_ORDER.replace("one.session === of.session && one.ask === of.ask", "one.ask === of.ask")],
    ["what Home answered is noted without how long", DUMMY, NOTED, NOTED.replace("yes, shown_ms }", "yes }")],
    ["the answer is noted, and refused, as the other question's", DUMMY, NOTED, NOTED.replace(`turned("signedKeepAnswer",`, `turned("signedAnswer" as "signedKeepAnswer",`)],
    ["where more would go the settings are written all the same", DUMMY, AGAIN_OR_WRITE, AGAIN_OR_WRITE.replace("if (more) afterAnswer", "if (more && !up) afterAnswer")],
    ["the question is put again before the yes is answered", DUMMY, AGAIN_OR_WRITE, AGAIN_OR_WRITE.replace("afterAnswer(() => void putKeep(up.app, up.was, up.asked, more, true));", "void putKeep(up.app, up.was, up.asked, more, true);")],
    ["the question that is put again is not marked", DUMMY, AGAIN_OR_WRITE, AGAIN_OR_WRITE.replace("more, true)", "more, false)")],
    ["the question is put again with the figures of before", DUMMY, AGAIN_OR_WRITE, AGAIN_OR_WRITE.replace("up.asked, more, true)", "up.asked, up.removes, true)")],
    ["the question comes again at every yes", DUMMY, "                keepThen.delete(up.app);\n", ""],
    ["the mock's hand cannot put the question as it comes again", DUMMY, "how.again === true);", "false);"],
    ["every question is marked as asked again", DUMMY, "const put: SignedKeepAsked = again ? { ...read, again: true } : read;", "const put: SignedKeepAsked = { ...read, again: true };"],
];

/** The parts: the tests each fault is held against. */
const SETS = [
    { name: "core", tests: ["src/signed-keep-core.test.ts"], faults: CORE_FAULTS },
    { name: "view", tests: ["src/signed-keep-view.test.ts"], faults: VIEW_FAULTS },
    { name: "wire", tests: ["src/signed-keep-wire.test.ts"], faults: WIRE_FAULTS },
    { name: "dummy", tests: ["src/signed-keep-dummy.test.ts"], faults: DUMMY_FAULTS },
];

unitFaultRun({ sets: SETS, scratchName: "signed-keep-faults" });
