// HOME'S SIDE OF THE RECORD OF WHAT THIS BROWSER SENT (the question, the switch "Can see your activity", the notice of
// a transaction that this browser did not send, what was applied while Home was closed, and what the supervisor is
// told the person has seen), WITH FAULTS PLANTED: which checks of the walk of the dummy-hooks page
// (signed-mock.mjs) does each fault turn red, and is there a fault for every check? How it is run, and what it says:
// mock-faults.mjs.
//
//   node e2e/signed-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/** The question's view and the notice, their style sheet, the rules, the rows of Settings, and the sheets' turns. */
const TSX = "src/signed.tsx";
const CSS = "src/signed.css";
const CORE = "src/signed-core.ts";
const ROWS = "src/signed-settings.ts";
const TURNS = "src/sheet-turns.ts";
/** The other sheet and the list of notices (this piece's line is the first in it), and the other switches' rows. */
const BG = "src/background.tsx";
const BGCSS = "src/background.css";
const BGROWS = "src/background-settings.ts";
/** Home's own style sheet: the rows of Settings, and every press, are drawn with it. */
const DOCK = "src/dock.css";
/** The dummy-hooks page's own: what it hands the sheet, the rows and the notice. And the dummy that answers as the supervisor does. */
const MOCK = "src/launcher-mock.tsx";
const DUMMY = "src/hooks-dummy.ts";

const THROW = `queueMicrotask(() => {\n            throw new Error("planted");\n        });\n`;
/** The sheet waits its turn (signed.tsx), and the other sheet does (background.tsx). */
const COVERED = "const covered = props.covered === true || (up !== undefined && props.turns !== undefined && !props.turns.mine(SIGNED_SHEET, whichOf(up)));";
const BG_COVERED = "const covered = props.covered === true || (up !== undefined && props.turns !== undefined && !props.turns.mine(BACKGROUND_SHEET, whichOf(up)));";
const MINE = "for (const [other, its] of first) if (other !== sheet && (came.get(key(other, its)) ?? 0) < at) return false;";
const DESCRIBED = `aria-describedby={refused ? "signed-ask-refused" : "signed-ask-asks signed-ask-all signed-ask-change"}>`;
const X_OF_LINE = `<button className="ask-x" type="button" aria-label={SIGNED_WORDS.close} onClick={() => notices.close()}>`;
const HEARD_ONCE = "if (event.account !== account || ids.has(event.id)) return;";
const READS_NEWEST = "(line.allowed && (!best || line.at > best.at) ? line : best)";
const ROW_WORDS = `also ? el("div", {}, SIGNED_WORDS.switch) : el("div", {}, name, el("small", {}, SIGNED_WORDS.switch)),`;
const ROWS_HEAD = `    const head = () => [el("div", { class: "rule" }), el("div", { class: "head" }, el("span", {}, SIGNED_NAME))];\n`;
const REFUSED_ROW = `    return refused ? [made, el("p", { class: "said", id: "signed-refused", role: "alert" }, \`\${SIGNED_WORDS.notKept(name)} \${SIGNED_WORDS.whySwitch[refused.why]}\`)] : [made];\n`;
const FAILED_SAID = `            el("p", { class: "said", id: "signed-failed", role: "alert" }, said.failed.why ? \`\${SIGNED_WORDS.notRead} \${SIGNED_WORDS.whySwitch[said.failed.why]}\` : SIGNED_WORDS.notRead),\n`;
const NOTICE_GROUND = "border: 1px solid var(--line); border-radius: 12px; background: var(--bar); color: var(--text);";
const SHEET_GROUND = "padding: 16px 14px 0; background: var(--bar); color: var(--text);";
const HELD = "#signed-ask .row .press { animation: signed-held 1.25s steps(1, end); }";
const RAISED = "const seen = signedNotices(hooks, account, (sentence) => void raiseOnDevice(typeof Notification === \"undefined\" ? undefined : Notification, account, sentence));";
/** Whether the person can see the notice's line, as the view says it (signed.tsx); and what the notice does when its line has been in view (signed-core.ts). */
const IN_VIEW = `const say = () => notices.seen(within && document.visibilityState === "visible" && !drawn.closest("[inert]"));`;
const HELD_SEEN = "            shown(these);\n            hold();\n        }, SIGNED_HOLD_MS);\n";
const SAYS = "        void hooks.signedTold(owed.splice(0, TOLD_MAX)).then(after, after);\n";
const MISSED_JOIN = "                    if (mine !== starts || stopped || !said.ok) return;\n";
/** Home's reader of the frame's notice reads the account by the account's rule (signed-wire.ts). */
const WIRE = "src/signed-wire.ts";

/** The apps' lines in the list of notices, as background.tsx writes them. */
const APPS_LINES = `            {lines.map((line) => {
                const app = props.app(line.app);
                return (
                    <article className="bg-notice" key={line.app} data-app={line.app}>
                        <Mark app={{ app: line.app, name: app.label ?? app.name, about: "", icon: app.icon }} />
                        <div className="grow">
                            <b className="bg-notice-what">{BACKGROUND_WORDS.acted(app.name, line.count)}</b>
                            <small className="bg-notice-facts">{noticeFacts(line, props.capacity(), timeOf).join(" · ")}</small>
                            {line.last.words ? <blockquote className="app-said">{line.last.words}</blockquote> : null}
                        </div>
                        <button className="ask-x" type="button" aria-label={BACKGROUND_WORDS.close} onClick={() => notices.close(line.app)}>
                            ×
                        </button>
                    </article>
                );
            })}
`;
/** The answer kept across a load of Home's page (signed-kept.ts), and where the sheet hears the supervisor through it. */
const KEPT = "src/signed-kept.ts";
const KEPT_HEARD = "const kept = keptAnswers(hooks, { account, store: tabStore(), clock: () => Date.now() });";
const TAB_STORE = "        return window.sessionStorage;\n";
const KEPT_AT_PRESS = "            write([...read().filter((one) => one.app !== app), kept]);\n            return send(of, kept);\n";
const KEPT_SENT = "hooks.signedAnswer(of, kept.answer, kept.shown_ms).then(";
const KEPT_AGAIN = "                void send(event, kept)\n";
const KEPT_TOOK = "            (said) => {\n                drop(kept);\n                return said;\n            },\n";
/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- the page is left before the supervisor has written the answer ----
    { name: "Home keeps no answer over a load of its page", file: TSX, find: KEPT_HEARD, put: "const kept = hooks;" },
    { name: "the tab's own storage is not used, and nothing is kept", file: TSX, find: TAB_STORE, put: "        return undefined;\n" },
    { name: "an answer is kept for every tab of the browser", file: TSX, find: TAB_STORE, put: "        return window.localStorage;\n" },
    { name: "an answer is kept only once the supervisor has said that it took it", file: KEPT, find: KEPT_AT_PRESS, put: "            return hooks.signedAnswer(of, answer, shown_ms).then((said) => {\n                write([...read().filter((one) => one.app !== app), kept]);\n                return said;\n            });\n" },
    { name: "the kept answer is given as if the question had been in view no time", file: KEPT, find: KEPT_SENT, put: "hooks.signedAnswer(of, kept.answer, 0).then(" },
    { name: "a kept yes is given as a no", file: KEPT, find: KEPT_SENT, put: `hooks.signedAnswer(of, "deny", kept.shown_ms).then(` },
    { name: "where the page was loaded again, a kept yes is given as a no", file: KEPT, find: KEPT_AGAIN, put: `                void send(event, { ...kept, answer: "deny" })\n` },
    { name: "where the page was loaded again, the kept answer is given with a longer time in view than it had", file: KEPT, find: KEPT_AGAIN, put: "                void send(event, { ...kept, shown_ms: kept.shown_ms + 1000 })\n" },
    { name: "the sample's supervisor, given a yes, writes a line that says no", file: DUMMY, find: `                writeLine(up.app, answer === "allow");\n`, put: "                writeLine(up.app, false);\n" },
    { name: "the supervisor's word on a kept answer does not end it", file: KEPT, find: KEPT_TOOK, put: "            (said) => said,\n" },
    // (A press is heard by the page where it was aimed, on what it was aimed at: heard-press.mjs.)
    { name: "the sheet's dimmed ground lets a press through to the icon under it", file: CSS, find: "#signed-ask { --signed-w: 520px; position: absolute; top: 0;", put: "#signed-ask > * { pointer-events: auto; } #signed-ask { pointer-events: none; --signed-w: 520px; position: absolute; top: 0;" },
    { name: "the notice's words take no press: it goes to what is under them", file: CSS, find: "#signed-ask { --signed-w: 520px; position: absolute; top: 0;", put: "#signed-elsewhere .bg-notice-what { pointer-events: none; } #signed-ask { --signed-w: 520px; position: absolute; top: 0;" },
    // ---- where the sheet is, and what it says ----
    { name: "the sheet stands over the bar", file: CSS, find: "#signed-ask { --signed-w: 520px; position: absolute; top: 0;", put: "#signed-ask { --signed-w: 520px; position: absolute; top: calc(-1 * var(--bar-h));" },
    { name: "the sheet hangs loose under the bar", file: CSS, find: "justify-content: flex-start; padding: 0 16px 16px;", put: "justify-content: flex-start; padding: 12px 16px 16px;" },
    { name: "the sheet stays at the page's top, however far the page is scrolled", file: CSS, find: ".signed-ask-root { position: sticky;", put: ".signed-ask-root { position: relative;" },
    { name: "the dimmed ground is only as tall as the sheet's words", file: CSS, find: "height: var(--signed-stage-h, 100%); display: flex;", put: "height: auto; display: flex;" },
    { name: "the title names the app by its listing's name", file: TSX, find: "{SIGNED_WORDS.title(up.app)}", put: "{SIGNED_WORDS.title(app.label ?? up.app)}" },
    { name: "the title bar has no mark of the app", file: TSX, find: `                <Mark app={{ app: up.app, name: app.label ?? up.app, about: "", icon: app.icon }} />\n`, put: "" },
    { name: "Home's sentence names Home, not the app", file: TSX, find: "{SIGNED_WORDS.asks(app.name)}", put: `{SIGNED_WORDS.asks("Home")}` },
    { name: "the sheet names the app by its listing's name alone", file: MOCK, find: "{ app: (app) => ({ name: named(app), label: nameOf(app) }), under: under(\"signed\") }", put: `{ app: (app) => ({ name: nameOf(app), label: nameOf(app) }), under: under("signed") }` },
    { name: "Home does not say that it is all or none", file: TSX, find: `                    <p id="signed-ask-all">{SIGNED_WORDS.all}</p>\n`, put: "" },
    { name: "Home does not say where this is changed", file: TSX, find: `                    <p id="signed-ask-change">{SIGNED_WORDS.change(signedWay())}</p>\n`, put: "" },
    { name: "the way to the switch ends at another section", file: CORE, find: `SECTIONS.find((section) => section.id === BACKGROUND_SECTION)?.name ?? ""`, put: "SECTIONS[0].name" },
    { name: "the page calls the frame the switch is in by another name than the sheet did", file: MOCK, find: `el("b", {}, "Settings")]`, put: `el("b", {}, "Preferences")]` },
    { name: "something the app would say stands in the sheet", file: TSX, find: `                    <p id="signed-ask-all">{SIGNED_WORDS.all}</p>\n`, put: `                    <p id="signed-ask-all">{SIGNED_WORDS.all}</p>\n                    <blockquote className="app-said">{app.label}</blockquote>\n` },
    { name: `"Not now" is drawn as a primary press too`, file: TSX, find: `<button id="signed-ask-not-now" className="press quiet"`, put: `<button id="signed-ask-not-now" className="press"` },
    // ---- how it looks ----
    { name: "the sheet is dark whatever the device is set to", file: CSS, find: SHEET_GROUND, put: "padding: 16px 14px 0; background: #151923; color: #e8eaf0;" },
    { name: "the sheet is light whatever the device is set to", file: CSS, find: SHEET_GROUND, put: "padding: 16px 14px 0; background: #ffffff; color: #14171f;" },
    { name: "Home's words have the sheet's own colour", file: CSS, find: "#signed-ask-body p { margin: 0; font-size: 15px;", put: "#signed-ask-body p { margin: 0; color: var(--bar); font-size: 15px;" },
    { name: "on a narrow screen the sheet keeps its side margins", file: CSS, find: `body[data-width="narrow"] #signed-ask { padding: 0; }\n`, put: "" },
    { name: "a long title is kept on one line", file: CSS, find: "#signed-ask > header b { display: block; font-size: 15px; line-height: 1.3; overflow-wrap: anywhere; }", put: "#signed-ask > header b { display: block; font-size: 15px; line-height: 1.3; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }" },
    { name: "Home's sentence is kept on one line", file: CSS, find: "line-height: 1.45; overflow-wrap: anywhere; }", put: "line-height: 1.45; white-space: nowrap; }" },
    { name: "on a phone a press is as small as on a desk", file: DOCK, find: `body[data-width="narrow"] .press { min-height: 44px; padding: 10px 16px; }\n`, put: "" },
    { name: "on a phone the × is as small as on a desk", file: CSS, find: `body[data-width="narrow"] #signed-ask .ask-x { width: 44px; height: 44px; }\n`, put: "" },
    { name: "the two answers stand one over the other", file: CSS, find: "#signed-ask .row { position: sticky; bottom: 0; display: flex; flex-wrap: wrap;", put: "#signed-ask .row { position: sticky; bottom: 0; display: grid;" },
    { name: "the sheet slides on a device set to reduce motion", file: CSS, find: "@media (prefers-reduced-motion: reduce) { #signed-ask > header, #signed-ask-body { animation: none; } }", put: "" },
    // ---- the keyboard, and what is under the sheet ----
    { name: "the keyboard is not taken to the sheet", file: TSX, find: "        if (which) head.current?.focus({ preventScroll: true });", put: "        void which;" },
    { name: "the keyboard is not given back when the sheet goes", file: TSX, find: `            if (were?.isConnected && (!has || has === document.body || !has.isConnected || has.closest("#signed-ask"))) were.focus({ preventScroll: true });\n`, put: "            void [were, has];\n" },
    { name: "what is under the sheet is not told to stand back", file: TSX, find: "        under.current(true);\n", put: "" },
    { name: "a press on the dimmed ground closes the sheet", file: TSX, find: DESCRIBED, put: `${DESCRIBED.slice(0, -1)} onClick={(event) => event.target === event.currentTarget && questions.answer("closed")}>` },
    { name: "Escape does not close the sheet", file: TSX, find: `            if (event.key !== "Escape") return;`, put: `            if (event.key !== "Esc") return;` },
    { name: "the × does nothing", file: TSX, find: `aria-label={SIGNED_WORDS.close} onClick={() => questions.answer("closed")}>`, put: `aria-label={SIGNED_WORDS.close} onClick={() => undefined}>` },
    { name: "an error is thrown when a sheet comes up, after it is drawn", file: TSX, find: "        under.current(true);\n", put: `        under.current(true);\n        ${THROW}` },
    // ---- the answers ----
    { name: "closed, the supervisor is told nothing", file: CORE, find: `                if (ask) void hooks.signedAnswer(ask, "deny", shown).catch(() => undefined);\n`, put: "" },
    { name: "the answers are never drawn dim", file: CSS, find: HELD, put: "" },
    { name: "the answers are drawn whole before they are taken", file: CSS, find: HELD, put: "#signed-ask .row .press { animation: signed-held .3s steps(1, end); }" },
    { name: "an answer is taken at once", file: CORE, find: "            if (!ask || shown < SIGNED_HOLD_MS) return false;\n", put: "            if (!ask) return false;\n" },
    { name: "the moment is counted from when the question came, not from when it came into view", file: CORE, find: "            if (!visible || !line[0]) return;\n            hold();\n", put: "            if (!visible || !line[0]) return;\n" },
    { name: "how long the question was in view is not told", file: CORE, find: `.signedAnswer(ask, press === "allow" ? "allow" : "deny", shown)`, put: `.signedAnswer(ask, press === "allow" ? "allow" : "deny", 0)` },
    { name: `"Allow" is said as Not now`, file: TSX, find: `onClick={() => questions.answer("allow")}>`, put: `onClick={() => questions.answer("not-now")}>` },
    { name: `"Not now" is said as Allow`, file: TSX, find: `onClick={() => questions.answer("not-now")}>`, put: `onClick={() => questions.answer("allow")}>` },
    { name: `"Not now" writes the line that gives leave`, file: CORE, find: `.signedAnswer(ask, press === "allow" ? "allow" : "deny", shown)`, put: `.signedAnswer(ask, "allow", shown)` },
    // ---- over, and one sheet at a time ----
    { name: "a question that is over stays up", file: CORE, find: "            for (const entry of line) entry.asks = entry.asks.filter((ask) => !same(ask, event));\n", put: "" },
    { name: "a question that is over is answered as closed", file: CORE, find: "            for (const entry of line) entry.asks = entry.asks.filter((ask) => !same(ask, event));\n", put: `            void hooks.signedAnswer({ ...event, kind: "dock-signed-ask", app: line[0]?.shown.app ?? "" }, "deny", 0);\n            for (const entry of line) entry.asks = entry.asks.filter((ask) => !same(ask, event));\n` },
    { name: "the page's Ends does not end this question", file: MOCK, find: `const reader = document.getElementById("signed-ask") ? dummy.signedAsking[0] : undefined;`, put: `const reader = document.getElementById("no-such") ? dummy.signedAsking[0] : undefined;` },
    { name: "every sheet has its turn at once", file: TURNS, find: MINE, put: "" },
    { name: "the sheet whose question came later goes first", file: TURNS, find: MINE, put: MINE.replace("< at", "> at") },
    { name: "this sheet does not wait its turn", file: TSX, find: COVERED, put: "const covered = props.covered === true;" },
    { name: "the other sheet does not wait its turn", file: BG, find: BG_COVERED, put: "const covered = props.covered === true;" },
    { name: "the page's two sheets do not take turns", file: MOCK, find: `const readSheet = mountSigned($("signed-root"), sheets);`, put: `const readSheet = mountSigned($("signed-root"));` },
    { name: "a question that is done with keeps its place before the others", file: TURNS, find: "        if (was) came.delete(key(sheet, was));\n        if (which) first.set(sheet, which);\n        else first.delete(sheet);\n", put: "        if (which) first.set(sheet, which);\n" },
    // ---- where the line was not written ----
    { name: "an answer the supervisor refused leaves the question as it was", file: CORE, find: `                else if (word.why !== "too-soon") {\n                    entry.refused = word.why;\n                    entry.asks = [];\n                }\n`, put: "" },
    { name: "the sheet says the supervisor's word for why, not Home's sentence", file: TSX, find: "{SIGNED_WORDS.notKept(app.name)} {SIGNED_WORDS.why[refused]}", put: "{SIGNED_WORDS.notKept(app.name)} {refused}" },
    { name: "the sheet says that it was refused, and not for which app", file: TSX, find: "{SIGNED_WORDS.notKept(app.name)} {SIGNED_WORDS.why[refused]}", put: `{SIGNED_WORDS.notKept("")} {SIGNED_WORDS.why[refused]}` },
    { name: "the refusal in the sheet is not announced", file: TSX, find: `<p id="signed-ask-refused" role="alert">`, put: `<p id="signed-ask-refused">` },
    { name: `"Close" is not drawn as the sheet's one press`, file: TSX, find: `<button id="signed-ask-done" className="press" type="button"`, put: `<button id="signed-ask-done" className="press quiet" type="button"` },
    { name: `"Close" is drawn dim for a moment, as an answer is`, file: CSS, find: "#signed-ask .row.done .press { animation: none; }", put: "" },
    { name: "the keyboard is nowhere once the sheet says the line was not written", file: TSX, find: "    }, [which, refused]);", put: "    }, [which]);" },
    { name: `"Close" does nothing`, file: TSX, find: `<button id="signed-ask-done" className="press" type="button" onClick={() => questions.answer("closed")}>`, put: `<button id="signed-ask-done" className="press" type="button" onClick={() => undefined}>` },
    { name: "closing a question whose line was refused tells the supervisor once more", file: CORE, find: "                    entry.refused = word.why;\n                    entry.asks = [];\n", put: "                    entry.refused = word.why;\n" },
    // ---- the switches ----
    { name: "the switches of their own have no group name", file: ROWS, find: ROWS_HEAD, put: `    const head = () => [el("div", { class: "rule" })];\n` },
    { name: "the group is named by the switch's words", file: ROWS, find: `el("span", {}, SIGNED_NAME)`, put: `el("span", {}, SIGNED_WORDS.switch)` },
    { name: "the apps that have only this switch have the group's name and no row", file: ROWS, find: "    return alone.length ? [...head(), ...alone.flatMap((line) => switchOf(el, line, said, app, false))] : [];\n", put: "    return alone.length ? [...head()] : [];\n" },
    { name: "under any app's other switch stands the first line's switch", file: ROWS, find: "        const line = lines.find((one) => one.app === account);\n", put: "        const line = lines[0];\n" },
    { name: "an app with another switch is listed again among those with only this one", file: ROWS, find: "    const alone = lines.filter((line) => !beside.has(line.app));\n", put: "    const alone = lines;\n" },
    { name: "what stands beside an app's other switch is left out", file: BGROWS, find: ", ...(beside?.(row.app, refused !== undefined) ?? [])];", put: "];" },
    { name: "what stands beside is not told that a sentence stands between", file: BGROWS, find: "beside?.(row.app, refused !== undefined)", put: "beside?.(row.app, false)" },
    { name: "with a sentence between, the switch still does not say whose it is", file: ROWS, find: "switchOf(el, line, said, app, !apart)", put: "switchOf(el, line, said, app, true)" },
    { name: "the page hands nothing to stand under an app's other switch", file: MOCK, find: ", signedBeside(el, reads.lines(), reads.said(), readRow)),", put: ")," },
    { name: "the page lists an app that has no line", file: MOCK, find: "...signedRows(el, reads.lines(), reads.said(), readRow,", put: `...signedRows(el, [...reads.lines(), { app: "chat", allowed: false, at: 0 }], reads.said(), readRow,` },
    { name: "the page's rows name an app by its listing's name alone", file: MOCK, find: "const readRow = (app: string) => ({ name: named(app), mark: mark(app, nameOf(app)) });", put: "const readRow = (app: string) => ({ name: nameOf(app), mark: mark(app, nameOf(app)) });" },
    { name: "the switch under another has a second mark", file: ROWS, find: `        also ? el("span", { class: "mark none", "aria-hidden": "true" }) : mark,\n`, put: "        mark,\n" },
    { name: "the empty place of the mark is drawn", file: CSS, find: ".signed-row .mark.none { visibility: hidden; }", put: "" },
    { name: "the switch under another says the app's name again", file: ROWS, find: ROW_WORDS, put: `el("div", {}, name, el("small", {}, SIGNED_WORDS.switch)),` },
    { name: "a switch of its own does not say what it is", file: ROWS, find: ROW_WORDS, put: `also ? el("div", {}, SIGNED_WORDS.switch) : el("div", {}, name),` },
    { name: "a switch is not named for its app", file: ROWS, find: "\"aria-label\": `${name}: ${SIGNED_WORDS.switch}`, ", put: "" },
    { name: "a switch is no switch to whoever cannot see it", file: ROWS, find: `type: "button", role: "switch", "aria-checked"`, put: `type: "button", "aria-checked"` },
    { name: "every switch says it is on", file: ROWS, find: `"aria-checked": String(line.allowed)`, put: `"aria-checked": "true"` },
    { name: "every switch is drawn off", file: ROWS, find: "class: `switch${line.allowed ? \" on\" : \"\"}`", put: `class: "switch"` },
    { name: "a switch is no button", file: ROWS, find: "        \"button\",\n        { class: `item switch-row signed-row", put: "        \"div\",\n        { class: `item switch-row signed-row" },
    { name: "a press on this switch is a press on the app's other switch", file: ROWS, find: `"data-do": SIGNED_DO, "data-app": line.app }`, put: `"data-do": "background", "data-app": line.app }` },
    { name: "a press asks for the line the switch shows already", file: CORE, find: ".signedSet(app, !line.allowed, ", put: ".signedSet(app, line.allowed, " },
    { name: "a press says its row was in view for no time", file: CORE, find: "from === undefined ? 0 : Math.round(now() - from)", put: "0" },
    { name: "every list starts the rows' time in view anew", file: CORE, find: "for (const line of lines) if (!since.has(line.app)) since.set(line.app, now());", put: "for (const line of lines) since.set(line.app, now());" },
    { name: "the page never says the rows are in view", file: MOCK, find: "const readsSeen = () => reads.seen(view === \"settings\" && ", put: "const readsSeen = () => reads.seen(false && view === \"settings\" && " },
    { name: "the page does not ask when this switch is pressed", file: MOCK, find: "    if (sees?.dataset.app) return void reads.press(sees.dataset.app);\n", put: "    if (sees?.dataset.app) return;\n" },
    { name: "the page is not told the list is another", file: CORE, find: "        rowsNow();\n        changed();\n    });", put: "        rowsNow();\n    });" },
    { name: "in Settings a row's words are kept on one line", file: DOCK, find: "#settings .item > div { flex: 1; min-width: 0; overflow-wrap: anywhere; }", put: "#settings .item > div { flex: 1; min-width: 0; white-space: nowrap; }" },
    { name: "in Settings this switch's row is wider than its frame", file: CSS, find: ".signed-row .mark.none { visibility: hidden; }", put: ".signed-row .mark.none { visibility: hidden; }\n.signed-row { min-width: 1400px; }" },
    { name: "an error is thrown whenever the switches are drawn", file: ROWS, find: ROWS_HEAD, put: `    queueMicrotask(() => {\n        throw new Error("planted");\n    });\n${ROWS_HEAD}` },
    // ---- the switches, where nothing changed ----
    { name: "a switch that was not turned says nothing", file: CORE, find: "...(word.ok ? {} : { refused: { app, why: word.why } }) };", put: "};" },
    { name: "why a switch was not turned is said under every row", file: ROWS, find: "const refused = said.refused?.app === line.app ? said.refused : undefined;", put: "const refused = said.refused;" },
    { name: "a switch under an app's other switch never says why it was not turned", file: ROWS, find: "const refused = said.refused?.app === line.app ? said.refused : undefined;", put: "const refused = !also && said.refused?.app === line.app ? said.refused : undefined;" },
    { name: "why a switch was not turned is the supervisor's word", file: ROWS, find: "${SIGNED_WORDS.notKept(name)} ${SIGNED_WORDS.whySwitch[refused.why]}", put: "${SIGNED_WORDS.notKept(name)} ${refused.why}" },
    { name: "why a switch was not turned is not announced", file: ROWS, find: `el("p", { class: "said", id: "signed-refused", role: "alert" },`, put: `el("p", { class: "said", id: "signed-refused" },` },
    { name: "why a switch was not turned stands over it, under the app's other switch", file: ROWS, find: REFUSED_ROW, put: REFUSED_ROW.replace("? [made, el(", "? [el(").replace(")] : [made];", "), made] : [made];") },
    { name: "a switch is drawn turned before the supervisor has said so", file: CORE, find: "            if (!line) return undefined;\n            const from = since.get(app);\n", put: "            if (!line) return undefined;\n            const from = since.get(app);\n            lines = lines.map((one) => (one === line ? { ...one, allowed: !one.allowed } : one));\n            changed();\n" },
    { name: "a switch pressed too soon is told of a question", file: CORE, find: `whySwitch: { ...WHY, "too-soon": "That press came too soon after this switch appeared. Press again." } as Record<SignedWhy, string>,`, put: "whySwitch: WHY," },
    { name: "a list that could not be read is shown as if no app had a line", file: ROWS, find: "    if (said.failed)\n", put: "    if (said.failed && lines.length)\n" },
    { name: "a list that could not be read keeps the switches it had", file: CORE, find: "        lines = list.data ?? [];\n        // (A list that came says", put: "        lines = list.data ?? lines;\n        // (A list that came says" },
    { name: "where this list could not be read the page draws no other switch", file: MOCK, find: "...backgroundRows(el, switches.rows(), switches.said(), (app) => ({ name: nameOf(app), mark: mark(app, nameOf(app)) }), signedBeside(el, reads.lines(), reads.said(), readRow)),", put: "...(reads.said().failed ? [] : backgroundRows(el, switches.rows(), switches.said(), (app) => ({ name: nameOf(app), mark: mark(app, nameOf(app)) }), signedBeside(el, reads.lines(), reads.said(), readRow))),", },
    { name: "why the list could not be read is not said", file: ROWS, find: "said.failed.why ? `${SIGNED_WORDS.notRead} ${SIGNED_WORDS.whySwitch[said.failed.why]}` : SIGNED_WORDS.notRead", put: "SIGNED_WORDS.notRead" },
    { name: "that the list could not be read is in the page and not shown", file: ROWS, find: FAILED_SAID, put: FAILED_SAID.replace(`id: "signed-failed", role: "alert" }`, `id: "signed-failed", role: "alert", hidden: "" }`) },
    { name: "a list that could not be read has no press that reads it again", file: ROWS, find: `            el("button", { class: "item", type: "button", id: "signed-again", "data-do": SIGNED_AGAIN }, el("div", {}, SIGNED_WORDS.again)),\n`, put: "" },
    { name: `"Try again" reads nothing again`, file: CORE, find: "            said.failed?.retry();\n", put: "" },
    // ---- the notice ----
    { name: "no notice of a transaction this browser did not send", file: CORE, find: "            const stop = hooks.signedElsewhere(heard);\n", put: "            const stop = () => undefined;\n" },
    { name: "the notice says the transaction was not sent by the person", file: CORE, find: "`A transaction was applied as @${account} that was not sent from this browser.`", put: "`A transaction was applied as @${account} that was not sent by you.`" },
    { name: "the notice does not say when", file: TSX, find: `<small className="bg-notice-facts">{whenOf(seen.at)}</small>`, put: `<small className="bg-notice-facts" />` },
    { name: "the notice always says one", file: TSX, find: "{SIGNED_WORDS.elsewhere(seen.account, seen.count, seen.more)}", put: "{SIGNED_WORDS.elsewhere(seen.account, 1)}" },
    { name: "an id told twice is counted twice", file: CORE, find: HEARD_ONCE, put: "if (event.account !== account) return;" },
    { name: "a transaction applied as another account is counted", file: CORE, find: HEARD_ONCE, put: "if (ids.has(event.id)) return;" },
    { name: "the notice takes the keyboard", file: TSX, find: X_OF_LINE, put: X_OF_LINE.replace(`type="button"`, `type="button" autoFocus`) },
    { name: "the notice covers the bar", file: BGCSS, find: "#bg-notices { position: absolute; top: 8px;", put: "#bg-notices { position: absolute; top: -40px;" },
    { name: "the notices are dark whatever the device is set to", file: BGCSS, find: NOTICE_GROUND, put: "border: 1px solid var(--line); border-radius: 12px; background: #151923; color: #e8eaf0;" },
    { name: "the notices are light whatever the device is set to", file: BGCSS, find: NOTICE_GROUND, put: "border: 1px solid var(--line); border-radius: 12px; background: #ffffff; color: #14171f;" },
    { name: "the notice's words have its own ground's colour", file: CSS, find: "background: none; color: inherit; font: inherit; text-align: left;", put: "background: none; color: var(--bar); font: inherit; text-align: left;", also: [{ file: BGCSS, find: ".bg-notice b { font-size: 14px;", put: ".bg-notice b { color: var(--bar); font-size: 14px;" }] },
    { name: "the press opens the app whose leave is oldest", file: CORE, find: READS_NEWEST, put: READS_NEWEST.replace("line.at > best.at", "line.at < best.at") },
    { name: "an app without leave is opened by the notice", file: CORE, find: READS_NEWEST, put: "(!best || line.at > best.at ? line : best)" },
    { name: "the notice's press names the app by its account alone", file: TSX, find: "{SIGNED_WORDS.open(props.named(seen.open))}", put: "{SIGNED_WORDS.open(seen.open)}" },
    { name: "the page's notice names an app by its listing's name", file: MOCK, find: "            named,\n", put: "            named: nameOf,\n" },
    { name: "the notice is never a press", file: TSX, find: "            {seen.open ? (\n", put: "            {seen.open && false ? (\n" },
    { name: "the notice is a press with no app to open", file: TSX, find: "            {seen.open ? (\n", put: "            {seen.open || true ? (\n" },
    { name: "a press on the notice opens nothing", file: TSX, find: "                        if (app) props.open(app);\n", put: "                        void app;\n" },
    { name: "pressed, the notice stays", file: CORE, find: "            shown(unseen());\n            down();\n            return open;\n", put: "            shown(unseen());\n            return open;\n" },
    { name: "a press on the words of a notice that opens nothing closes it", file: TSX, find: `                <div className="grow">{words}</div>\n`, put: `                <div className="grow" onClick={() => notices.close()}>\n                    {words}\n                </div>\n` },
    { name: "the × of Home's line does nothing", file: TSX, find: X_OF_LINE, put: X_OF_LINE.replace("onClick={() => notices.close()}", "onClick={() => undefined}") },
    { name: "the × of Home's line is a press on the line", file: TSX, find: X_OF_LINE, put: X_OF_LINE.replace("onClick={() => notices.close()}", "onClick={() => {\n                    const app = notices.press();\n                    if (app) props.open(app);\n                }}") },
    { name: "Home's own line stands after the apps' lines", file: BG, find: `            {props.first}\n${APPS_LINES}`, put: `${APPS_LINES}            {props.first}\n` },
    { name: "closing Home's line closes the apps' lines too", file: TSX, find: X_OF_LINE, put: X_OF_LINE.replace("onClick={() => notices.close()}", `onClick={() => {\n                    notices.close();\n                    for (const other of document.querySelectorAll<HTMLElement>("#bg-notices .bg-notice:not(.signed-notice) .ask-x")) other.click();\n                }}`) },
    { name: "on a phone the notice's × is as small as on a desk", file: BGCSS, find: `body[data-width="narrow"] #bg-ask .ask-x, body[data-width="narrow"] .bg-notice .ask-x { width: 44px; height: 44px; }`, put: `body[data-width="narrow"] #bg-ask .ask-x { width: 44px; height: 44px; }` },
    { name: "on a phone the notices are as wide as on a desk", file: BGCSS, find: `body[data-width="narrow"] #bg-notices { left: 8px; right: 8px; width: auto; }`, put: `body[data-width="narrow"] #bg-notices { width: 400px; }` },
    { name: "the device is told nothing", file: TSX, find: RAISED, put: "const seen = signedNotices(hooks, account);" },
    { name: "the device is told whether or not the person allowed it", file: CORE, find: `    if (!device || device.permission !== "granted") return false;\n`, put: "    if (!device) return false;\n" },
    { name: "the device's permission is asked for", file: CORE, find: `    if (!device || device.permission !== "granted") return false;\n`, put: `    if (!device) return false;\n    if (device.permission !== "granted") {\n        void (device as unknown as { requestPermission(): Promise<string> }).requestPermission();\n        return false;\n    }\n` },
    { name: "the device is told of the first only", file: CORE, find: "        raise?.(SIGNED_WORDS.elsewhere(account, told.count, told.more));\n", put: "        if (told.count === 1) raise?.(SIGNED_WORDS.elsewhere(account, told.count, told.more));\n" },
    { name: "each of the device's notifications is another", file: CORE, find: "{ body: sentence, tag: `signed-elsewhere ${account}` }", put: "{ body: sentence, tag: `signed-elsewhere ${account} ${sentence}` }" },
    { name: "the device's notification is not titled Home", file: CORE, find: "new device(SIGNED_WORDS.home, {", put: "new device(account, {" },
    { name: "an error is thrown whenever Home's notice is drawn", file: TSX, find: "    if (!seen) return null;\n    const words = (\n", put: `    if (!seen) return null;\n    queueMicrotask(() => {\n        throw new Error("planted");\n    });\n    const words = (\n` },
    // ---- what was applied while Home was closed ----
    { name: "what was applied while Home was closed is asked for and not shown", file: CORE, find: MISSED_JOIN, put: MISSED_JOIN.replace("!said.ok) return;", "said.ok) return;") },
    { name: "what was missed is asked for twice", file: CORE, find: "            const missed = hooks.signedMissed();\n", put: "            void hooks.signedMissed();\n            const missed = hooks.signedMissed();\n" },
    { name: "one that is told of now and is listed as missed is counted twice", file: CORE, find: "const fresh = said.missed.filter((row) => !ids.has(row.id));", put: "const fresh = said.missed;" },
    { name: "that the supervisor has more than it lists is not said", file: CORE, find: "                    if (told && said.more) told.more = true;\n", put: "" },
    { name: "the line says more than 50 whatever the supervisor said", file: CORE, find: "more: told?.more ?? false };", put: "more: true };" },
    { name: "what was missed is not raised on the device", file: CORE, find: "                    if (fresh.length || (told && said.more)) counted();\n", put: "                    if (fresh.length || (told && said.more)) drawn();\n" },
    { name: "the notice says the hour of another day and not the day", file: TSX, find: "    return `${then.toLocaleDateString(", put: "    return timeOf(at);\n    return `${then.toLocaleDateString(" },
    // ---- the supervisor is told what the person has seen ----
    { name: "the supervisor is never told what the person has seen", file: CORE, find: SAYS, put: "        owed.splice(0, TOLD_MAX);\n        after();\n" },
    { name: "the person is said to have seen the line the moment it is in view", file: CORE, find: HELD_SEEN, put: HELD_SEEN.replace("SIGNED_HOLD_MS", "0") },
    { name: "the line is said to be seen when it is drawn, in view or not", file: CORE, find: "        if (unheld || !inView) return;\n", put: "        if (unheld) return;\n" },
    { name: "said to have been seen, the line goes", file: CORE, find: HELD_SEEN, put: HELD_SEEN.replace("hold();", "down();") },
    { name: "the page never says the line is in view", file: TSX, find: IN_VIEW, put: IN_VIEW.replace("notices.seen(within &&", "notices.seen(false && within &&") },
    { name: "a line in a page the person is not looking at counts as seen", file: TSX, find: IN_VIEW, put: IN_VIEW.replace(` && document.visibilityState === "visible"`, "") },
    { name: "the line is not looked at again when the person looks at the page", file: TSX, find: `        document.addEventListener("visibilitychange", say);\n        return () => {\n            watched.disconnect();`, put: `        return () => {\n            watched.disconnect();` },
    { name: "a line under Home's sheet counts as seen", file: TSX, find: IN_VIEW, put: IN_VIEW.replace(` && !drawn.closest("[inert]")`, "") },
    { name: "the line is not looked at again when the sheet over it goes", file: TSX, find: `        stood.observe(document.body, { attributes: true, attributeFilter: ["inert"], subtree: true });\n`, put: "" },
    { name: "the × of the line says nothing to the supervisor", file: CORE, find: "        close() {\n            shown(unseen());\n", put: "        close() {\n" },
    { name: "a press on the line says nothing to the supervisor", file: CORE, find: "            if (!open) return undefined;\n            shown(unseen());\n", put: "            if (!open) return undefined;\n" },
    { name: "every id the person has seen goes in one call", file: CORE, find: SAYS, put: SAYS.replace("owed.splice(0, TOLD_MAX)", "owed.splice(0)") },
    { name: "what the person was said to have seen is said again", file: CORE, find: "const unseen = () => [...rows.values()].filter((row) => !row.shown);", put: "const unseen = () => [...rows.values()];" },
    { name: "the page's notice is not handed the way to say what was seen", file: MOCK, find: "signedMissed: reading.signedMissed, signedTold: reading.signedTold },", put: "signedMissed: reading.signedMissed, signedTold: () => Promise.resolve({ ok: true }) }," },
    // ---- whose it was: an account of any length the chain takes ----
    { name: "the notice's sentence is kept on one line", file: BGCSS, find: ".bg-notice b { font-size: 14px; line-height: 1.3; overflow-wrap: anywhere; }", put: ".bg-notice b { font-size: 14px; line-height: 1.3; white-space: nowrap; }" },
    { name: "the reader holds the account to eighteen characters", file: WIRE, find: "!accountNamePattern.test(said.account)) return undefined;", put: "!/^[a-z0-9][a-z0-9-]{0,17}$/.test(said.account)) return undefined;" },
    // ---- under a supervisor whose frame names no such call ----
    { name: "a supervisor whose frame names no such call lists its lines all the same", file: DUMMY, find: `signedList: watch("signedList", () => (named.includes("signed") ? `, put: `signedList: watch("signedList", () => (named.length >= 0 ? ` },
    { name: "the page says of every supervisor that it names everything", file: MOCK, find: `dummy.names(rest === "/apps/activity-absent" ? ["signed-elsewhere"] : ["signed", "signed-elsewhere"]);`, put: `dummy.names(["signed", "signed-elsewhere"]);` },
];

await faultRun({ faults: FAULTS, walk: "signed-mock.mjs", me: "signed-faults.mjs", scratchName: "signed-view-faults" });
