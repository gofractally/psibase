// THE ADDS UNDER WAY IN THE STORE'S LIST, WITH FAULTS PLANTED: which checks of the walk of the dummy-hooks page
// (store-adds-mock.mjs) does each fault turn red, and is there a fault for every check? How it is run, and what it
// says: mock-faults.mjs.
//
//   node e2e/store-adds-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
//
// THE FIRST TWO FAULTS ARE THE DOCK AS IT WAS: one add under way holds every other row's "Add", and the row of an add
// under way has no line. The three after them are the rows as they first were: a press as wide as its own word, the
// word "Adding…" on the press of an add under way, and "Not added" beside the press, each of which moved the rows.
// Then the row as it was said to a screen reader: twice, by its press and by its line.
import { faultRun } from "./mock-faults.mjs";

/** The adds' state and the row's parts, Home's own style sheet, and the dummy-hooks page's own. */
const ADDS = "src/store-adds.ts";
const CSS = "src/dock.css";
const MOCK = "src/launcher-mock.tsx";

const PRESSED = "if (!mine() || under.includes(app)) return false;";
const TURN = "        if (sent || !under.length) return;\n        sent = true;\n        const app = under[0];";
const ENDED = "            stale = false;\n            deps.draw();\n            next();\n        };";
const MARKED = "if (under.length || !deps.alone(app)) refused.set(app, false);";
const OF = `(!mine() ? undefined : under.includes(app) ? "adding" : refused.has(app) ? "not-added" : undefined)`;
const OFF = `adding ? { "aria-disabled": "true", "aria-label": addingLabel(name) } : {`;
/** What a press shows: the ring of an add under way, or the word asked for; what the press beside an app the person does not have is asked to show. And the ring's own rule. */
const SHOWN = `shows === "ring" ? el("span", { class: "add-ring", "aria-hidden": "true" }) : PRESS_WORDS[shows]`;
const ASKED = `adding ? "ring" : "add")`;
const RING = ".add-ring { display: inline-block; box-sizing: border-box; width: 1em; height: 1em; vertical-align: -0.15em; border: 2px solid currentColor; border-right-color: transparent; border-radius: 50%; animation: add-ring 900ms linear infinite; }";
/** The line: a drawing only. */
const UNSAID = `"aria-hidden": "true"`;
const LINE = `...(adding ? [el("span", { class: "add-bar", ${UNSAID} }, el("i"))] : []),`;
const INTO = "    const into = `-${Math.round(now % ADD_BAR_MS)}ms`;\n";
const BAR = ".add-bar { position: absolute; left: 0; right: 0; bottom: 0; height: 3px; background: var(--track); overflow: hidden; }";
const FILL = ".add-bar i { display: block; width: 40%; height: 100%; border-radius: 2px; background: var(--ok); animation: add-bar 1400ms linear infinite; }";
const STRIPES = "background: repeating-linear-gradient(135deg, var(--ok) 0 6px, var(--track) 6px 12px);";
const STILL = `@media (prefers-reduced-motion: reduce) { .add-bar i { width: 100%; border-radius: 0; animation: none; ${STRIPES} } }\n`;
/** The width kept for the widest word of a row's press: the words every press holds (store-adds.ts `rowPress`), and how they are drawn. And what is said of an add that was refused. */
const HELD = `el("span", { class: "press-words", "aria-hidden": "true", "data-words": Object.values(PRESS_WORDS).join("\\n") })`;
const KEPT = ".press-words { display: block; height: 0; overflow: hidden; visibility: hidden; white-space: pre; }\n";
const DRAWN = ".press-words::before { content: attr(data-words); }\n";
const MARK = `[el("span", { class: "add-not", id: notAddedId(app) }, NOT_ADDED)]`;
const SAID = `said: not ? ${MARK} : [],\n        parts: [\n`;

/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- the dock as it was ----
    { name: `ONE ADD UNDER WAY HOLDS EVERY OTHER ROW'S "Add" (the dock as it was)`, file: ADDS, find: PRESSED, put: "if (!mine() || under.length) return false;" },
    { name: "THE ROW OF AN ADD UNDER WAY HAS NO LINE (the dock as it was)", file: ADDS, find: LINE, put: "" },
    // ---- the rows as they first were: an add moved them ----
    { name: "THE ROW'S PRESS IS AS WIDE AS WHAT IT SHOWS (as it was: the width kept for the widest word is removed)", file: CSS, find: DRAWN, put: "" },
    { name: `THE WORD IS BACK ON THE PRESS OF AN ADD UNDER WAY: "Adding…", wider than every word a press rests on (as it was)`, file: ADDS, find: SHOWN, put: `shows === "ring" ? "Adding…" : PRESS_WORDS[shows]` },
    { name: `"Not added" STANDS BESIDE THE PRESS, at the row's end (as it was)`, file: ADDS, find: SAID, put: `said: [],\n        parts: [\n            ...(not ? ${MARK} : []),\n` },
    // ---- said once to a screen reader ----
    { name: "THE LINE IS NAMED AGAIN: a progress bar called as its press is (as it was: an add under way is said twice)", file: ADDS, find: LINE, put: LINE.replace(UNSAID, `role: "progressbar", "aria-label": addingLabel(name)`) },
    { name: "the line is a progress bar again, with no name", file: ADDS, find: LINE, put: LINE.replace(UNSAID, `role: "progressbar"`) },
    { name: "the line is not kept from a screen reader", file: ADDS, find: LINE, put: LINE.replace(`, ${UNSAID}`, "") },
    // ---- no row moves for an add ----
    { name: `the width is kept for "Add" and its ring only: "Open" and "View" are as wide as their own word`, file: CSS, find: DRAWN, put: DRAWN.replace(".press-words::before", ".app-add .press-words::before") },
    { name: "THE WIDEST OF THE WORDS A PRESS RESTS ON IS NOT AMONG THOSE LAID IN IT (a changed word forgotten)", file: ADDS, find: HELD, put: HELD.replace("Object.values(PRESS_WORDS)", "[PRESS_WORDS.add, PRESS_WORDS.view]") },
    { name: "the words laid in the press have their height: the press's own word stands above its middle", file: CSS, find: KEPT, put: KEPT.replace("height: 0; ", "") },
    { name: "the words laid in the press stand side by side, not one under the other: the press is wider than any word wants", file: CSS, find: KEPT, put: KEPT.replace(" white-space: pre;", "") },
    { name: "the ring is taller than a word: the press grows for it", file: CSS, find: RING, put: RING.replace("width: 1em; height: 1em;", "width: 1.6em; height: 1.6em;") },
    { name: "on a phone the word of a press stands above its middle", file: CSS, find: `body[data-width="narrow"] .store-row .app-open { align-content: center; }\n`, put: "" },
    { name: `the word of a press that is a link ("View") stands at its left`, file: CSS, find: ".store-row .app-open { text-align: center; }\n", put: "" },
    { name: `"Not added" stands under the app's name, on a line of its own`, file: CSS, find: ".app-named { display: flex; align-items: baseline; gap: 8px; min-width: 0; }", put: ".app-named { display: grid; min-width: 0; }" },
    // ---- the ring ----
    { name: "the ring does not turn", file: CSS, find: RING, put: RING.replace(" animation: add-ring 900ms linear infinite;", "") },
    { name: "the ring turns where movement is not wanted", file: CSS, find: "@media (prefers-reduced-motion: reduce) { .add-ring { animation: none; } }\n", put: "" },
    { name: "the ring is not drawn: it has no edge", file: CSS, find: RING, put: RING.replace("border: 2px solid currentColor;", "border: 0 solid currentColor;") },
    { name: "the ring has no size", file: CSS, find: RING, put: RING.replace("width: 1em; height: 1em;", "width: 0; height: 0;") },
    { name: "the ring is bigger than its press", file: CSS, find: RING, put: RING.replace("width: 1em; height: 1em;", "width: 4em; height: 4em;") },
    { name: "the ring stands at the left of its press", file: CSS, find: RING, put: RING.replace("vertical-align: -0.15em;", "float: left;") },
    { name: "the press of an add under way is called nothing: only the ring says that its add is under way", file: ADDS, find: OFF, put: `adding ? { "aria-disabled": "true" } : {` },
    // ---- what a row says ----
    { name: `every "Add" is drawn off, before anything is pressed`, file: ADDS, find: OFF, put: OFF.replace("adding ?", "true ?") },
    { name: `the press of an add under way still reads "Add"`, file: ADDS, find: ASKED, put: `"add")` },
    { name: "the press of an add under way is called by the app's account, not by its name", file: ADDS, find: OFF, put: OFF.replace("addingLabel(name)", "addingLabel(app)") },
    { name: "the press of an add under way is not off", file: ADDS, find: OFF, put: `adding ? { "aria-label": addingLabel(name) } : {` },
    { name: "the press of an add under way is disabled outright, and cannot keep the keyboard", file: ADDS, find: OFF, put: `adding ? { disabled: "", "aria-label": addingLabel(name) } : {` },
    { name: "the row of an add under way does not say it is busy", file: ADDS, find: `row: adding ? { "aria-busy": "true", "data-adding": "" } : {},`, put: "row: {}," },
    { name: "the line names an amount that nobody knows", file: ADDS, find: LINE, put: LINE.replace(UNSAID, `${UNSAID}, "aria-valuenow": "50"`) },
    { name: "the line takes the keyboard on the way to the next row", file: ADDS, find: LINE, put: LINE.replace(UNSAID, `${UNSAID}, tabindex: "0"`) },
    { name: `"Add" is not reached with the keyboard`, file: ADDS, find: `type: "button", "data-add": app,`, put: `type: "button", tabindex: "-1", "data-add": app,` },
    { name: `"Not added" stands on the row, and "Add" is not described by it`, file: ADDS, find: `const described: Record<string, string> = not ? { "aria-describedby": notAddedId(app) } : {};`, put: "const described: Record<string, string> = {};" },
    // ---- how the line looks ----
    { name: "the line has no height", file: CSS, find: BAR, put: BAR.replace("height: 3px", "height: 0") },
    { name: "the line is twice as thick as the fuel line", file: CSS, find: BAR, put: BAR.replace("height: 3px", "height: 6px") },
    { name: "the line's track is not the fuel line's", file: CSS, find: BAR, put: BAR.replace("background: var(--track)", "background: var(--line)") },
    { name: "the line has the accent's colour, not the fuel line's green", file: CSS, find: FILL, put: FILL.replace("background: var(--ok)", "background: var(--acc)") },
    { name: "the line is at the row's upper edge", file: CSS, find: BAR, put: BAR.replace("bottom: 0", "top: 0") },
    { name: "the line is put at the foot of what holds the rows, not of its own row", file: CSS, find: ".store-row { position: relative; padding: 0 12px 0 0; }", put: ".store-row { padding: 0 12px 0 0; }" },
    { name: "the line stands still", file: CSS, find: FILL, put: FILL.replace(" animation: add-bar 1400ms linear infinite;", "") },
    { name: "the line moves where movement is not wanted", file: CSS, find: STILL, put: "" },
    { name: "where movement is not wanted the line is not striped", file: CSS, find: STRIPES, put: "background: var(--ok);" },
    { name: "where movement is not wanted the still line is short", file: CSS, find: STILL, put: STILL.replace("width: 100%; ", "") },
    { name: `"Not added" is not shown`, file: CSS, find: ".add-not { flex: none; color: var(--warn); font-size: 12.5px; white-space: nowrap; }", put: ".add-not { display: none; }" },
    // ---- the lines in step ----
    { name: "a line made again starts from the left", file: ADDS, find: INTO, put: `    const into = "0ms";\n    void now;\n` },
    { name: "only the first line is told where the clock is", file: ADDS, find: `Array.from(list.querySelectorAll(".add-bar i") as ArrayLike<{ style: { animationDelay: string } }>)`, put: `Array.from(list.querySelectorAll(".add-bar i") as ArrayLike<{ style: { animationDelay: string } }>).slice(0, 1)` },
    // ---- one at a time, in the order pressed ----
    { name: "the adds are handed to the store side by side, each at its press", file: ADDS, find: TURN, put: "        if (!under.length) return;\n        sent = true;\n        const app = under[under.length - 1];" },
    { name: "the add pressed last is handed on next", file: ADDS, find: TURN, put: TURN.replace("under[0]", "under[under.length - 1]") },
    { name: "after an answer nothing more is handed to the store", file: ADDS, find: ENDED, put: ENDED.replace("            next();\n", "") },
    { name: "after a refusal the adds that wait are not handed on", file: ADDS, find: ENDED, put: ENDED.replace("next();", `if (receipt.state === "applied") next();`) },
    { name: "a third add is not taken while two are under way", file: ADDS, find: PRESSED, put: "if (!mine() || under.includes(app) || under.length >= 2) return false;" },
    { name: "a fourth add is not taken while three are under way", file: ADDS, find: PRESSED, put: "if (!mine() || under.includes(app) || under.length >= 3) return false;" },
    { name: "while an add is under way every row says that its own is", file: ADDS, find: OF, put: OF.replace("under.includes(app)", "under.length") },
    // ---- an add that was refused ----
    { name: "refused with others under way, its row says nothing", file: ADDS, find: MARKED, put: "if (!under.length && !deps.alone(app)) refused.set(app, false);" },
    { name: "refused with others under way, the app's page is put in front all the same", file: ADDS, find: MARKED, put: "if (!deps.alone(app)) refused.set(app, false);" },
    { name: "refused alone with the list in front: a word on the row, and the app's page is not shown", file: ADDS, find: MARKED, put: "refused.set(app, false);" },
    { name: `the row says "Not added" where the app's page was shown, and nothing where it was not`, file: ADDS, find: MARKED, put: "if (under.length || deps.alone(app)) refused.set(app, false);" },
    { name: "the app's page is put in front of the person wherever they are", file: MOCK, find: `if (view !== "store" || asking || panelUp || document.visibilityState !== "visible") return false;`, put: `if (asking || panelUp || document.visibilityState !== "visible") return false;` },
    { name: `"Not added" that nobody saw is dropped while the person is elsewhere`, file: ADDS, find: "const seen = [...refused].filter(([, saw]) => saw).map(([app]) => app);", put: "const seen = [...refused].map(([app]) => app);" },
    { name: `"Not added" stands for ever: seen and left, it is still said`, file: ADDS, find: "for (const app of refused.keys()) refused.set(app, true);", put: "for (const app of refused.keys()) refused.set(app, false);" },
    { name: `"Add" beside an app that was not added does nothing`, file: ADDS, find: PRESSED, put: "if (!mine() || under.includes(app) || refused.has(app)) return false;" },
    // ---- another account; a role ----
    {
        name: "another account has the adds of the one before",
        file: ADDS,
        find: "            clear();\n            whose = now;",
        put: "            whose = now;",
        also: [{ file: MOCK, find: "        adds.clear();\n", put: "" }],
    },
    { name: "another account's first add waits behind the one that was on its way for the account before", file: ADDS, find: "        under = [];\n        sent = false;\n        refused.clear();", put: "        under = [];\n        refused.clear();" },
    { name: `ACTING AS ANOTHER ACCOUNT, THE ROWS STILL READ "Add"`, file: ADDS, find: `can: () => mine() && role === "",`, put: "can: () => mine()," },
    { name: `"View" carries no page of the store`, file: ADDS, find: `"data-path": view.path,`, put: `"data-path": "",` },
    // ---- the keyboard ----
    { name: "the keyboard is not put back when the list is drawn again", file: ADDS, find: "    to?.focus({ preventScroll: true });\n", put: "    void to;\n" },
    { name: `the keyboard is put back on a row's press only while that is "Add" or the ring of its add`, file: ADDS, find: `const PRESS = "[data-add], .app-open";`, put: `const PRESS = "[data-add]";` },
    // ---- the sample, and what the page says ----
    { name: "with no network the row of an add under way says nothing", file: MOCK, find: `(net || state === "adding")`, put: "net" },
    { name: "the sample's store says it added the app, and the person's apps are as they were", file: MOCK, find: "} : hooks.addApp(app)),", put: `} : { state: "applied" }),` },
    { name: "the store's list is never shown", file: MOCK, find: `    $("store-screen").hidden = view !== "store";`, put: `    $("store-screen").hidden = true;` },
    { name: "an error is thrown whenever the list's lines are put in step", file: ADDS, find: INTO, put: `${INTO}    queueMicrotask(() => {\n        throw new Error("planted");\n    });\n` },
];

await faultRun({ faults: FAULTS, walk: "store-adds-mock.mjs", me: "store-adds-faults.mjs", scratchName: "store-adds-faults" });
