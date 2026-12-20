// ANOTHER APP'S QUESTION IN HOME'S WINDOW, THE FAULTS: each is a line of the implementation that does the wrong
// thing, planted one at a time by approvals-faults.mjs (the engine: mock-faults.mjs), which says which checks of the
// walk's question parts (question-ends-steps.mjs) it turns red. Every name begins with "question:", so that they are
// run alone by
//
//   node e2e/approvals-faults.mjs <chromium|webkit> "question:" [--jobs=N] [--json=<file>]

/** How a question ends and what the bar says of it; where the bar and the cover are; Home's style sheet; the dummy-hooks page's own. */
const RULE = "src/question-ends.ts";
const DRAWN = "src/question-window.ts";
const DOCK = "src/dock.css";
const MOCK = "src/question-mock.ts";
const WORDS = "src/arrive.ts";
/** `find` stands exactly once in `file`; `put` takes its place. */
export const QUESTION_FAULTS = [
    { name: "question: the bar is drawn where it was, over the window's title bar and its close", file: DRAWN, find: "    const after = inWindow && title ? title : home;\n", put: "    const after = title && !inWindow ? home : home;\n" },
    { name: "question: the owning app's page does not give way to the bar: its top is under it", file: DOCK, find: "#ask > #bar { position: relative;", put: "#ask > #bar { position: absolute;" },
    { name: "question: Block is the filled press", file: DRAWN, find: `el("button", { class: "press quiet", type: "button", "data-do": "block-yes" }`, put: `el("button", { class: "press", type: "button", "data-do": "block-yes" }` },
    { name: "question: Not now is the filled press", file: DRAWN, find: `el("button", { class: "press quiet", type: "button", "data-do": "block-no" }`, put: `el("button", { class: "press", type: "button", "data-do": "block-no" }` },
    { name: "question: putting the bar in its place gives it the keys", file: DRAWN, find: "    if (bar.previousElementSibling !== after) after.after(bar);\n", put: `    if (bar.previousElementSibling !== after) after.after(bar);\n    bar.querySelector("button")?.focus();\n` },
    { name: "question: Escape closes the question while the offer is up", file: RULE, find: `            if (offerShown && bar()?.kind === "offer") return notNow(), true;\n`, put: "" },
    { name: "question: Not now ends the question", file: RULE, find: "    const notNow = () => {\n        offer = undefined;\n        deps.draw();", put: `    const notNow = () => {\n        offer = undefined;\n        ends("closed");` },
    { name: "question: the window's close is said as busy", file: RULE, find: `        closed: () => ends("closed"),`, put: `        closed: () => ends("busy"),` },
    { name: "question: the window's close says nothing to the page that asked", file: RULE, find: "        if (how) deps.undecided(was, how);\n", put: "" },
    { name: "question: what was under the window stays covered when the window goes (the cover is left over the home screen too)", file: DRAWN, find: `child.toggleAttribute("inert", on || stays(child));`, put: `child.toggleAttribute("inert", true);` },
    { name: "question: the Block press is said as closed", file: RULE, find: `if (deps.up()?.askerApp === app) return ends("blocked");`, put: `if (deps.up()?.askerApp === app) return ends("closed");` },
    { name: "question: a blocked app's request is put up all the same", file: RULE, find: `                return deps.undecided(asked, notShownHow(ruling.does));\n            }\n            if (ruling.does !== "no")`, put: `                return deps.show(asked);\n            }\n            if (ruling.does !== "no")` },
    { name: "question: a blocked app's request is said as busy", file: RULE, find: `(does === "blocked" ? "blocked" : does === "busy"`, put: `(does === "blocked" ? "busy" : does === "busy"` },
    { name: "question: busy is said as cannot-show", file: RULE, find: `does === "busy" ? "busy" : "cannot-show")`, put: `does === "busy" ? "cannot-show" : "cannot-show")` },
    { name: "question: the bar offers to block an app at its first question", file: RULE, find: "            if (ruling.offer) offer = { askerApp: asked.askerApp };\n", put: "            offer = { askerApp: asked.askerApp };\n" },
    // ---- the person leaves the page that asked ----
    { name: "question: a question stays up when the app that asked leaves the front", file: RULE, find: `            if (!up || up.askerApp === front) return;\n            ends("closed");\n`, put: `            if (!up || up.askerApp === front) return;\n` },
    { name: "question: a question whose asker left the front ends and its page is told nothing", file: RULE, find: `            if (!up || up.askerApp === front) return;\n            ends("closed");\n`, put: `            if (!up || up.askerApp === front) return;\n            ends(undefined);\n` },
    { name: "question: a question ends when the person goes to another app, and stays up over the dock's own screen", file: RULE, find: `            if (!up || up.askerApp === front) return;\n            ends("closed");\n`, put: `            if (!up || up.askerApp === front || front === undefined) return;\n            ends("closed");\n` },
    { name: "question: back from the dock's own screen the app's next question is offered a block", file: RULE, find: `            if (front === undefined) askedAt.clear();\n        },\n        listRead`, put: `        },\n        listRead` },
    // ---- a blocked app is not silent ----
    { name: "question: nothing is said when a blocked app asks", file: RULE, find: `                    blocked = { askerApp: asked.askerApp, last: at };\n`, put: "" },
    { name: "question: the line over a blocked app is said again at a later request", file: RULE, find: `                    toldBlocked.add(asked.askerApp);\n`, put: "" },
    { name: "question: a press elsewhere leaves the line over a blocked app", file: RULE, find: `            if (!blocked) return;\n            blocked = undefined;\n`, put: `            if (!blocked) return;\n` },
    { name: "question: Allow again leaves the line over the app", file: RULE, find: `            if (blocked?.askerApp === app) blocked = undefined;\n`, put: "" },
    { name: "question: Allow again on the line writes nothing", file: RULE, find: `            deps.putAsks(asksAllowing(deps.asks(), app));\n            if (blocked`, put: `            if (blocked` },
    { name: "question: Allow again on the line is the filled press", file: DRAWN, find: `el("button", { class: "press quiet", type: "button", "data-do": "asks-allow", "data-app": asker.app }`, put: `el("button", { class: "press", type: "button", "data-do": "asks-allow", "data-app": asker.app }` },
    { name: "question: the line names a blocked app by its listing's name first", file: WORDS, find: "${namedApp(asker.app, asker.name)} is blocked from making requests.", put: "${asker.name} (@${asker.app}) is blocked from making requests." },
    { name: "question: a phone's line over a blocked app is the long sentence", file: WORDS, find: "said: narrow ? `@${asker.app} is blocked.` : ", put: "said: " },
    { name: "question: the line's press does not say Allow again", file: WORDS, find: "    allow: blockWords(asker).allow,\n});", put: "    allow: blockWords(asker).block,\n});" },
    // ---- the dummy-hooks page's own ----
    { name: "question: an error is thrown whenever the dummy-hooks page's question is drawn", file: MOCK, find: "            if (!on || !stage) return;\n            asker = long", put: `            if (!on || !stage) return;\n            queueMicrotask(() => {\n                throw new Error("planted");\n            });\n            asker = long` },
];
