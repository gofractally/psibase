// Plants faults, one at a time, in the adds under way in the store's list (store-adds.ts): the state, the row's parts,
// the lines in step and where the keyboard is put; and says which tests each turns red (test/planted.mjs has the way).
//
//   node src/store-adds.faults.mjs        (from packages/user/Home/ui; Node 22, offline)
//
// THE FIRST TWO FAULTS ARE THE DOCK AS IT WAS: one add under way holds every other row's "Add", and the row of an add
// under way has no line.
import { plant } from "./test/planted.mjs";

const PRESSED = "if (!mine() || under.includes(app)) return false;";
const TURN = 'if (sent || !under.length) return;\n        sent = true;\n        const app = under[0];';
const NOT_APPLIED = 'if (receipt.state !== "applied") {';
const MARKED = "if (under.length || !deps.alone(app)) refused.set(app, false);";
const FAILED = "deps.send(app).then(over, (why: unknown) => over({ state: \"refused\", refused: String((why as Error | null)?.message ?? why) }));";
const OF = '(!mine() ? undefined : under.includes(app) ? "adding" : refused.has(app) ? "not-added" : undefined)';
const ANOTHER = "if (now !== whose) {\n            clear();\n            whose = now;\n            role = deps.role();\n        }";
const AS_PRESSED = "if (as !== role) {\n            role = as;\n            stale = drop(ROLE_IS_ANOTHER) || stale;\n        } else if (held !== null) stale = drop(held) || stale;";
const WAITING = "const waiting = sent ? under.slice(1) : under;\n        under = sent ? under.slice(0, 1) : [];";
const DROPPED = "refused.set(app, false);\n            deps.refused(app, why);";
const CHECK = "if (!stale) return;\n            stale = false;\n            deps.draw();";
const NOT_NOW = 'const not = deps.held() ?? (role === "" ? null : ROLE_IN_USE);';
const NOT_SENT = "refused.set(app, false);\n                deps.refused(app, not);";
const VIEW = "view && !adding";
const OFF = 'adding ? { "aria-disabled": "true", "aria-label": addingLabel(name) } : {';
const RING = 'el("span", { class: "add-ring", "aria-hidden": "true" })';
/** What a press shows: the ring, or the word asked for. What the press beside an app the account does not have is asked to show. The words every press holds. */
const SHOWN = `shows === "ring" ? ${RING} : PRESS_WORDS[shows]`;
const ASKED = 'adding ? "ring" : "add")';
const HELD = 'el("span", { class: "press-words", "aria-hidden": "true", "data-words": Object.values(PRESS_WORDS).join("\\n") })';
/** The line: a drawing only. */
const UNSAID = '"aria-hidden": "true"';
const LINE = `...(adding ? [el("span", { class: "add-bar", ${UNSAID} }, el("i"))] : []),`;
const BUSY = 'row: adding ? { "aria-busy": "true", "data-adding": "" } : {},';
const MARK = '[el("span", { class: "add-not", id: notAddedId(app) }, NOT_ADDED)]';
const SAID = `said: not ? ${MARK} : [],`;
const NAMED = 'el("span", { class: "app-named" }, el("b", {}, name), ...said)';
const LINES = 'for (const line of Array.from(list.querySelectorAll(".add-bar i") as ArrayLike<{ style: { animationDelay: string } }>)) line.style.animationDelay = into;';
const INTO = "const into = `-${Math.round(now % ADD_BAR_MS)}ms`;";
const BACK_TO = "(row?.querySelector(at.press ? PRESS : WORDS) ?? row?.querySelector(WORDS))";

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const FAULTS = [
    // ---- the dock as it was ----
    ["ONE ADD UNDER WAY HOLDS EVERY OTHER ROW'S \"Add\" (the dock as it was: one flag for the page)", PRESSED, "if (!mine() || under.length) return false;"],
    ["THE ROW OF AN ADD UNDER WAY HAS NO LINE (the dock as it was)", LINE, ""],
    // ---- the state ----
    ["while one add is under way every row says \"adding\" (the dock as it was: every other press off)", OF, OF.replace("under.includes(app)", "under.length")],
    ["the row of an add under way says nothing of it", OF, OF.replace("under.includes(app)", "false")],
    ["a row whose add was refused says nothing of it", OF, OF.replace("refused.has(app)", "false")],
    ["a second press beside an app whose add is under way is taken: it is under way twice", PRESSED, "if (!mine()) return false;"],
    ["a press is taken with nobody signed in", PRESSED, "mine();\n            if (under.includes(app)) return false;"],
    ["a press is said to have done nothing", "next();\n            return not === null;", "next();\n            return false;"],
    ["the list is not drawn at the press", "stale = false;\n            deps.draw();\n            next();\n            return not === null;", "stale = false;\n            next();\n            return not === null;"],
    ["an add is not sent at its press: it waits for nothing", "deps.draw();\n            next();\n            return not === null;", "deps.draw();\n            return not === null;"],
    ["each add is sent at its press, whatever is on its way", TURN, "if (!under.length) return;\n        sent = true;\n        const app = under[under.length - 1];"],
    ["the adds that wait are sent last pressed first", TURN, TURN.replace("under[0]", "under[under.length - 1]")],
    ["the next add is not sent when the one before has its answer", "deps.draw();\n            next();\n        };", "deps.draw();\n        };"],
    ["an add that has its answer stays under way", "under = under.filter((one) => one !== app);", ""],
    ["an answer ends every add under way", "under = under.filter((one) => one !== app);", "under = [];"],
    ["the list is not drawn again at an answer", "deps.draw();\n            next();\n        };", "next();\n        };"],
    ["every answer is taken for a refusal", NOT_APPLIED, "if (receipt.state !== \"\") {"],
    ["an answer that needs the person is taken for applied", NOT_APPLIED, 'if (receipt.state === "refused") {'],
    ["a refusal is taken for applied", NOT_APPLIED, 'if (receipt.state === "needs-user") {'],
    ["a refusal is not said where somebody looking can read it", "deps.refused(app, receipt.refused);", ""],
    ["a refusal is said without the store's words", "deps.refused(app, receipt.refused);", "deps.refused(app, undefined);"],
    ["the row of an add that was refused among others says nothing", MARKED, "if (!under.length) deps.alone(app);"],
    ["the app's page is asked for though other adds are under way", MARKED, "if (!deps.alone(app)) refused.set(app, false);"],
    ["the app's page is never asked for", MARKED, "refused.set(app, false);"],
    ["the row says \"Not added\" though the app's page was shown", MARKED, "if (under.length || !deps.alone(app) || true) refused.set(app, false);"],
    ["the row says nothing where the person was elsewhere and no page was shown", MARKED, "if (under.length) refused.set(app, false);\n                else deps.alone(app);"],
    ["what a row says of a refusal counts as seen from the start", MARKED, MARKED.replace("refused.set(app, false)", "refused.set(app, true)")],
    ["an add that could not be asked at all never ends", FAILED, "deps.send(app).then(over, () => undefined);"],
    ["an add that could not be asked at all is said without the words it failed with", FAILED, FAILED.replace("String((why as Error | null)?.message ?? why)", '""')],
    ["an add that could not be asked at all is taken for applied", FAILED, FAILED.replace('state: "refused"', 'state: "applied"')],
    ["\"Add\" pressed again leaves \"Not added\" on the row for after", "            refused.delete(app);\n            // (Nothing is sent now", "            // (Nothing is sent now"],
    ["what was seen is never noted: \"Not added\" stays for ever", "for (const app of refused.keys()) refused.set(app, true);", ""],
    ["elsewhere, what was NOT seen is dropped too", ".filter(([, saw]) => saw)", ""],
    ["elsewhere, what was seen is kept", "for (const app of seen) refused.delete(app);", ""],
    ["elsewhere: the list is never told that a row said it", "return seen.length > 0;", "return false;"],
    ["elsewhere: the list is always told that a row said it", "return seen.length > 0;", "return true;"],
    ["an app the account has by now still says \"Not added\"", "if (theirs(app)) refused.delete(app);", "void theirs;"],
    ["the account's apps being said drops \"Not added\" of the apps it does NOT have", "if (theirs(app)) refused.delete(app);", "if (!theirs(app)) refused.delete(app);"],
    // ---- another account, or nobody ----
    ["`clear` keeps the adds under way", "turn++;\n        under = [];", "turn++;"],
    ["`clear` keeps \"Not added\"", "sent = false;\n        refused.clear();", "sent = false;"],
    ["after `clear` the answer to the add on its way is taken", "turn++;\n        under = [];", "under = [];"],
    ["after `clear` the next person's add waits for the last person's answer", "under = [];\n        sent = false;", "under = [];"],
    ["another account is shown the adds of the one before", ANOTHER, "if (now !== whose) {\n            whose = now;\n            role = deps.role();\n        }"],
    ["another account's adds are dropped at every asking, the same account's too", ANOTHER, "clear();\n        whose = now;\n        role = deps.role();"],
    ["the answer is taken though the account is another by then", "mine();\n            if (asked !== turn) return;", "if (asked !== turn) return;"],
    ["with nobody signed in the adds are somebody's", "if (now === undefined) return false;", ""],
    // ---- what waits its turn is sent only as it was pressed ----
    ["WHAT WAITED IS SENT THOUGH A ROLE WAS ENTERED OR LEFT since it was pressed", AS_PRESSED, "if (as !== role) role = as;\n        else if (held !== null) stale = drop(held) || stale;"],
    ["WHAT WAITS IS SENT THOUGH THE DOCK HOLDS WHAT IS SENT", AS_PRESSED, "if (as !== role) {\n            role = as;\n            stale = drop(ROLE_IS_ANOTHER) || stale;\n        }"],
    ["what waited under another role: the list is not told that its rows say something else", AS_PRESSED, AS_PRESSED.replace("stale = drop(ROLE_IS_ANOTHER) || stale;", "drop(ROLE_IS_ANOTHER);")],
    ["what waits while the dock holds: the list is not told that its rows say something else", AS_PRESSED, AS_PRESSED.replace("stale = drop(held) || stale;", "drop(held);")],
    ["what waited under another role is said to be held, not that the role is another", AS_PRESSED, AS_PRESSED.replace("drop(ROLE_IS_ANOTHER)", 'drop(held ?? "")')],
    ["the add already handed on is dropped with those that wait", WAITING, "const waiting = under;\n        under = [];"],
    ["what is dropped stays under way: it is only said", WAITING, "const waiting = sent ? under.slice(1) : under;"],
    ["nothing is dropped: what waits is sent", WAITING, "const waiting: string[] = [];"],
    ["the rows of what was dropped say nothing", DROPPED, "deps.refused(app, why);"],
    ["what was dropped is not said where somebody looking can read it", DROPPED, "refused.set(app, false);"],
    ["what was dropped is said without why", DROPPED, DROPPED.replace("deps.refused(app, why)", "deps.refused(app, undefined)")],
    ["a drop is never told to the list", "return waiting.length > 0;", "return false;"],
    ["the list is told of a drop where nothing waited", "return waiting.length > 0;", "return true;"],
    ["the dock's draw never has the list drawn again", CHECK, "stale = false;"],
    ["the dock's draw has the list drawn again every time", CHECK, "deps.draw();"],
    ["one drop is told to the list at every draw after it", CHECK, "if (!stale) return;\n            deps.draw();"],
    ["a press while the dock holds what is sent is sent", NOT_NOW, 'const not = role === "" ? null : ROLE_IN_USE;'],
    ["a press while a role is in use is sent", NOT_NOW, "const not = deps.held();"],
    ["a press that is not sent is said to be under way", "return not === null;", "return true;"],
    ["a press that is not sent leaves nothing on its row", NOT_SENT, "deps.refused(app, not);"],
    ["a press that is not sent is not said where somebody looking can read it", NOT_SENT, "refused.set(app, false);"],
    // ---- while a role is in use the list adds nothing itself ----
    ["A ROLE IN USE, AND THE LIST IS SAID TO ADD ITSELF: \"Add\" is drawn", 'can: () => mine() && role === "",', "can: () => mine(),"],
    ["the list is never said to add itself", 'can: () => mine() && role === "",', "can: () => false,"],
    ["with nobody signed in the list is said to add itself", 'can: () => mine() && role === "",', 'can: () => deps.role() === "",'],
    ["A ROLE IN USE, AND THE ROW STILL ENDS WITH \"Add\"", VIEW, "view && adding && !adding"],
    ["\"View\" stands in place of the ring of an add that is still under way", VIEW, "view"],
    ["\"View\" leads to no page", 'href: view.href, "data-open": view.app, "data-path": view.path,', 'href: "#", "data-open": view.app, "data-path": "",'],
    ["\"View\" opens the app itself, which the account does not have, not its page in the store", '"data-open": view.app,', '"data-open": app,'],
    ["\"View\" has another address than the page it opens", "href: view.href,", "href: view.path,"],
    ["\"View\" reads \"Add\"", '...described }, "view")', '...described }, "add")'],
    ["\"View\" is not called by its app's name", '"aria-label": `View ${name}`,', '"aria-label": "View",'],
    ["\"View\" beside \"Not added\" is not described by it", '...described }, "view")', '}, "view")'],
    ["the word of the press that leads to the app's page is another", 'view: "View"', 'view: "Open"'],
    // ---- the row's parts ----
    ["the press of an add under way still reads \"Add\"", ASKED, '"add")'],
    ["every \"Add\" shows the ring, and no word", ASKED, '"ring")'],
    ["THE WORD IS BACK on the press of an add under way (as it was: wider than every word a press rests on)", SHOWN, 'shows === "ring" ? "Adding…" : PRESS_WORDS[shows]'],
    ["the ring stands beside the word \"Add\"", `${SHOWN},`, `...(shows === "ring" ? [${RING}, PRESS_WORDS.add] : [PRESS_WORDS[shows]]),`],
    ["the ring is read out to a screen reader", RING, 'el("span", { class: "add-ring" })'],
    ["the ring has something written in it", RING, 'el("span", { class: "add-ring", "aria-hidden": "true" }, "…")'],
    ["the press of an add under way is not off", OFF, 'adding ? { "aria-label": addingLabel(name) } : {'],
    ["the press of an add under way is taken out of the keyboard's way", OFF, 'adding ? { "aria-disabled": "true", disabled: "", "aria-label": addingLabel(name) } : {'],
    ["the press of an add under way is called \"Add … to your apps\"", OFF, 'adding ? { "aria-disabled": "true", "aria-label": `Add ${name} to your apps` } : {'],
    ["the press of an add under way is called nothing: nothing says its add is under way", OFF, 'adding ? { "aria-disabled": "true" } : {'],
    ["the press of an add under way is called by the app's account, not its name", OFF, 'adding ? { "aria-disabled": "true", "aria-label": addingLabel(app) } : {'],
    ["every \"Add\" is called \"Adding …\"", OFF, '{ "aria-label": addingLabel(name), ...(adding ? { "aria-disabled": "true" } : {}) } ?? {'],
    ["the press names no app", '"data-add": app,', '"data-add": "",'],
    ["\"Add\" is not called by its app's name", '"aria-label": `Add ${name} to your apps` }),', '"aria-label": "Add" }),'],
    ["the line says an amount", LINE, LINE.replace(UNSAID, `${UNSAID}, "aria-valuenow": "50"`)],
    ["the line has an amount written in it", LINE, LINE.replace('el("i")', 'el("i", {}, "50%")')],
    // ---- an add under way is said once ----
    ["THE LINE IS NAMED AGAIN: a progress bar called as its press is (as it was: an add under way is said twice)", LINE, LINE.replace(UNSAID, 'role: "progressbar", "aria-label": addingLabel(name)')],
    ["the line is called as its press is, though it is kept from a screen reader", LINE, LINE.replace(UNSAID, `${UNSAID}, "aria-label": addingLabel(name)`)],
    ["the line is a progress bar again, with no name", LINE, LINE.replace(UNSAID, 'role: "progressbar"')],
    ["the line is not kept from a screen reader", LINE, LINE.replace(`, ${UNSAID}`, "")],
    ["the press of an add under way is kept from a screen reader: nothing says the add", OFF, 'adding ? { "aria-disabled": "true", "aria-hidden": "true", "aria-label": addingLabel(name) } : {'],
    ["an add under way is called \"Adding\", without its app", "`Adding ${name}`", '"Adding"'],
    ["the line has no part that moves", LINE, LINE.replace(', el("i"))]', ")]")],
    ["the row's parts stand the other way round (the line before the press)", "        ],\n    };\n};", "        ].reverse(),\n    };\n};"],
    ["a row whose add was refused has a line", LINE, LINE.replace("...(adding ?", "...(adding || not ?")],
    ["the row of an add under way does not say it is busy", BUSY, "row: {},"],
    ["every row says it is busy", BUSY, 'row: { "aria-busy": "true", "data-adding": "" },'],
    ["the row of an add that was refused says it is busy", BUSY, BUSY.replace("row: adding ?", "row: adding || not ?")],
    ["a row whose add was refused does not say so", SAID, "said: [],"],
    ["every row says \"Not added\"", SAID, SAID.replace("said: not ?", "said: not || !adding ?")],
    ["the row of an add under way says \"Not added\" after the name", SAID, SAID.replace("said: not ?", "said: not || adding ?")],
    // ---- no row changes its place for an add ----
    ["\"Not added\" STANDS BESIDE THE PRESS, at the row's end (as it was: it takes the room of the row's words)", `${SAID}\n        parts: [\n`, `said: [],\n        parts: [\n            ...(not ? ${MARK} : []),\n`],
    ["\"Not added\" is said after the name AND beside the press", `${SAID}\n        parts: [\n`, `${SAID}\n        parts: [\n            ...(not ? ${MARK} : []),\n`],
    ["the line of the name leaves out what is said of the add", NAMED, NAMED.replace(", ...said", "")],
    ["what is said of the add stands before the name", NAMED, 'el("span", { class: "app-named" }, ...said, el("b", {}, name))'],
    ["the name's line is not of its own kind: nothing keeps it one line", NAMED, NAMED.replace('{ class: "app-named" }', "{}")],
    ["\"Add\" beside \"Not added\" is not described by it", `...described }, ${ASKED}`, `}, ${ASKED}`],
    ["\"Not added\" has another id than the one the press is described by", 'id: notAddedId(app) }, NOT_ADDED)', 'id: `not-${app}` }, NOT_ADDED)'],
    ["a word for an add under way is kept among those a press rests on (and is laid in every press)", 'PRESS_WORDS = { add: "Add", ', 'PRESS_WORDS = { add: "Add", adding: "Adding…", '],
    ["the words of an add that was refused are others", 'NOT_ADDED = "Not added"', 'NOT_ADDED = "Failed"'],
    // ---- every press holds the words a press rests on ----
    ["A PRESS HOLDS NO WORDS: it is as wide as what it shows (as it was before the width was kept)", `PRESS_WORDS[shows], ${HELD});`, "PRESS_WORDS[shows]);"],
    ["the press that shows the ring holds no words", `PRESS_WORDS[shows], ${HELD});`, `PRESS_WORDS[shows], ...(shows === "ring" ? [] : [${HELD}]));`],
    ["A WORD A PRESS RESTS ON IS NOT AMONG THOSE IT HOLDS (a changed word forgotten)", HELD, HELD.replace("Object.values(PRESS_WORDS)", "Object.values(PRESS_WORDS).slice(1)")],
    ["a press holds a word that no press shows", HELD, HELD.replace("Object.values(PRESS_WORDS)", '[...Object.values(PRESS_WORDS), "Adding…"]')],
    ["a press holds one of its words twice", HELD, HELD.replace("Object.values(PRESS_WORDS)", "[...Object.values(PRESS_WORDS), PRESS_WORDS.add]")],
    ["the words a press holds stand side by side, not one under the other", HELD, HELD.replace('join("\\n")', 'join(" ")')],
    ["the words a press holds are read out to a screen reader", HELD, HELD.replace(', "aria-hidden": "true"', "")],
    ["the words a press holds are words of the press: it reads all of them", HELD, 'el("span", { class: "press-words", "aria-hidden": "true" }, Object.values(PRESS_WORDS).join("\\n"))'],
    ["a press asked for \"Open\" or \"View\" shows \"Add\"", SHOWN, SHOWN.replace("PRESS_WORDS[shows]", "PRESS_WORDS.add")],
    ["the word of the press beside an app the account has is another", 'open: "Open"', 'open: "Launch"'],
    ["a press is a button whatever was asked for", "el(tag, attrs, shows", 'el("button" as K, attrs, shows'],
    ["a press is made without what it was given", "el(tag, attrs, shows", "el(tag, {}, shows"],
    // ---- the lines in step ----
    ["every line starts from the left at every draw", LINES, LINES.replace("= into;", '= "0ms";')],
    ["only the first line is told where the clock is", LINES, LINES.replace(" as ArrayLike<{ style: { animationDelay: string } }>))", " as ArrayLike<{ style: { animationDelay: string } }>).slice(0, 1))")],
    ["the bars are told, not their moving part", LINES, LINES.replace('".add-bar i"', '".add-bar"')],
    ["a line is told the clock, not how far into its crossing the clock is", INTO, INTO.replace("now % ADD_BAR_MS", "now")],
    ["a line is told to wait, not that it is under way", INTO, INTO.replace("`-${", "`${")],
    ["a crossing is counted shorter than the page's line takes", INTO, INTO.replace("now % ADD_BAR_MS", "now % (ADD_BAR_MS / 2)")],
    // ---- the keyboard ----
    ["the keyboard is taken to be in the list wherever it is", "!list.contains(on) || ", ""],
    ["the keyboard on a row's words is taken to be on its press", "press: on.matches(PRESS) }", "press: true }"],
    ["the keyboard on a row's press is taken to be on its words", "press: on.matches(PRESS) }", "press: false }"],
    ["the keyboard is put on the first row", ".find((one) => one.getAttribute(STORE_ROW) === at.app)", ".find(() => true)"],
    ["the keyboard is always put on the row's press", BACK_TO, "(row?.querySelector(PRESS) ?? row?.querySelector(WORDS))"],
    ["the keyboard is always put on the row's words", BACK_TO, "row?.querySelector(WORDS)"],
    ["a row that lost its press: the keyboard is put nowhere", BACK_TO, "row?.querySelector(at.press ? PRESS : WORDS)"],
    ["the page is scrolled to where the keyboard is put", "to?.focus({ preventScroll: true });", "to?.focus();"],
    ["the keyboard is put back though it was not in the list", "if (!at) return;", ""],
];

plant("store-adds", [{ name: "store-adds", model: "store-adds.ts", tests: "store-adds.test.ts", faults: FAULTS }], process.argv[2]);
