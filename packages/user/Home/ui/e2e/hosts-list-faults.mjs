// HOME'S QUESTION ABOUT A LIST OF SERVERS AN APP WANTS TO CONTACT, AND THE HOLD AFTER AN ANSWER, WITH FAULTS PLANTED:
// which checks of the walk of the dummy-hooks page (hosts-list-mock.mjs) does each fault turn red, and is there a
// fault for every check? How it is run, and what it says: mock-faults.mjs.
//
//   node e2e/hosts-list-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/** The sheet's view, its style sheet, its words, the rule for a list, the rule for one host (the hold), and the dummy-hooks page's own. */
const TSX = "src/hosts-list.tsx";
const CSS = "src/hosts-list.css";
const WORDS = "src/approvals.ts";
const LIST = "src/hosts-list-core.ts";
const RULE = "src/hosts-core.ts";
const MOCK = "src/hosts-list-mock.ts";
const MOCK_CSS = "src/launcher-mock.css";

// ---- lines of the implementation, as they stand ----
const STEP = `!mayBeAsked(host) ? "never" : allowStep({ allowed: !!lines && hasLine(lines, asked.app, host), refused: before.refused, app: asked.app, domain: host, ask: asked.ask, inFront: asked.app === before.front, busy: before.asking || before.looking, pressed }),`;
const stepWith = (find, put) => ({ find: STEP, put: STEP.replace(find, () => put) });
const KEPT = "    return { write: question.rows.filter((row) => ticked.has(row.host)), refuse: question.rows.filter((row) => !ticked.has(row.host)).map((row) => row.host) };";
const WRITE = "write: question.rows.filter((row) => ticked.has(row.host)),";
const REFUSE = "refuse: question.rows.filter((row) => !ticked.has(row.host)).map((row) => row.host) };";
const CLOSED = `    if (said === "close") return { write: [], refuse: [] };`;
const ADDS = "    for (const row of write) wrote.set(row.host, await deps.add(lineHost(row)));";
const ANSWERS = "    return question.hosts.map((host, n) => question.before[n] ?? wrote.get(host) === true);";
const PRESS_STEP = `    const step = said === "close" ? "go" : questionStep(up, { press: true, who: at.who, now: at.now, holdMs: at.holdMs });`;
const NO_TICK = `    if (step === "answer" && said !== "close" && said !== "deny" && !listKept(up, said).write.length) return undefined;\n`;
const HOLD = "export const ANSWER_HOLD_MS = 5_500;";
const TITLE = "title: `Let ${namedApp(at.app, at.name)} contact ${one ? \"this server\" : \"these servers\"}?`,";
const ALL = "...(all && at.rows.length ? { outside: `${one ? \"It is\" : \"They are\"} outside ${at.network}.` } : {}),";
const ROWS = "rows: at.rows.map((row) => ({ host: row.host, known: `${!all && !none && row.outside ? `Outside ${at.network}. ` : \"\"}${knownOf(row)}` })),";
const SAYS = "means: `${one ? ALLOWING_MEANS : ALLOWING_MEANS_EACH} ${HOST_WORDS.kept}`,";
const PORTED = "return name !== row.host ? `${name} is registered as a host by ${registrantsOf(row.claimants)}.` : `Registered as a host by ${registrantsOf(row.claimants)}.`;";
const LINE_MEANS = `                <p id="hosts-ask-means">{words.means}</p>\n`;
const TICKS = "            if (!next.delete(host)) next.add(host);";
const ENTER = `            if (now.current.ticked.length) now.current.answer({ allow: now.current.ticked });`;

/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- where the sheet is, and how it looks ----
    { name: "the sheet stands over the bar", file: CSS, find: "#hosts-ask { --hosts-w: 520px; position: absolute; top: 0;", put: "#hosts-ask { --hosts-w: 520px; position: absolute; top: calc(-1 * var(--bar-h));" },
    { name: "the sheet is 640 wide", file: CSS, find: "#hosts-ask { --hosts-w: 520px;", put: "#hosts-ask { --hosts-w: 640px;" },
    { name: "on a narrow screen the sheet keeps its side margins", file: CSS, find: `body[data-width="narrow"] #hosts-ask { padding: 0; }\n`, put: "" },
    { name: "the sheet is dark whatever the device is set to", file: CSS, find: "padding: 14px 14px 0; background: var(--bar); color: var(--text);", put: "padding: 14px 14px 0; background: #151923; color: #e8eaf0;" },
    { name: "the sheet is light whatever the device is set to", file: CSS, find: "padding: 14px 14px 0; background: var(--bar); color: var(--text);", put: "padding: 14px 14px 0; background: #ffffff; color: #14171f;" },
    { name: "the rows have the sheet's own ground", file: CSS, find: "border: 1px solid var(--line); border-radius: 10px; background: var(--bg); }", put: "border: 1px solid var(--line); border-radius: 10px; background: var(--bar); }" },
    { name: "what is known of a host is drawn as faint as a rule", file: CSS, find: ".hosts-known { grid-column: 2; margin-top: 2px; color: var(--dim);", put: ".hosts-known { grid-column: 2; margin-top: 2px; color: var(--line);" },
    { name: `"Don't allow" is drawn as a primary press too`, file: TSX, find: `<button id="hosts-ask-deny" className="press quiet"`, put: `<button id="hosts-ask-deny" className="press"` },
    { name: "a host is kept on one line, however long", file: CSS, find: ".hosts-host { grid-column: 2; font-size: 15px; font-weight: 600; line-height: 1.35; overflow-wrap: anywhere; }", put: ".hosts-host { grid-column: 2; font-size: 15px; font-weight: 600; line-height: 1.35; white-space: nowrap; }" },
    { name: "the question is kept on one line, however long", file: CSS, find: "#hosts-ask > header b { display: block; font-size: 15px; line-height: 1.3; overflow-wrap: anywhere; }", put: "#hosts-ask > header b { display: block; font-size: 15px; line-height: 1.3; white-space: nowrap; }" },
    { name: "on a phone the × is as small as on a desk", file: CSS, find: `body[data-width="narrow"] #hosts-ask .ask-x { width: 44px; height: 44px; }\n`, put: "" },
    { name: "on a device set to reduce motion the sheet slides all the same", file: CSS, find: "@media (prefers-reduced-motion: reduce) { #hosts-ask > header, #hosts-ask-body { animation: none; } }", put: "" },
    { name: "the answers are drawn whole from the first moment", file: CSS, find: "#hosts-ask .row .press { animation: hosts-held 1.25s steps(1, end); }\n", put: "" },
    { name: "an error is thrown whenever the sheet is drawn", file: TSX, find: "    const words = hostListWords(asked, ticked.length);\n", put: `    const words = hostListWords(asked, ticked.length);\n    queueMicrotask(() => {\n        throw new Error("planted");\n    });\n` },
    // ---- what it says ----
    { name: "the title names the app by its listing's name alone", file: WORDS, find: TITLE, put: TITLE.replace("${namedApp(at.app, at.name)}", "${at.name || at.app}") },
    { name: "one server is asked about as several", file: WORDS, find: TITLE, put: TITLE.replace(`\${one ? "this server" : "these servers"}`, "these servers") },
    { name: "the line for all is not said", file: WORDS, find: ALL, put: "" },
    { name: "the line for all is said of a mixed list", file: WORDS, find: ALL, put: ALL.replace("all && at.rows.length", "!none && at.rows.length") },
    { name: "in a mixed list no row says it is outside", file: WORDS, find: ROWS, put: ROWS.replace("!all && !none && row.outside", "false") },
    { name: "a port of a registered name is said to be registered itself", file: WORDS, find: PORTED, put: "return `Registered as a host by ${registrantsOf(row.claimants)}.`;" },
    { name: "where it is taken back is not said", file: WORDS, find: SAYS, put: "means: one ? ALLOWING_MEANS : ALLOWING_MEANS_EACH," },
    { name: "one server is told what allowing means as several are", file: WORDS, find: SAYS, put: SAYS.replace("one ? ALLOWING_MEANS : ALLOWING_MEANS_EACH", "ALLOWING_MEANS_EACH") },
    { name: "the rows are drawn from the last to the first", file: TSX, find: "{words.rows.map((row) => (", put: "{[...words.rows].reverse().map((row) => (" },
    { name: "every tick is off at first", file: TSX, find: "useState<ReadonlySet<string>>(() => new Set());", put: "useState<ReadonlySet<string>>(() => new Set(asked.rows.map((row) => row.host)));" },
    { name: "the sheet explains itself in a sentence more", file: TSX, find: LINE_MEANS, put: `${LINE_MEANS}                <p>Tick the servers you trust.</p>\n` },
    { name: "the × has no name", file: TSX, find: ` aria-label={words.close}`, put: "" },
    // ---- the keyboard ----
    { name: "the keyboard is left where it was when the sheet comes", file: TSX, find: "        head.current?.focus({ preventScroll: true });\n", put: "" },
    { name: "what is under the sheet takes the keyboard", file: TSX, find: "        now.current.under(true);\n", put: "" },
    { name: "Enter is not the sheet's key", file: TSX, find: ENTER, put: "" },
    { name: "Escape is \"Don't allow\"", file: TSX, find: `                return now.current.answer("close");`, put: `                return now.current.answer("deny");` },
    // ---- the ticks, and "Allow" with none ----
    { name: "a tick taken off takes every tick off", file: TSX, find: TICKS, put: "            for (const row of asked.rows) next.add(row.host);" },
    { name: "a tick taken off is not put back", file: TSX, find: TICKS, put: "            next.add(host);" },
    { name: `ALLOW IS ON WITH NO ROW TICKED`, file: TSX, find: "disabled={words.why !== undefined} ", put: "" },
    { name: "the reason \"Allow\" is off is not said", file: TSX, find: "{words.why === undefined ? null : (", put: "{words.why === undefined || words.why ? null : (" },
    { name: "Enter with no row ticked is taken, and every row is kept as \"Don't allow\"", file: TSX, find: ENTER, put: "            now.current.answer({ allow: now.current.ticked });", also: [{ file: LIST, find: NO_TICK, put: "" }] },
    // ---- what an answer keeps ----
    { name: "the sheet's answers take a press at once", file: LIST, find: PRESS_STEP, put: PRESS_STEP.replace("holdMs: at.holdMs", "holdMs: 0") },
    { name: "A TICKED HOST IS NOT WRITTEN", file: LIST, find: KEPT, put: KEPT.replace(WRITE, "write: question.rows.filter((row) => ticked.has(row.host)).slice(1),") },
    { name: "AN UNTICKED HOST IS WRITTEN AS ALLOWED", file: LIST, find: KEPT, put: KEPT.replace(WRITE, `write: said === "deny" ? [] : question.rows,`) },
    { name: "a host that was not ticked is not kept as \"Don't allow\"", file: LIST, find: KEPT, put: KEPT.replace(REFUSE, `refuse: said === "deny" ? question.rows.map((row) => row.host) : [] };`) },
    { name: "\"Don't allow\" keeps nothing", file: LIST, find: CLOSED, put: `    if (said === "close" || said === "deny") return { write: [], refuse: [] };` },
    { name: "ESCAPE KEEPS SOMETHING: closing keeps every row as \"Don't allow\"", file: LIST, find: CLOSED, put: `    if (said === "close") return { write: [], refuse: question.rows.map((row) => row.host) };` },
    { name: "ESCAPE KEEPS SOMETHING: closing writes the lines", file: LIST, find: CLOSED, put: `    if (said === "close") return { write: question.rows, refuse: [] };` },
    { name: "closing is held as an answer is", file: LIST, find: PRESS_STEP, put: PRESS_STEP.replace(`said === "close" ? "go" : `, "") },
    { name: "the line of the person's own host is written as the bare domain", file: LIST, find: ADDS, put: ADDS.replace("lineHost(row)", "row.host") },
    { name: "A HOST IS ANSWERED OUT OF ORDER", file: LIST, find: ANSWERS, put: ANSWERS.replace(");", ").reverse();") },
    { name: "a host that needed nobody is answered by the sheet", file: LIST, find: ANSWERS, put: ANSWERS.replace("question.before[n] ?? wrote.get(host) === true", "wrote.get(host) === true") },
    // ---- which hosts are rows ----
    { name: "AN ALREADY-ALLOWED HOST IS ASKED AGAIN", file: LIST, ...stepWith("allowed: !!lines && hasLine(lines, asked.app, host)", "allowed: false") },
    { name: "A HOST KEPT AS \"Don't allow\" IS ASKED ABOUT AGAIN", file: LIST, ...stepWith("refused: before.refused", "refused: undefined") },
    { name: "A HOST THAT MAY NEVER BE ASKED ABOUT IS A ROW: a numbered host", file: RULE, find: `    if (name.length > 253 || /^[0-9]+$/.test(name.slice(name.lastIndexOf(".") + 1))) return false;`, put: "    if (name.length > 253) return false;" },
    // ---- the hold after an answer, and the press ----
    { name: "A HOLD OF NOTHING: the question comes back on the press that answered it", file: RULE, find: HOLD, put: "export const ANSWER_HOLD_MS = 0;" },
    { name: "the hold lasts a minute", file: RULE, find: HOLD, put: "export const ANSWER_HOLD_MS = 60_000;" },
    { name: "THE HOLD IS KEPT FOR ONE HOST ONLY, not for a list", file: LIST, find: "    const pressed = pressCounts(asked.pressed, before.answered, asked.at);", put: "    const pressed = asked.pressed;" },
    { name: "IN THE HOLD A HOST OF A LIST THAT HAS ITS LINE IS ANSWERED NO", file: LIST, ...stepWith("allowed: !!lines && hasLine(lines, asked.app, host)", "allowed: (before.answered === undefined || asked.pressed === pressed) && !!lines && hasLine(lines, asked.app, host)") },
    { name: "THE LIST IS ASKED WITH NO PRESS: the browser's word on a press is not read", file: RULE, find: "): boolean => nav?.userActivation?.isActive === true;", put: "): boolean => nav !== undefined;" },
    // ---- the dummy-hooks page's own ----
    { name: "the page's frame of a phone shows the five servers, whatever the state", file: MOCK, find: "src: `${location.href.split(\"#\")[0]}#host-list${word}` })));", put: "src: `${location.href.split(\"#\")[0]}#host-list` })));" },
    { name: "the page's frame of a phone is 388 wide inside", file: MOCK_CSS, find: "#mock-phone iframe { box-sizing: content-box; width: 390px;", put: "#mock-phone iframe { box-sizing: border-box; width: 390px;" },
];

await faultRun({ faults: FAULTS, walk: "hosts-list-mock.mjs", me: "hosts-list-faults.mjs", scratchName: "hosts-list-faults" });
