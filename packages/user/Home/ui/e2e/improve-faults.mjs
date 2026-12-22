// HOME'S WARNING OF A BROWSER TAB, WITH FAULTS PLANTED: which checks of the walk of the dummy-hooks page
// (improve-mock.mjs) does each fault turn red, and is there a fault for every check? How it is run, and what it says:
// mock-faults.mjs. (The words, the sheet's parts and the row are held one assertion at a time by
// src/improve.faults.mjs; here are the faults that a browser shows, and enough of those to hold every check of the
// walk.)
//
//   node e2e/improve-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/** The offer and its sheet as they are drawn, their words, where the offer is, and their style sheet. */
const VIEW = "src/improve-view.ts";
const WORDS = "src/ways-core.ts";
const CORE = "src/pwa-core.ts";
const CSS = "src/pwa.css";
/** The network's panel, whose first row the offer is on a narrow window. */
const PANEL = "src/net-panel.ts";
/** Home's question before an app keeps less history, which waits while the sheet is open; and the frame it is drawn in. */
const KEEP = "src/signed-keep.tsx";
const FRAME = "src/signed.css";

const THROW = `queueMicrotask(() => {\n        throw new Error("planted");\n    });\n`;
const HERE_LINE = `        el("p", { class: "up-here", id: "improve-here" }, say(hereOf(said.level, said.device), said.host)),\n`;
const WARN_NOTE = `        // (IN A BROWSER TAB ONLY: what may be lost there, and the two ways out, which are the two cards under it.)\n`;
const WARN_LINE = `        ...(warning ? [el("p", { class: "up-warn", id: "improve-warn" }, glyph(), el("span", {}, warning))] : []),\n`;
const CARDS_OPEN = `        el(\n            "div",\n            { class: "up-cards" },\n`;
const WARN_AT = `export const warningOf = (level: Level): string | undefined => (level === "web" ? HISTORY_WARNING : undefined);`;
const WARN_STYLE = ".up-warn { display: flex; align-items: flex-start; gap: 8px; margin: -4px 0 14px; }";
const WARN_WORDS_STYLE = ".up-warn span { min-width: 0; overflow-wrap: anywhere; }";
const OFFER_AT = `at.level !== "web" || !at.who ? undefined : at.width === "narrow" ? "row" : "bar";`;
const SEEN = `const say = () => questions.seen(!waits && document.visibilityState === "visible");`;
/** The installed app's card, its first reason: under the warning, and with none over it. */
const LEAD_UNDER = `warning ? el("li", { class: "up-lead" }, keeps.how) : `;
const LEAD_WHOLE = `: el("li", { class: "up-lead" }, el("b", {}, keeps.title), " ", keeps.text), `;

const FAULTS = [
    // ---- the sheet's top: its name, the network, "Done", under the bar ----
    { name: "the sheet has another name", file: VIEW, find: `el("h2", { id: "improve-head" }, IMPROVE)`, put: `el("h2", { id: "improve-head" }, "Improve")` },
    { name: "the sheet names the network's host, not the network", file: VIEW, find: `el("b", {}, said.network)`, put: `el("b", {}, said.host)` },
    { name: "the press at the sheet's top says another word", file: VIEW, find: `"data-pwa": IMPROVE_CLOSES }, "Done")`, put: `"data-pwa": IMPROVE_CLOSES }, "Close")` },
    { name: "the sheet covers the bar", file: CSS, find: "margin: 0; padding: var(--top) 0 0; border: 0;", put: "margin: 0; padding: 0; border: 0;" },
    { name: "\"Done\" does not close the sheet", file: VIEW, find: `"data-pwa": IMPROVE_CLOSES }, "Done")`, put: `"data-pwa": IMPROVE_OPENS }, "Done")` },
    // (A press is heard by the page where it was aimed, on what it was aimed at: heard-press.mjs.)
    { name: "\"Done\" moves away when the mouse comes over it", file: CSS, find: ".up-done:hover { background: var(--hi); }", put: ".up-done:hover { background: var(--hi); transform: translateX(-200vw); }" },
    // ---- where the person is ----
    { name: "the line that says where the person is says again that what is kept may be cleared", file: WORDS, find: `It works, but you take the word of the {provider} for everything.";`, put: `It works, but you take the word of the {provider} for everything, and what the browser keeps for you may be cleared.";` },
    { name: "who the provider is is not said", file: VIEW, find: "say(hereOf(said.level, said.device), said.host)", put: "hereOf(said.level, said.device)" },
    { name: "in the installed app the sheet still says a browser tab", file: WORDS, find: "(level === \"web\" ? HERE_WEB : `You are here: ${levelName(level, device)}.`)", put: "(level !== \"full\" ? HERE_WEB : `You are here: ${levelName(level, device)}.`)" },
    // ---- the warning ----
    { name: "the warning names one way out", file: WORDS, find: "Install the app or use the desktop app to keep it.", put: "Install the app to keep it." },
    { name: "the warning calls its second way out a full node, and that way's card the desktop app", file: WORDS, find: "Install the app or use the desktop app to keep it.", put: "Install the app or run a full node to keep it." },
    // ---- said once: the installed app's card under the warning ----
    { name: "under the warning the card says its first reason whole, a second time", file: VIEW, find: LEAD_UNDER, put: "" },
    { name: "under the warning the card's first line is in bold", file: VIEW, find: LEAD_UNDER, put: `warning ? el("li", { class: "up-lead" }, el("b", {}, keeps.how)) : ` },
    { name: "under the warning the card says again that installing keeps what is here", file: VIEW, find: LEAD_UNDER, put: `warning ? el("li", { class: "up-lead" }, keeps.text) : ` },
    { name: "under the warning the card's first line says nothing of how a tab's is cleared", file: VIEW, find: LEAD_UNDER, put: `warning ? el("li", { class: "up-lead" }, "The installed app is the way out.") : ` },
    { name: "with no warning over it the card says only how a tab's is cleared", file: VIEW, find: LEAD_WHOLE, put: `: el("li", { class: "up-lead" }, keeps.how), ` },
    { name: "with no warning over it the card's first reason has no line in bold", file: VIEW, find: LEAD_WHOLE, put: `: el("li", { class: "up-lead" }, keeps.text), ` },
    { name: "in a browser tab nothing is warned of, and in the installed app it is", file: WORDS, find: WARN_AT, put: WARN_AT.replace(`level === "web"`, `level === "installed"`) },
    { name: "the warning is said at every level", file: WORDS, find: WARN_AT, put: WARN_AT.replace(`(level === "web" ? HISTORY_WARNING : undefined)`, `(level ? HISTORY_WARNING : undefined)`) },
    { name: "the warning has no mark", file: VIEW, find: WARN_LINE, put: WARN_LINE.replace("glyph(), ", "") },
    { name: "the warning is in the page but not drawn", file: CSS, find: WARN_STYLE, put: WARN_STYLE.replace("display: flex;", "display: none;") },
    { name: "the warning is said a second time, in the first card", file: VIEW, find: `                said.how,\n`, put: `                ...(warning ? [el("p", {}, warning)] : []),\n                said.how,\n` },
    // ---- where it stands, and the two ways out under it ----
    { name: "the warning stands before the line that says where the person is", file: VIEW, find: HERE_LINE + WARN_NOTE + WARN_LINE, put: WARN_NOTE + WARN_LINE + HERE_LINE },
    { name: "the warning stands under the two cards", file: VIEW, find: WARN_LINE + CARDS_OPEN, put: CARDS_OPEN.replace(`{ class: "up-cards" },\n`, `{ class: "up-cards" },\n            ...(warning ? [el("p", { class: "up-warn", id: "improve-warn", style: "order: 9; grid-column: 1 / -1" }, glyph(), el("span", {}, warning))] : []),\n`) },
    { name: "installing is marked as the next step where it is done, and not in a browser tab", file: VIEW, find: `...(said.level === "web" ? [el("span", { class: "up-tag" }, "Next step")] : []),`, put: `...(said.level !== "web" ? [el("span", { class: "up-tag" }, "Next step")] : []),` },
    { name: "the second card has another name", file: VIEW, find: `el("h3", { id: "improve-app-head" }, APP.title)`, put: `el("h3", { id: "improve-app-head" }, "Full node")` },
    { name: "the mode that is not built is left out of the second card", file: VIEW, find: "...MODES.map((mode) => el(", put: "...MODES.filter((mode) => mode.built).map((mode) => el(" },
    { name: "the installed app's card is the second", file: VIEW, find: `{ class: "up-card first", id: "improve-installed", "aria-labelledby": "improve-installed-head" },`, put: `{ class: "up-card first", id: "improve-installed", "aria-labelledby": "improve-installed-head", style: "order: 2" },` },
    { name: "on a wide window the two cards are one under the other", file: CSS, find: ".up-cards { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);", put: ".up-cards { display: grid; grid-template-columns: minmax(0, 1fr);" },
    { name: "on a narrow window the two cards are side by side", file: CSS, find: `body[data-width="narrow"] .up-cards { grid-template-columns: minmax(0, 1fr); }`, put: `body[data-width="narrow"] .up-cards { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); }` },
    // ---- nothing cut, nothing sideways ----
    { name: "the warning is one long line", file: CSS, find: WARN_WORDS_STYLE, put: ".up-warn span { flex: none; min-width: 1300px; white-space: nowrap; }" },
    // ---- the scheme ----
    { name: "the sheet is dark whatever the device is set to", file: CSS, find: "border-radius: 16px; background: var(--bg); box-shadow: var(--shadow);", put: "border-radius: 16px; background: #0b0d12; box-shadow: var(--shadow);" },
    { name: "the sheet is light whatever the device is set to", file: CSS, find: "border-radius: 16px; background: var(--bg); box-shadow: var(--shadow);", put: "border-radius: 16px; background: #f4f5f8; box-shadow: var(--shadow);" },
    { name: "the warning's words are as quiet as the line before them", file: CSS, find: WARN_STYLE, put: WARN_STYLE.replace("display: flex;", "display: flex; color: var(--dim);") },
    { name: "the warning's words are smaller than the line before them", file: CSS, find: WARN_WORDS_STYLE, put: ".up-warn span { min-width: 0; overflow-wrap: anywhere; font-size: 11px; }" },
    { name: "the mark of a warning is in the quiet colour", file: CSS, find: "fill: none; stroke: var(--warn); stroke-width: 2;", put: "fill: none; stroke: var(--dim); stroke-width: 2;" },
    // ---- the offer: in the bar on a wide window, the panel's first row on a narrow one, nowhere but in a browser tab ----
    { name: "the offer is the panel's row on a wide window too", file: CORE, find: OFFER_AT, put: OFFER_AT.replace(`at.width === "narrow" ? "row" : "bar"`, `"row"`) },
    { name: "the offer is the bar's item on a narrow window too", file: CORE, find: OFFER_AT, put: OFFER_AT.replace(`at.width === "narrow" ? "row" : "bar"`, `"bar"`) },
    { name: "the offer is made at every level", file: CORE, find: OFFER_AT, put: OFFER_AT.replace(`at.level !== "web" || !at.who`, "!at.who") },
    { name: "the bar's offer has no words", file: VIEW, find: `if (!up.firstChild) up.append(glyph(), el("span", {}, IMPROVE));`, put: `if (!up.firstChild) up.append(glyph(), el("span", {}, ""));` },
    { name: "the bar's offer has no mark", file: VIEW, find: `if (!up.firstChild) up.append(glyph(), el("span", {}, IMPROVE));`, put: `if (!up.firstChild) up.append(el("span", {}, IMPROVE));` },
    { name: "the bar's offer stands at the bar's left end", file: VIEW, find: "    up.style.left = `${fit.left}px`;", put: `    up.style.left = "0px";` },
    { name: "the bar's offer stands left of the middle", file: CORE, find: "const left = (bar.width - item[mode]) / 2;", put: "const left = (bar.width - item[mode]) / 3;" },
    { name: "the panel's offer has no words", file: VIEW, find: `el("span", { class: "name" }, IMPROVE)`, put: `el("span", { class: "name" }, "")` },
    { name: "the panel's offer has no mark", file: VIEW, find: `el("span", { class: "tri-box" }, glyph())`, put: `el("span", { class: "tri-box" })` },
    { name: "the panel's offer stands after the open apps", file: PANEL, find: "        ...panel.first,\n        ...apps,\n", put: "        ...apps,\n        ...panel.first,\n" },
    // ---- a question of Home's waits while the sheet is open ----
    { name: "a question is drawn under the open sheet", file: KEEP, find: "const waits = props.covered === true || (up !== undefined", put: "const waits = (up !== undefined" },
    { name: "a question that is covered is answered no for the person", file: KEEP, find: SEEN, put: `const say = () => (waits && props.covered ? void questions.answer("closed") : questions.seen(document.visibilityState === "visible"));` },
    { name: "the time a question was in view is counted through the time it was covered", file: KEEP, find: SEEN, put: `const say = () => questions.seen(document.visibilityState === "visible");` },
    { name: "the answers are not drawn dim for their moment", file: FRAME, find: "#signed-ask .row .press { animation: signed-held 1.25s steps(1, end); }", put: "#signed-ask .row .press { animation: none; }" },
    // ---- an error in the page ----
    { name: "the sheet throws while it is drawn", file: VIEW, find: "    const keeps = keepsOf(said.device);\n", put: `    ${THROW}    const keeps = keepsOf(said.device);\n` },
    { name: "the bar throws where it has no offer", file: VIEW, find: "    if (!shown) return void (up.hidden = true);\n", put: `    if (!shown) {\n        ${THROW}        return void (up.hidden = true);\n    }\n` },
];

await faultRun({ faults: FAULTS, walk: "improve-mock.mjs", me: "improve-faults.mjs", scratchName: "improve-view-faults" });
