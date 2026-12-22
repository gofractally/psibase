// Plants faults, one at a time, in the dock's one offer of a better way as it is drawn (improve-view.ts) and in the
// words of the warning it gives in a browser tab (ways-core.ts), and says which tests each turns red. How it is run,
// and what it says: unit-faults.mjs.
//
//   node src/improve.faults.mjs [a part's name] [a word of a fault's name]      (from packages/user/Home/ui; Node 22, offline)
import { unitFaultRun } from "./unit-faults.mjs";

const VIEW = "src/improve-view.ts";
const WORDS = "src/ways-core.ts";

const HERE = `        el("p", { class: "up-here", id: "improve-here" }, say(hereOf(said.level, said.device), said.host)),\n`;
const WARN = `        ...(warning ? [el("p", { class: "up-warn", id: "improve-warn" }, glyph(), el("span", {}, warning))] : []),\n`;
const WARN_COMMENT = "        // (IN A BROWSER TAB ONLY: what may be lost there, and the two ways out, which are the two cards under it.)\n";
const TAG = `...(said.level === "web" ? [el("span", { class: "up-tag" }, "Next step")] : []),`;
const NET = `el("p", { class: "up-net", id: "improve-net" }, ...(said.logo ? [el("img", { class: "up-logo", src: said.logo, alt: "" })] : []), el("b", {}, said.network)),`;
const GAINS = `...installedGains(said.shellKept).map((gain) => el("li", gain.lesser ? { class: "up-lesser" } : {}, gain.text))),`;
const LEAD = `el("li", { class: "up-lead" }, el("b", {}, keeps.title), " ", keeps.text), `;
const MODE = `el("div", { class: "up-mode", "data-mode": mode.id }, el("b", {}, mode.title), el("span", {}, say(mode.brief, said.host)), ...(mode.built ? [] : [el("i", {}, NOT_BUILT)]))`;
const FOOT = `said.download ?? el("p", { id: "improve-elsewhere" }, el("b", {}, APP.elsewhere.lead), " ", APP.elsewhere.rest(said.network)),`;
const DONE = `el("button", { class: "up-done", type: "button", "data-pwa": IMPROVE_CLOSES }, "Done")`;
const ROW = `el("button", { class: "item", type: "button", id: "pwa-improve", "data-pwa": IMPROVE_OPENS, "aria-haspopup": "dialog" }, el("span", { class: "tri-box" }, glyph()), el("span", { class: "name" }, IMPROVE), el("span", { class: "grow" }), el("span", { class: "dim", "aria-hidden": "true" }, "›"));`;
const CARDS = `el(\n            "div",\n            { class: "up-cards" },\n`;
const HERE_WEB = `export const HERE_WEB = "You are here: Web, a browser tab. It works, but you take the word of the {provider} for everything.";`;
const WARNING = `export const HISTORY_WARNING = "Your history on this device may be lost in a browser tab. Install the app or run a full node to keep it.";`;
const WARNING_OF = `(level === "web" ? HISTORY_WARNING : undefined);`;

const FAULTS = [
    // ---- the words (ways-core.ts) ----
    ["the warning does not say that anything may be lost", WORDS, WARNING, `export const HISTORY_WARNING = "A browser tab keeps less. Install the app or run a full node to keep it.";`],
    ["the warning names one way out", WORDS, WARNING, `export const HISTORY_WARNING = "Your history on this device may be lost in a browser tab. Install the app to keep it.";`],
    ["the warning says the history will be lost", WORDS, WARNING, WARNING.replace("may be lost", "will be lost")],
    ["the warning is given at every level but a browser tab", WORDS, WARNING_OF, `(level !== "web" ? HISTORY_WARNING : undefined);`],
    ["the warning is given in the installed app too", WORDS, WARNING_OF, `(level === "web" || level === "installed" ? HISTORY_WARNING : undefined);`],
    ["the warning is given on a node of the person's own too", WORDS, WARNING_OF, `(level !== "installed" ? HISTORY_WARNING : undefined);`],
    ["the line that says where the person is says what may be lost a second time", WORDS, HERE_WEB, `export const HERE_WEB = "You are here: Web, a browser tab. It works, but what the browser keeps for you may be lost, and you take the word of the {provider} for everything.";`],
    ["the line that says where the person is does not say whose word they take", WORDS, HERE_WEB, `export const HERE_WEB = "You are here: Web, a browser tab.";`],
    // ---- the sheet (improve-view.ts) ----
    ["the sheet has no warning", VIEW, WARN, ""],
    ["the sheet's warning is not asked of the level: it is always there", VIEW, "const warning = warningOf(said.level);", `const warning = warningOf("web");`],
    ["the warning stands before the line that says where the person is", VIEW, `${HERE}${WARN_COMMENT}${WARN}`, `${WARN}${HERE}${WARN_COMMENT}`],
    ["the warning has no triangle", VIEW, WARN, WARN.replace("glyph(), ", "")],
    ["the warning's triangle stands after its words", VIEW, WARN, WARN.replace(`glyph(), el("span", {}, warning)`, `el("span", {}, warning), glyph()`)],
    ["the warning is said a second time under the installed card's title", VIEW, LEAD, `${LEAD}...(warning ? [el("li", {}, warning)] : []), `],
    ["who the provider is is not said", VIEW, HERE, HERE.replace("say(hereOf(said.level, said.device), said.host)", "hereOf(said.level, said.device)")],
    ["the sheet says of every device that it is a browser tab", VIEW, HERE, HERE.replace("hereOf(said.level, said.device)", `hereOf("web", said.device)`)],
    ["installing is marked the next step at every level", VIEW, TAG, `...[el("span", { class: "up-tag" }, "Next step")],`],
    ["installing is not marked the next step", VIEW, TAG, ""],
    ["installing is called the same on every device", VIEW, "installTitle(said.device)", `installTitle({ userAgent: "", maxTouchPoints: 0 })`],
    ["the network's logo is not drawn", VIEW, NET, `el("p", { class: "up-net", id: "improve-net" }, el("b", {}, said.network)),`],
    ["the network's logo stands after its name", VIEW, NET, `el("p", { class: "up-net", id: "improve-net" }, el("b", {}, said.network), ...(said.logo ? [el("img", { class: "up-logo", src: said.logo, alt: "" })] : [])),`],
    ["the network is not named", VIEW, NET, NET.replace(`, el("b", {}, said.network)`, "")],
    ["what only a kept shell gives is said whether or not the shell is kept", VIEW, GAINS, GAINS.replace("installedGains(said.shellKept)", "installedGains(true)")],
    ["the first reason is not said first", VIEW, `${LEAD}${GAINS}`, `${GAINS.slice(0, -2)}, ${LEAD.slice(0, -2)}),`],
    ["the first reason is said for no browser in particular", VIEW, "const keeps = keepsOf(said.device);", `const keeps = keepsOf({ userAgent: "", maxTouchPoints: 0 });`],
    ["how to install is left out", VIEW, "                said.how,\n", ""],
    ["the download is never drawn", VIEW, FOOT, FOOT.replace("said.download ?? ", "")],
    ["with no download nothing says where the desktop app is had", VIEW, FOOT, `...(said.download ? [said.download] : []),`],
    ["the line that says where the desktop app is had names no network", VIEW, FOOT, FOOT.replace("APP.elsewhere.rest(said.network)", `APP.elsewhere.rest("")`)],
    ["the desktop app's card stands first", VIEW, CARDS, `((tag: "div", attrs: Record<string, string>, ...cards: Node[]) => el(tag, attrs, ...cards.reverse()))(\n            "div",\n            { class: "up-cards" },\n`],
    ["a mode that is not built is not marked so", VIEW, MODE, MODE.replace(`, ...(mode.built ? [] : [el("i", {}, NOT_BUILT)])`, "")],
    ["every mode is marked as not built", VIEW, MODE, MODE.replace("...(mode.built ? [] : [el(\"i\", {}, NOT_BUILT)])", `el("i", {}, NOT_BUILT)`)],
    ["a mode is not named", VIEW, MODE, MODE.replace("mode.title", `""`)],
    ["\"Done\" opens the sheet", VIEW, DONE, DONE.replace("IMPROVE_CLOSES", "IMPROVE_OPENS")],
    ["\"Done\" is called Close", VIEW, DONE, DONE.replace(`"Done"`, `"Close"`)],
    ["what closes the sheet has another name than the dock listens for", VIEW, `export const IMPROVE_CLOSES = "improve-close";`, `export const IMPROVE_CLOSES = "close";`],
    ["what opens the sheet has another name than the dock listens for", VIEW, `export const IMPROVE_OPENS = "improve";`, `export const IMPROVE_OPENS = "open";`],
    // ---- the row ----
    ["a press on the row closes the sheet", VIEW, ROW, ROW.replace("IMPROVE_OPENS", "IMPROVE_CLOSES")],
    ["the row has no triangle", VIEW, ROW, ROW.replace("glyph()", "")],
    ["the row's words stand before its triangle", VIEW, ROW, ROW.replace(`el("span", { class: "tri-box" }, glyph()), el("span", { class: "name" }, IMPROVE)`, `el("span", { class: "name" }, IMPROVE), el("span", { class: "tri-box" }, glyph())`)],
    ["the row says another thing than the bar's item", VIEW, ROW, ROW.replace(`el("span", { class: "name" }, IMPROVE)`, `el("span", { class: "name" }, "Install")`)],
    ["the row is not said to open a sheet", VIEW, ROW, ROW.replace(`, "aria-haspopup": "dialog"`, "")],
    ["the row has no chevron", VIEW, ROW, ROW.replace(`, el("span", { class: "dim", "aria-hidden": "true" }, "›")`, "")],
];

/** The words' own test file says of the web what the sheet says of it: its one test that holds the sheet's two lines is held here. */
const WORDS_FAULTS = [
    ["the warning does not say that anything may be lost", WORDS, WARNING, `export const HISTORY_WARNING = "A browser tab keeps less. Install the app or run a full node to keep it.";`],
    ["the line that says where the person is does not say whose word they take", WORDS, HERE_WEB, `export const HERE_WEB = "You are here: Web, a browser tab.";`],
];

unitFaultRun({
    sets: [
        { name: "improve", tests: ["src/improve-view.test.ts"], faults: FAULTS },
        { name: "words", tests: ["src/ways-core.test.ts"], held: /says the web trusts the provider for everything and may lose what the browser keeps/, faults: WORDS_FAULTS },
    ],
    scratchName: "improve-faults",
});
