// Plants faults, one at a time, in how the dock says how its window runs and in how the supervisor's frame takes
// that word: the dock's half (carry.ts `levelIs`, pwa-core.ts `levelTold`) and the frame's half, which is another
// package's (Supervisor ui: host/signed-dock.ts `isDockLevel` and `dockLevel`, host/frame.ts, and what of
// host/signed-rows.ts the word comes to). It says which tests each turns red. How it is run, and what it says:
// unit-faults.mjs.
//
//   node src/level.faults.mjs [home|frame] [a word of a fault's name]      (from packages/user/Home/ui; Node 22, offline)
import { unitFaultRun } from "./unit-faults.mjs";

// ---- the dock's half ----
const CARRY = "src/carry.ts";
const CORE = "src/pwa-core.ts";
const NOW = "    let levelNow: Level | undefined;\n";
const GUARD = "if (!frameAnswers || levelNow === levelSaid) return;";
const POST = `deps.post({ type: REQUEST, channel: OWN, action: "level", level: levelNow });`;
const UP = "            for (const told of awaitsHello.splice(0)) told(names);\n            sayLevel();\n";
const IS = "            levelNow = level;\n            sayLevel();\n";
const TOLD = "    const say = () => tell(page.level);\n    say();\n    page.onChange(say);\n";

const HOME = [
    ["the level is said before the frame is up", CARRY, GUARD, "if (levelNow === levelSaid) return;"],
    ["the level is not said when the frame comes up", CARRY, UP, "            for (const told of awaitsHello.splice(0)) told(names);\n"],
    ["the level is said again where it is what it was", CARRY, GUARD, "if (!frameAnswers) return;"],
    ["a change of the level is not said", CARRY, IS, "            levelNow = level;\n"],
    ["only the first level the frame was told is ever said", CARRY, GUARD, "if (!frameAnswers || levelSaid !== undefined) return;"],
    ["the level the page said first is the one it keeps", CARRY, IS, "            levelNow ??= level;\n            sayLevel();\n"],
    ["the level is said only to a frame whose hello names the record", CARRY, GUARD, `if (!frameAnswers?.includes("signed") || levelNow === levelSaid) return;`],
    ["a frame is told a level where the page said none", CARRY, NOW, `    let levelNow: Level | undefined = "web";\n`],
    ["the word is sent with an id, as a thing to be answered", CARRY, POST, `deps.post({ type: REQUEST, channel: OWN, action: "level", id: 1, level: levelNow });`],
    ["the word is sent on a channel that is not the dock's own", CARRY, POST, `deps.post({ type: REQUEST, channel: "dock/level", action: "level", level: levelNow });`],
    ["the word is sent as another action", CARRY, POST, `deps.post({ type: REQUEST, channel: OWN, action: "levels", level: levelNow });`],
    ["the word is sent without the level", CARRY, POST, `deps.post({ type: REQUEST, channel: OWN, action: "level" });`],
    ["every level is said as a browser tab", CARRY, POST, `deps.post({ type: REQUEST, channel: OWN, action: "level", level: "web" });`],
    ["the page does not tell its level at once", CORE, TOLD, "    const say = () => tell(page.level);\n    page.onChange(say);\n"],
    ["the page does not tell its level at a change", CORE, TOLD, "    const say = () => tell(page.level);\n    say();\n"],
    ["the page tells the level it first had, at every change", CORE, TOLD, "    const first = page.level;\n    const say = () => tell(first);\n    say();\n    page.onChange(say);\n"],
];

// ---- the frame's half (Supervisor ui) ----
const DOCK = "src/host/signed-dock.ts";
const FRAME = "src/host/frame.ts";
const ROWS = "src/host/signed-rows.ts";
const LIBRARY = "../../CommonApi/common/packages/common-lib/src/messaging/client-plugin.ts";
const SHAPE = `return !!m && m.type === CLIENT_PLUGIN_REQUEST && m.channel === DOCK_CHANNEL && m.action === "level";`;
const TAKEN = "if (isDockTop(deps, event.origin, event.source)) tell(event.data.level);";
const TOP = "!!source && source === deps.frame.parent && deps.frame.parent === deps.frame.top && serviceFromOrigin(origin, deps.mine) === DOCK_APP;";
const HANDLED = ": isDockLevel(event.data) && dockLevelSaid(event)),";
const KEPT = "rows.tellLevel(level)";
const LEVELS = `const LEVELS: ReadonlySet<unknown> = new Set(["web", "installed", "light", "full"]);`;
const TELL = "export const tellLevel = (word: unknown): void => void (told = LEVELS.has(word) ? (word as Level) : undefined);";
const tell = (taken) => `export const tellLevel = (word: unknown): void => void (told = ${taken});`;
const SAID = `return keptHere(persisted, told) ? true : persisted === false || told === "web" ? false : undefined;`;
const HERE = `persisted === true || (level !== undefined && level !== "web");`;
const LIVE_STOP = `(data.action === "live-stop" && typeof data.id === "number") ||`;
const without = (level) => ["the frame does not know the level " + level, ROWS, LEVELS, LEVELS.replace(`"${level}", `, "").replace(`, "${level}"]`, "]")];

const AT_FRAME = [
    ["the word is taken on any channel", DOCK, SHAPE, `return !!m && m.type === CLIENT_PLUGIN_REQUEST && m.action === "level";`],
    ["any action of the dock's whose name begins so is taken for the word", DOCK, SHAPE, `return !!m && m.type === CLIENT_PLUGIN_REQUEST && m.channel === DOCK_CHANNEL && String(m.action).startsWith("level");`],
    ["a message of another type is taken for the word", DOCK, SHAPE, `return !!m && m.channel === DOCK_CHANNEL && m.action === "level";`],
    ["what is no message at all is looked into", DOCK, SHAPE, `return m!.type === CLIENT_PLUGIN_REQUEST && m!.channel === DOCK_CHANNEL && m!.action === "level";`],
    ["the word's shape holds the level to text", DOCK, SHAPE, `return !!m && m.type === CLIENT_PLUGIN_REQUEST && m.channel === DOCK_CHANNEL && m.action === "level" && typeof (m as { level?: unknown }).level === "string";`],
    ["the page library takes the word for a request of its own", LIBRARY, LIVE_STOP, `${LIVE_STOP} data.action === "level" ||`],
    ["the word is believed from anybody", DOCK, TAKEN, "tell(event.data.level);"],
    ["the word is believed from any origin", DOCK, TOP, "!!source && source === deps.frame.parent && deps.frame.parent === deps.frame.top;"],
    ["the word is believed from any window at the dock's origin", DOCK, TOP, "!!source && deps.frame.parent === deps.frame.top && serviceFromOrigin(origin, deps.mine) === DOCK_APP;"],
    ["the word is believed from the dock's page inside another window", DOCK, TOP, "!!source && source === deps.frame.parent && serviceFromOrigin(origin, deps.mine) === DOCK_APP;"],
    ["the dock is answered for the word", DOCK, TAKEN, `if (isDockTop(deps, event.origin, event.source)) (tell(event.data.level), (event.source as Window).postMessage({ type: "CLIENT_PLUGIN_MESSAGE", channel: "dock", payload: { kind: "reply", ok: true } }, event.origin));`],
    ["the frame drops the word", FRAME, HANDLED, ": false),"],
    ["the frame keeps nothing of the word", FRAME, KEPT, "void rows"],
    ["the frame keeps a level of its own for every word", FRAME, KEPT, `rows.tellLevel("installed")`],
    without("web"),
    without("installed"),
    without("light"),
    without("full"),
    ["a word that is none of the four leaves what was told", ROWS, TELL, tell("LEVELS.has(word) ? (word as Level) : told")],
    ["any text is taken for a level", ROWS, TELL, tell(`typeof word === "string" ? (word as Level) : undefined`)],
    ["a number is taken for a level", ROWS, TELL, tell(`LEVELS.has(word) || typeof word === "number" ? (word as Level) : undefined`)],
    ["a list that holds a level is taken for it", ROWS, TELL, tell("LEVELS.has(String(word)) ? (String(word) as Level) : undefined")],
    ["a browser tab says nothing of the storage", ROWS, SAID, "return keptHere(persisted, told) ? true : persisted === false ? false : undefined;"],
    ["a browser tab says everything is kept", ROWS, HERE, "persisted === true || level !== undefined;"],
    ["no level says everything is kept", ROWS, HERE, "persisted === true;"],
];

unitFaultRun({
    sets: [
        { name: "home", tests: ["src/carry-level.test.ts"], faults: HOME },
        { name: "frame", pkg: "../../Supervisor/ui", tests: ["src/host/frame-signed-level.test.ts"], faults: AT_FRAME },
    ],
    scratchName: "level-faults",
});
