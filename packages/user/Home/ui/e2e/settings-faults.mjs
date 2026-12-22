// SETTINGS, "GENERAL", AND STARTING WITH NEW SETTINGS, WITH FAULTS PLANTED: which checks of the walk of the
// dummy-hooks page (settings-mock.mjs) does each fault turn red, and is there a fault for every check? How it is
// run, and what it says: mock-faults.mjs.
//
//   node e2e/settings-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/** The rows and their words, the press and Home's question, the settings as the page keeps them, the dummy-hooks page, its hooks, Home's style sheet. */
const ROWS = "src/settings-rows.ts";
const ANEW = "src/settings-anew.ts";
const KEPT = "src/settings-kept.ts";
const MOCK = "src/launcher-mock.tsx";
const DUMMY = "src/hooks-dummy.ts";
const DOCK = "src/dock.css";
const ANSWERS = `el("button", { class: "press quiet", type: "button", "data-do": ANEW_NO, autofocus: "" }, ANEW_WORDS.no), el("button", { class: "press", type: "button", "data-do": ANEW_YES }, ANEW_WORDS.press)`;
/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- how things look, in each state of the file ----
    { name: "the three choices stand in another order", file: ROWS, find: `[["dark", "Dark"], ["auto", "Auto"], ["light", "Light"]]`, put: `[["auto", "Auto"], ["dark", "Dark"], ["light", "Light"]]` },
    { name: "a look that was never chosen shows as Dark", file: ROWS, find: `settings?.appearance ?? "auto"`, put: `settings?.appearance ?? "dark"` },
    { name: "a choice that was kept is said all the same", file: MOCK, find: `settingsSaid = set.ok ? undefined : (settingsOff() ?? notChanged({ kind: "not-saved", refused: set.refused }));`, put: `settingsSaid = settingsOff() ?? "Kept.";` },
    { name: "what is said of a change that was outrun is cut short", file: KEPT, find: `times this was written. Nothing was written: choose again.`, put: `times this was written.` },
    { name: "Settings is not drawn again when the settings say otherwise", file: MOCK, find: `    drawSettingsSaid();\n    settingsUi.draw();\n};\n/** The settings are opened over the sample's file`, put: `    drawSettingsSaid();\n};\n/** The settings are opened over the sample's file` },
    { name: "the corner's line is never taken away", file: MOCK, find: `line.hidden = settingsSaid === undefined;`, put: `line.hidden = false;` },
    { name: "a choice that is off does not name the reason", file: ROWS, find: `{ disabled: "", "aria-describedby": SETTINGS_OFF }`, put: `{ disabled: "" }` },
    { name: "the reason is not drawn", file: ROWS, find: `(off === undefined ? [] : [el("p", { class: "said", id: SETTINGS_OFF, role: "status" }, off)])`, put: `(off === undefined ? [] : [])` },
    { name: "the reason for a later version's settings says less", file: KEPT, find: `and this version cannot change them without losing what it does not know.`, put: `and this version cannot change them.` },
    { name: "the reason for what is no record says less", file: KEPT, find: ` It is left as it is: nothing is shown and nothing is written.\``, put: `\`` },
    // ---- starting with new settings ----
    { name: "the press to start anew is drawn whatever the file holds", file: MOCK, find: `...anewRow(el, !!settings?.anewOffered, anew.busy)`, put: `...anewRow(el, true, anew.busy)` },
    { name: "starting anew is offered over a newer version's file", file: KEPT, find: `return settingsAnewOffered(opened.state);`, put: `return opened.state.kind === "refused";` },
    { name: "the press says it is starting while it is not", file: ROWS, find: `busy ? ANEW_WORDS.starting : ANEW_WORDS.press)] : [];`, put: `busy ? ANEW_WORDS.press : ANEW_WORDS.starting)] : [];` },
    { name: "the question is not over everything", file: ANEW, find: `question.showModal();`, put: `question.show();` },
    { name: "the question is not named by its title", file: ROWS, find: "{ id: ANEW_ASK, \"aria-labelledby\": `${ANEW_ASK}-title` }", put: `{ id: ANEW_ASK }` },
    { name: "the question's title says something else", file: ROWS, find: `title: "Start with new settings?",`, put: `title: "Start anew?",` },
    { name: "one thing the settings hold is not listed", file: ROWS, find: `, "Hosts you did not allow"],`, put: `],` },
    { name: "the things that go are squeezed onto several lines", file: DOCK, find: `#settings-anew-ask ul { margin: 0 0 10px; padding-left: 20px; }`, put: `#settings-anew-ask ul { margin: 0 0 10px; padding-left: 20px; }\n#settings-anew-ask li { width: 90px; }` },
    { name: "what stays is not said", file: ROWS, find: `        el("p", { class: "stays" }, ANEW_WORDS.stays),\n`, put: "" },
    { name: "both answers are drawn as the primary one", file: ROWS, find: `{ class: "press quiet", type: "button", "data-do": ANEW_NO, autofocus: "" }`, put: `{ class: "press", type: "button", "data-do": ANEW_NO, autofocus: "" }` },
    { name: "the keyboard is on the press that starts anew when the question comes", file: ROWS, find: ANSWERS, put: `el("button", { class: "press quiet", type: "button", "data-do": ANEW_NO }, ANEW_WORDS.no), el("button", { class: "press", type: "button", "data-do": ANEW_YES, autofocus: "" }, ANEW_WORDS.press)` },
    { name: "the question's answers stand one under the other", file: DOCK, find: `#settings-anew-ask .answers { display: flex; flex-wrap: wrap;`, put: `#settings-anew-ask .answers { display: flex; flex-direction: column;` },
    { name: "the question is wider than a phone", file: DOCK, find: `body[data-width="narrow"] #settings-anew-ask { width: calc(100vw - 24px);`, put: `body[data-width="narrow"] #settings-anew-ask { width: 520px; max-width: none;` },
    { name: "the question is white in the dark", file: DOCK, find: `border-radius: 14px; background: var(--bar); color: var(--text); box-shadow: var(--shadow); font-size: 14px; }`, put: `border-radius: 14px; background: #fff; color: #000; box-shadow: var(--shadow); font-size: 14px; }` },
    { name: "the question is grey in the light", file: DOCK, find: `--bar: #ffffff;`, put: `--bar: #f0f0f0;` },
    { name: "the light page has another ground", file: DOCK, find: `--bg: #f4f5f8;`, put: `--bg: #e4e5e8;` },
    { name: "the dark page has another ground", file: DOCK, find: `--bg: #0b0d12;`, put: `--bg: #1b1d22;` },
    { name: "the write is begun before the person answered", file: ANEW, find: `                yes = await at.ask();`, put: `                void mine.anew().catch(() => undefined);\n                yes = await at.ask();` },
    { name: "Cancel answers yes", file: ANEW, find: `yes = pressed === ANEW_YES;`, put: `yes = true;` },
    { name: "Escape is heard by the page under the question", file: ANEW, find: `if ((event as KeyboardEvent).key === "Escape") event.stopPropagation();`, put: `` },
    { name: "the question stays in the page once it is answered", file: ANEW, find: `            question.remove();\n`, put: "" },
    { name: "the question stays in the page after a yes", file: ANEW, find: `            question.remove();\n`, put: `            if (!yes) question.remove();\n` },
    { name: "each write of the settings is sent twice", file: MOCK, find: `                const wrote = await hooks.settingsWriteIf(bytes, was);`, put: `                await hooks.settingsWriteIf(bytes, was);\n                const wrote = await hooks.settingsWriteIf(bytes, was);` },
    { name: "the line about somebody else's write is said after every write", file: ANEW, find: `at.say(did === "changed" ? ANEW_WORDS.changed : undefined);`, put: `at.say(ANEW_WORDS.changed);` },
    { name: "what is said where somebody wrote meanwhile is cut short", file: ROWS, find: `so nothing was started anew. They are shown as they are.",`, put: `so nothing was started anew.",` },
    { name: "what is said where the write was not taken does not say why", file: ROWS, find: "failed: (why: string) => `New settings were not started: ${why}`,", put: "failed: (why: string) => `New settings were not started${why ? \".\" : \"\"}`," },
    { name: "the other writer writes the old file again, not settings of its own", file: DUMMY, find: `writtenElsewhere(outrunWith ?? data.settingsFile.bytes);`, put: `writtenElsewhere(data.settingsFile.bytes);` },
    // ---- every part ----
    { name: "the page asks for a picture of somewhere else", file: MOCK, find: `const openSettings = () => {\n    settingsCopy = null;`, put: `const openSettings = () => {\n    new Image().src = "http://outside.invalid/planted.png";\n    settingsCopy = null;` },
    { name: "something is thrown in the page", file: MOCK, find: `const openSettings = () => {\n    settingsCopy = null;`, put: `const openSettings = () => {\n    window.setTimeout(() => {\n        throw new Error("planted");\n    }, 0);\n    settingsCopy = null;` },
];

await faultRun({ faults: FAULTS, walk: "settings-mock.mjs", me: "settings-faults.mjs", scratchName: "settings-faults" });
