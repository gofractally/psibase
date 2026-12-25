// WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE, WITH FAULTS PLANTED: which checks of the walk of the dummy-hooks
// page (approvals-mock.mjs) does each fault turn red, and is there a fault for every check? How it is run, and
// what it says: mock-faults.mjs.
//
//   node e2e/approvals-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/** The builders and their words, Home's style sheets, and the dummy-hooks page's pictures. */
const MADE = "src/approvals.ts";
const DOCK = "src/dock.css";
const ROLES = "src/roles.css";
const SAID = "src/background.css";
const MOCK = "src/approvals-mock.ts";
/** The sheet's words, road by road (roles-core.ts `approvalOf`). */
const CORE = "src/roles-core.ts";
const SENDER = '    el("p", { class: "said", id: "ask-approve-sender" }, sheet.sender),\n';
const SAYS = '    el("p", { id: "ask-approve-says" }, sheet.says),\n';
const SIGNS = 'says: relay.at === 0 ? "Approve signs the actions below on this device." : `Approve signs the actions below on this device. If ${nameOf(relay.order[0])} needs more approvals, they wait as a proposal.`,';
const MEANS = 'el("small", { id: "host-means" }, `${ALLOWING_MEANS} ${HOST_WORDS.kept}`),';
const WHY = "why: `What follows is @${at.service}'s own page. It asks for ${at.forWhom} about what ${namedApp(at.asker.app, at.asker.name)} wants to send · ${at.path}`,";
const TITLE = "    const title = `Nothing was sent: ${name} said no`;";
/** The dock's line for a send that was not sent (roles-core.ts `notSentWords`), and the mock's press to the account's page. */
const FUEL = "    (failure as { code?: unknown } | null | undefined)?.code === OUT_OF_FUEL ? `It was not sent: ${nameOf(sender)} is out of fuel` : `It was not sent as ${nameOf(account)}`;";
const PAGE = `    if (refused && toPage) row.append(el("button", { class: "press quiet", type: "button", id: "ask-role-page" }, \`See \${account}'s page\`));\n`;
/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- a host for an app's files ----
    { name: "the question names the app by its listing's name, raw", file: MADE, find: `el("b", {}, namedApp(at.app, at.name)),`, put: `el("b", {}, at.name || at.app),` },
    { name: "what allowing means is not in the question", file: MADE, find: `            ${MEANS}\n`, put: "" },
    { name: "what allowing means is behind a press", file: MADE, find: MEANS, put: `el("button", { class: "info", type: "button", "data-tip": ALLOWING_MEANS }),` },
    { name: "what allowing means is not drawn", file: DOCK, find: "#bar #host-means { display: block;", put: "#bar #host-means { display: none;" },
    { name: "what allowing means is in letters too small to read", file: DOCK, find: "#bar #host-means { display: block; margin-top: 6px; color: var(--soft); font-size: 12.5px;", put: "#bar #host-means { display: block; margin-top: 6px; color: var(--soft); font-size: 9px;" },
    { name: "both answers are drawn as the primary one", file: MADE, find: `el("button", { class: "press quiet", type: "button", "data-do": HOST_NO, ...hold }`, put: `el("button", { class: "press", type: "button", "data-do": HOST_NO, ...hold }` },
    { name: "on a phone the question is squeezed beside its answers", file: DOCK, find: `body[data-width="narrow"] #bar #host-ask { flex: 1 0 100%; }`, put: `body[data-width="narrow"] #bar #host-ask { flex: 1; }` },
    { name: "the answers are pushed out of the window", file: DOCK, find: "#bar #host-means { display: block;", put: "#bar .press { position: relative; left: 100vw; }\n#bar #host-means { display: block;" },
    // ---- a send in a role: the dock's own sheet ----
    { name: "the dock's sentence of what Approve does is not drawn", file: MADE, find: `    el("p", { id: "ask-approve-says" }, sheet.says),\n`, put: "" },
    // (Issue 3031: who sends is said once, by its line; a proposal is spoken of only where one can come of the send.)
    { name: "the line of who sends is not drawn", file: MADE, find: SENDER, put: "" },
    { name: "the line of who sends stands under the dock's sentence", file: MADE, find: `${SENDER}${SAYS}`, put: `${SAYS}${SENDER}` },
    { name: "who sends is always said to be the account in use", file: CORE, find: "sender: relay.at === 0 ? `Sent by ${nameOf(relay.order[0])}` :", put: "sender: relay.at >= 0 ? `Sent by ${nameOf(relay.order[0])}` :" },
    { name: "where the account itself sends, the sheet speaks of a proposal", file: CORE, find: SIGNS, put: SIGNS.replace('relay.at === 0 ? "Approve signs the actions below on this device." :', "relay.at < 0 ? \"\" :") },
    { name: "where the account itself sends, the sentence says again who sends", file: CORE, find: SIGNS, put: SIGNS.replace('relay.at === 0 ? "Approve signs the actions below on this device." :', "relay.at === 0 ? `Approve signs the actions below on this device and sends them as ${nameOf(relay.order[0])}.` :") },
    { name: "where another sends for the account, the sheet says nothing of a proposal", file: CORE, find: SIGNS, put: SIGNS.replace("relay.at === 0 ?", "relay.at >= 0 ?") },
    { name: "where another sends for the account, the sentence says it is sent as the account", file: CORE, find: SIGNS, put: SIGNS.replace(": `Approve signs the actions below on this device. If", ": `Approve signs the actions below on this device and sends them as ${nameOf(relay.order[0])}. If") },
    { name: "the dock's sentence stands under the list", file: ROLES, find: "#ask-approve { width: 100%;", put: "#ask-approve { display: flex; flex-direction: column-reverse; width: 100%;" },
    { name: "the dock's sentence takes the whole window's height", file: ROLES, find: "#ask-approve-says { margin: 0; padding: 12px 16px 2px;", put: "#ask-approve-says { margin: 0; padding: 100vh 16px 2px;" },
    { name: "the list pushes Approve and Cancel out of the window", file: ROLES, find: "#ask-approve { width: 100%; max-height: min(46vh, 360px); overflow: auto;", put: "#ask-approve { width: 100%; min-height: 100vh; overflow: auto;" },
    { name: "an action's line is not set apart as the app's", file: MADE, find: `el("span", { class: "what app-said" }, action.line)`, put: `el("span", { class: "what" }, action.line)` },
    { name: "an action's line is in the dock's sentence", file: MADE, find: `el("p", { id: "ask-approve-says" }, sheet.says),`, put: 'el("p", { id: "ask-approve-says" }, `${sheet.says} ${sheet.actions.map((action) => action.line).join(", ")}`),' },
    { name: "an argument is open without a press", file: MADE, find: `el("details", {}, el("summary", {}, "Details")`, put: `el("details", { open: "" }, el("summary", {}, "Details")` },
    { name: "what somebody else wrote has no ground of its own", file: SAID, find: "border-radius: 0 8px 8px 0; background: var(--bg); color: var(--text); font-style: normal;", put: "border-radius: 0 8px 8px 0; background: none; color: var(--text); font-style: normal;" },
    { name: "what somebody else wrote has no rule down its edge", file: SAID, find: ".app-said { display: block; margin: 0; padding: 8px 12px; border-left: 3px solid var(--dim);", put: ".app-said { display: block; margin: 0; padding: 8px 12px; border-left: 0;" },
    // ---- a send in a role: a layer's own page ----
    { name: "the title bar does not say whose page follows", file: MADE, find: WHY, put: WHY.replace("What follows is @${at.service}'s own page. It asks", "It asks") },
    { name: "the title bar names the service by its listing's name, raw", file: MADE, find: `    app: namedApp(at.service, at.name),`, put: `    app: at.name,` },
    { name: "the service's page is drawn over the title bar", file: ROLES, find: "#ask #ask-layer { display: block; width: 100%; height: 300px;", put: "#ask #ask-layer { display: block; position: relative; margin-top: -120px; width: 100%; height: 300px;" },
    { name: "the service's page runs on under the dock's foot", file: ROLES, find: "#ask[data-own] #ask-layer { flex: 0 1 min(640px, calc(100vh - 230px)); height: auto; min-height: 120px; }", put: "#ask[data-own] #ask-layer { flex: none; height: 150vh; min-height: 120px; }" },
    { name: "the service's page is given a strip too low for a button of its own", file: ROLES, find: "#ask[data-own] #ask-layer { flex: 0 1 min(640px, calc(100vh - 230px)); height: auto; min-height: 120px; }", put: "#ask[data-own] #ask-layer { flex: 0 1 40px; height: auto; min-height: 0; }" },
    { name: "the service's page takes more than the window's height, and the dock's foot is pushed out", file: ROLES, find: "#ask[data-own] #ask-layer-box:not(:empty) { display: flex; flex-direction: column; flex: 0 1 auto; min-height: 0; }", put: "#ask[data-own] #ask-layer-box:not(:empty) { display: flex; flex-direction: column; flex: none; height: 150vh; }" },
    { name: "the service's page does not give way to the dock's foot", file: ROLES, find: "#ask[data-own] #ask-layer { flex: 0 1 min(640px, calc(100vh - 230px));", put: "#ask[data-own] #ask-layer { flex: 0 0 min(640px, calc(100vh - 230px));" },
    // ---- a send in a role that was refused ----
    { name: "the reason somebody gave is the window's title", file: MADE, find: TITLE, put: "    const title = typeof reason === \"string\" && reason ? reason : `Nothing was sent: ${name} said no`;" },
    { name: "the reason somebody gave is in the dock's title", file: MADE, find: TITLE, put: "    const title = `Nothing was sent: ${String(reason)}: ${name} said no`;" },
    { name: "who gave the reason stands under it", file: MADE, find: `el("small", { id: "ask-said-by" }, said.by), el("blockquote", { class: "app-said", id: "ask-said-text" }, said.text)`, put: `el("blockquote", { class: "app-said", id: "ask-said-text" }, said.text), el("small", { id: "ask-said-by" }, said.by)` },
    { name: "the reason is not said to be anybody's", file: MADE, find: "by: `${name}'s sign-in service gave this reason:`", put: `by: ""` },
    { name: "the reason is not set apart as somebody else's", file: MADE, find: `el("blockquote", { class: "app-said", id: "ask-said-text" }, said.text)`, put: `el("blockquote", { id: "ask-said-text" }, said.text)` },
    { name: "the reason pushes Close out of the window", file: ROLES, find: "#ask-said { display: grid; gap: 6px; }", put: "#ask-said { display: grid; gap: 6px; padding-top: 100vh; }" },
    // ---- a send as the account in use that was not sent: the account is out of fuel (issue 3031) ----
    { name: "out of fuel is said as any send that was not sent is", file: CORE, find: FUEL, put: FUEL.replace("=== OUT_OF_FUEL ?", "=== `${OUT_OF_FUEL}?` ?") },
    { name: "out of fuel is said in the resource service's own words", file: CORE, find: FUEL, put: FUEL.replace("is out of fuel`", "has insufficient resource balance`") },
    { name: "the dock's own line is quoted under itself as somebody's reason", file: MADE, find: "export const refusedPlainly = (title: string): RoleRefusal => ({ title, told: title });", put: 'export const refusedPlainly = (title: string): RoleRefusal => ({ title, told: title, said: { by: "The node gave this reason:", text: title } });' },
    { name: "the way to the account's page is not drawn", file: MOCK, find: PAGE, put: "" },
    { name: "the way to the account's page is a second primary press", file: MOCK, find: PAGE, put: PAGE.replace('"press quiet"', '"press"') },
    { name: "the way to the account's page is drawn under a reason the account's service gave, too", file: MOCK, find: PAGE, put: PAGE.replace("refused && toPage", "refused") },
    { name: "the window's title pushes its foot out of the window", file: DOCK, find: "#ask > header b { display: block; font-size: 14px; line-height: 1.3; overflow-wrap: anywhere; }", put: "#ask > header b { display: block; font-size: 14px; line-height: 1.3; overflow-wrap: anywhere; padding-bottom: 100vh; }" },
    // ---- the dummy-hooks page's own ----
    { name: "an error is thrown whenever a picture is drawn", file: MOCK, find: `    if (!word) return;\n`, put: `    if (!word) return;\n    queueMicrotask(() => {\n        throw new Error("planted");\n    });\n` },
];

await faultRun({ faults: FAULTS, walk: "approvals-mock.mjs", me: "approvals-faults.mjs", scratchName: "approvals-view-faults" });
