// SETTINGS, "GENERAL", STARTING WITH NEW SETTINGS, AND WHAT HOME DOES OUTSIDE SETTINGS WHERE THEY CANNOT BE CHANGED,
// WITH FAULTS PLANTED: which checks of the walk of the dummy-hooks page (settings-mock.mjs) does each fault turn red,
// and is there a fault for every check? How it is run, and what it says: mock-faults.mjs.
//
//   node e2e/settings-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/**
 * The rows and their words, the press and Home's question, the settings as the page keeps them, the dummy-hooks page,
 * its hooks, Home's style sheet; the launcher, its style sheet and its times, the bar's question and offer, and the
 * mock's pictures of them.
 */
const ROWS = "src/settings-rows.ts";
const ANEW = "src/settings-anew.ts";
const KEPT = "src/settings-kept.ts";
const MOCK = "src/launcher-mock.tsx";
const DUMMY = "src/hooks-dummy.ts";
const DOCK = "src/dock.css";
const LAUNCHER = "src/launcher.tsx";
const LCSS = "src/launcher.css";
/** The launcher's times. */
const TIMES = "src/launcher-geometry.ts";
const APPROVALS = "src/approvals.ts";
const AMOCK = "src/approvals-mock.ts";
/** The launcher, where the layout stops being keepable while it is arranged: what it sets, and the two lines before it. */
const ENDED = `set({ mode: "normal", air: null, gone: null, ask: null, base: next.kept ?? L.blank(), said: !view.folder });`;
const LET_GO = `                    dirty = false;\n                    ${ENDED}`;
const TRIED = `        if (props.fixed) return view.folder ? undefined : set({ said: true });\n`;
const AFTER_BLOCK = `#bar #block-offer b { font-weight: 600; }`;
const ANSWERS = `el("button", { class: "press quiet", type: "button", "data-do": ANEW_NO, autofocus: "" }, ANEW_WORDS.no), el("button", { class: "press", type: "button", "data-do": ANEW_YES }, ANEW_WORDS.press)`;
/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- how things look, in each state of the file ----
    { name: "the three choices stand in another order", file: ROWS, find: `[["dark", "Dark"], ["auto", "Auto"], ["light", "Light"]]`, put: `[["auto", "Auto"], ["dark", "Dark"], ["light", "Light"]]` },
    { name: "a look that was never chosen shows as Dark", file: ROWS, find: `settings?.appearance ?? "auto"`, put: `settings?.appearance ?? "dark"` },
    { name: "a choice that was kept is said all the same", file: MOCK, find: `settingsSaid = set.ok ? undefined : (settingsOff() ?? notChanged({ kind: "not-saved", refused: set.refused }));`, put: `settingsSaid = settingsOff() ?? "Kept.";` },
    { name: "what is said of a change that was outrun is cut short", file: KEPT, find: `times this was written. Nothing was written: choose again.`, put: `times this was written.` },
    { name: "Settings is not drawn again when the settings say otherwise", file: MOCK, find: `    drawSettingsSaid();\n    settingsUi.draw();\n    // (Whether they can be changed turned`, put: `    drawSettingsSaid();\n    // (Whether they can be changed turned` },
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
    // ---- the home screen where the settings cannot be changed ----
    { name: "the line that says why is up before anybody tried to arrange", file: LAUNCHER, find: `{view.said && !open ? fixedLine("lx-fixed") : null}`, put: `{!open ? fixedLine("lx-fixed") : null}` },
    { name: "a long press starts arranging all the same", file: LAUNCHER, find: TRIED, put: `` },
    { name: "the launcher is never told that the layout cannot be kept", file: MOCK, find: `        ...(off ? { fixed: { why: off.arrange, go: off.go, onGo: () => (([view, section] = ["settings", "general"]), draw()) } } : {}),\n`, put: `` },
    { name: "the home screen is not drawn again when the settings turn", file: MOCK, find: `    if (settingsOff() !== settingsOffDrawn) {\n        settingsOffDrawn = settingsOff();\n        draw();\n    }\n`, put: `` },
    { name: "the line over the home screen does not say why", file: KEPT, find: "arrange: `Arranging is off: ${why}.`,", put: `arrange: "Arranging is off.",` },
    { name: "the two short reasons are the wrong way round", file: KEPT, find: `state.kind === "later" ? "a newer version wrote your settings" : state.kind === "refused" ? "your settings cannot be read" : undefined;`, put: `state.kind === "later" ? "your settings cannot be read" : state.kind === "refused" ? "a newer version wrote your settings" : undefined;` },
    { name: "a folder's line is drawn while no folder is open", file: LAUNCHER, find: `{open ? fixedLine("folder-fixed") : null}`, put: `{fixedLine("folder-fixed")}` },
    { name: "the line's box is too narrow for its words", file: LCSS, find: `left: 12px; right: 12px; bottom: 48px; width: fit-content; margin: 0 auto;`, put: `left: 12px; right: 12px; bottom: 48px; width: 240px; margin: 0 auto;` },
    { name: "the line's press reads something else", file: KEPT, find: `go: "Settings",`, put: `go: "Open",` },
    { name: "the line has no press", file: LAUNCHER, find: `                <button className="press quiet lx-fixed-go" type="button">\n                    {fixed.go}\n                </button>\n`, put: `` },
    { name: "the line comes at the touch, not with the long press", file: LAUNCHER, find: `        if (view.mode !== "edit") {\n            press.timer = window.setTimeout(() => {`, put: `        if (props.fixed && slot) enterEdit();\n        if (view.mode !== "edit") {\n            press.timer = window.setTimeout(() => {` },
    { name: "a press as short as a tap counts as a long press", file: TIMES, find: `{ long: 500,`, put: `{ long: 40,` },
    { name: "the lines that say why are not shown", file: LCSS, find: `#launcher .lx-fixed { display: flex;`, put: `#launcher .lx-fixed { display: none;` },
    { name: "the line over the home screen stands below the window's edge", file: LCSS, find: `#launcher #lx-fixed > span { white-space: nowrap; }`, put: `#launcher #lx-fixed > span { white-space: nowrap; }\n#launcher #lx-fixed { transform: translateY(160px); }` },
    { name: "the line under a folder's name stands outside the window", file: LCSS, find: `#launcher #folder-fixed { flex: none;`, put: `#launcher #folder-fixed { position: fixed; top: -80px; flex: none;` },
    { name: "the long press that says why is also a press on the icon", file: LAUNCHER, find: `        if (swallow) {\n            swallow = false;\n            event.preventDefault();\n            return;\n        }`, put: `        if (swallow && !props.fixed) {\n            swallow = false;\n            event.preventDefault();\n            return;\n        }` },
    { name: "a press elsewhere leaves the line up", file: LAUNCHER, find: `        if (view.said && !target.closest(".lx-fixed")) set({ said: false });\n`, put: `` },
    { name: "the mouse's second button says nothing", file: LAUNCHER, find: `        event.preventDefault();\n        enterEdit();\n    };\n    const onClick`, put: `        event.preventDefault();\n        if (!props.fixed) enterEdit();\n    };\n    const onClick` },
    { name: "Escape leaves the line up", file: LAUNCHER, find: `        else if (view.said) set({ said: false });\n`, put: `` },
    { name: "the Space bar says nothing", file: LAUNCHER, find: `        const key = icon.dataset.key;\n        enterEdit();`, put: `        const key = icon.dataset.key;\n        if (!props.fixed) enterEdit();` },
    { name: "a folder does not open where the layout cannot be kept", file: LAUNCHER, find: `            if (isFolderKey(key)) openFolder(key);`, put: `            if (isFolderKey(key) && !props.fixed) openFolder(key);` },
    { name: "a folder's name can be typed in all the same", file: LAUNCHER, find: `disabled={Boolean(fixed)} aria-describedby`, put: `disabled={false} aria-describedby` },
    { name: "a folder's name does not name the reason", file: LAUNCHER, find: ` aria-describedby={fixed ? "folder-fixed-why" : undefined} />`, put: ` />` },
    { name: "no line stands under a folder's name", file: LAUNCHER, find: `{open ? fixedLine("folder-fixed") : null}`, put: `{null}` },
    { name: "in an open folder arranging starts", file: LAUNCHER, find: TRIED, put: `        if (props.fixed && !view.folder) return set({ said: true });\n` },
    { name: "tried in an open folder, the line comes over the screen when the folder closes", file: LAUNCHER, find: TRIED, put: `        if (props.fixed) return set({ said: true });\n` },
    { name: "the line's press leads to Settings, but not to General", file: MOCK, find: `onGo: () => (([view, section] = ["settings", "general"]), draw())`, put: `onGo: () => (([view, section] = ["settings", "apps"]), draw())` },
    { name: "the line's press does nothing", file: LAUNCHER, find: `            return props.fixed?.onGo();`, put: `            return;` },
    { name: "the line is still up when the person comes back", file: LAUNCHER, find: `        if (target.closest(".lx-fixed-go")) {\n            set({ said: false });\n`, put: `        if (target.closest(".lx-fixed-go")) {\n` },
    { name: "a layout that could not be kept once cannot be arranged for good", file: LAUNCHER, find: `            props = next;\n            quiet = true;`, put: `            props = { ...next, fixed: next.fixed ?? was.fixed };\n            quiet = true;` },
    // ---- the file is written from elsewhere while the home screen is arranged ----
    { name: "arranging goes on where the layout cannot be kept any more", file: LAUNCHER, find: ENDED, put: ENDED.replace(`mode: "normal", `, ``) },
    { name: "the question about removing an app stays up", file: LAUNCHER, find: ENDED, put: ENDED.replace(`ask: null, `, ``) },
    { name: "what was arranged and not kept stays on the screen", file: LAUNCHER, find: ENDED, put: ENDED.replace(`base: next.kept ?? L.blank(), `, ``) },
    { name: "what was arranged is handed to be kept all the same", file: LAUNCHER, find: LET_GO, put: LET_GO.replace(`dirty = false;`, `keep();`) },
    { name: "no line comes where arranging was ended", file: LAUNCHER, find: ENDED, put: ENDED.replace(`said: !view.folder`, `said: false`) },
    { name: "a line that was up is up again, untried, when the layout cannot be kept once more", file: LAUNCHER, find: `                if (!next.fixed && view.said) set({ said: false });\n`, put: `` },
    { name: "the copy of an icon in the air stays on the screen", file: LAUNCHER, find: `                if (next.fixed && !was.fixed && (view.mode === "edit" || dirty)) {\n                    endFlight()?.ghost.remove();\n`, put: `                if (next.fixed && !was.fixed && (view.mode === "edit" || dirty)) {\n` },
    { name: "an icon in the air is still held when arranging ends", file: LAUNCHER, find: ENDED, put: ENDED.replace(`air: null, gone: null, `, ``) },
    { name: "a name that was typed and not kept stays in the field", file: LAUNCHER, find: `                    settleName();\n                }\n                if (!next.fixed && view.said)`, put: `                }\n                if (!next.fixed && view.said)` },
    { name: "the line comes over the screen though it stands in the open folder", file: LAUNCHER, find: ENDED, put: ENDED.replace(`said: !view.folder`, `said: true`) },
    // ---- the bar where the settings cannot be changed ----
    { name: "the question says a Don't allow is not kept where it is", file: AMOCK, find: `word === "host-ask-unkept" ? later?.deny : undefined`, put: `later?.deny` },
    { name: "the question's line about a Don't allow does not say why", file: KEPT, find: "deny: `“Don't allow” will not be remembered: ${why}.`,", put: "deny: `“Don't allow” will not be remembered.`," },
    { name: "that line stands above what allowing means", file: APPROVALS, find: "            el(\"small\", { id: \"host-means\" }, `${ALLOWING_MEANS} ${HOST_WORDS.kept}`),\n            ...(unkept === undefined ? [] : [el(\"small\", { id: \"host-unkept\" }, unkept)]),\n", put: "            ...(unkept === undefined ? [] : [el(\"small\", { id: \"host-unkept\" }, unkept)]),\n            el(\"small\", { id: \"host-means\" }, `${ALLOWING_MEANS} ${HOST_WORDS.kept}`),\n" },
    { name: "that line is not shown", file: DOCK, find: `#bar #host-unkept { display: block;`, put: `#bar #host-unkept { display: none;` },
    { name: "where a Don't allow is not kept there is none to press", file: APPROVALS, find: `        el("button", { class: "press quiet", type: "button", "data-do": HOST_NO, ...hold }, HOST_WORDS.deny),\n`, put: `        ...(unkept === undefined ? [el("button", { class: "press quiet", type: "button", "data-do": HOST_NO, ...hold }, HOST_WORDS.deny)] : []),\n` },
    { name: "that line runs out of a phone's window", file: DOCK, find: AFTER_BLOCK, put: `${AFTER_BLOCK}\n#bar #host-unkept { white-space: nowrap; }` },
    { name: "no block is offered wherever the bar would offer one", file: AMOCK, find: `const off = word === "block-offer-off" && none ? { ...none.block, go: none.go } : undefined;`, put: `const off = none ? { ...none.block, go: none.go } : undefined;` },
    { name: "a phone is given a wide window's words in the bar, and a wide window a phone's", file: AMOCK, find: `document.body.dataset.width === "narrow", off)`, put: `document.body.dataset.width !== "narrow", off)` },
    { name: "where no block is kept the bar does not say why", file: KEPT, find: "then: `${why}.` },", put: `then: "" },` },
    { name: "where no block is kept the bar's line is not said to a screen reader", file: APPROVALS, find: `...(off ? { role: "status" } : {}) }`, put: `}` },
    { name: "where no block is kept Block is still there to press", file: APPROVALS, find: `off ? el("button", { class: "press", type: "button", "data-do": BLOCK_GO }, off.go) : el(`, put: `off && !off.go ? el("button", { class: "press", type: "button", "data-do": BLOCK_GO }, off.go) : el(` },
    { name: "the bar's press that leads to Settings is pushed out of the window", file: DOCK, find: AFTER_BLOCK, put: `${AFTER_BLOCK}\n#bar [data-do="block-go"] { position: relative; left: 900px; }` },
    // ---- every part ----
    { name: "the page asks for a picture of somewhere else", file: MOCK, find: `const openSettings = () => {\n    settingsCopy = null;`, put: `const openSettings = () => {\n    new Image().src = "http://outside.invalid/planted.png";\n    settingsCopy = null;` },
    { name: "something is thrown in the page", file: MOCK, find: `const openSettings = () => {\n    settingsCopy = null;`, put: `const openSettings = () => {\n    window.setTimeout(() => {\n        throw new Error("planted");\n    }, 0);\n    settingsCopy = null;` },
];

await faultRun({ faults: FAULTS, walk: "settings-mock.mjs", me: "settings-faults.mjs", scratchName: "settings-faults" });
