// Plants faults, one at a time, in how the dock carries "how much of the record of what was sent this device keeps"
// (carry.ts: a page's `signed` with its marks, the question before a limit is lowered and the dock's answer to it;
// hooks-live.ts: the live hooks on it; and what of signed-wire.ts and signed-keep-core.ts the way from the frame's
// word to the sheet goes through), and says which tests each turns red. How it is run, and what it says:
// unit-faults.mjs.
//
//   node src/carry-signed-keep.faults.mjs [a part's name] [a word of a fault's name]      (from packages/user/Home/ui; Node 22, offline)
import { unitFaultRun } from "./unit-faults.mjs";

const CARRY = "src/carry.ts";
const LIVE = "src/hooks-live.ts";
const WIRE = "src/signed-wire.ts";
const KEEPER = "src/signed-keep-core.ts";

// ---- a page's `signed` (carry.ts `from`) ----
const MARKS = `(["before", "limit", "at", "name", "whole", "ask", "space", "keep"] as const)`;
const without = (mark) => MARKS.replace(`"${mark}", `, "").replace(`, "${mark}"]`, "]");
const HELD = "if (!isClientPluginRequest(request) || request.action !== SIGNED) return true;";
const POSTED = "deps.post(request.keep ? { ...request, keep: { keepDays: request.keep.keepDays, quota: request.keep.quota } } : request);";
// ---- what the frame says (carry.ts `back`) ----
const TO_PAGE = "if (BACK.has(kind) || (channel.terminal && BACK_TO_TERMINAL.has(kind))) deps.tell(channel.page, { type: MESSAGE, channel: channel.own, payload: m.payload });";
/** The page is told the frame's answer with each row made anew by `row`, and everything else as it came. */
const reshaped = (row) => TO_PAGE.replace("payload: m.payload });", `payload: kind === SIGNED && Array.isArray((m.payload as any).rows) ? { ...m.payload, rows: (m.payload as any).rows.map((row: any) => (${row})) } : m.payload });`);
const ANSWERED = "if (kind === SIGNED && (m.payload as { asking?: unknown }).asking !== true) keepAnswered(m.channel, (m.payload as { id?: unknown }).id);";
const ROUTED = `if (m.payload.kind === "dock-signed-keep" || m.payload.kind === "dock-signed-keep-over") return keepQuestion(m.channel, m.payload);`;
// ---- the question (carry.ts `keepQuestion`, `keepOver`, `keepAnswered`) ----
const OVER_HERE = "if (!over || keepUp.get(upKey(over))?.channel !== name) return;";
const OVER_GONE = "            keepUp.delete(upKey(over));\n            return tellKeep(over);";
const SHAPE = "const asked = signedKeepAskedOf(payload);";
const NOT_SHAPED = `if (!asked) return deps.dropped?.("a question about keeping less of the record of what was sent that is not in its shape was dropped");`;
const NO_PAGE = "if (!channel || channel.terminal) return deps.dropped?.(`a question about keeping less of the record of what was sent, for ${asked.app}, came on a channel that is no page's of an app, and was dropped`);";
const OTHER_APP = "if (asked.app !== channel.app) return deps.dropped?.(`a question about keeping less of the record of what was sent, for ${asked.app}, came on a page of ${channel.app}, and was dropped`);";
const TWICE = "        if (keepUp.has(upKey(asked))) return;\n";
const REPLACED_FRAME = "if (up.asked.session !== asked.session) {";
const REPLACED = "else if (up.channel === name && up.asked.account === asked.account) keepUp.delete(key);";
const YES_READ = "        const yes = keepYes.get(name);\n";
/** Asked once more: the yes is used up in silence. Another question: the one the yes was given to is over. */
const YES_USED = "        if (again) keepYes.delete(name);\n        else keepYesOver(name);\n";
const AGAIN = "const again = yes !== undefined && yes.account === asked.account && sameKeep(yes.was, asked.was) && sameKeep(yes.asked, asked.asked);";
const UP = "        keepUp.set(upKey(asked), { channel: name, asked });\n";
const TOLD = "tellKeep(again ? { ...asked, again: true } : asked);";
const OVER_CHANNEL = "    const keepOver = (channel: string) => {\n        keepYesOver(channel);\n        keepAsked.delete(channel);\n";
/** The frame answered the last change of the page's that waited on the channel: the yes given there is used up, and its question over. */
const ANSWERED_OVER = "            keepAsked.delete(channel);\n            keepYesOver(channel);\n        }\n    };";
/** A yes the frame took where no change of the page's waits: over at once. */
const NOTHING_WAITS = "                if (!keepAsked.get(up.channel)?.size) keepYesOver(up.channel);\n";
const YES_OVER_TOLD = `tellKeep({ kind: "dock-signed-keep-over", session: yes.session, ask: yes.ask });`;
const OVER_TOLD = `            keepUp.delete(key);\n            tellKeep({ kind: "dock-signed-keep-over", session: up.asked.session, ask: up.asked.ask });\n        }\n    };`;
const USED_UP = `        if (typeof id !== "number" || !ids?.delete(id)) return;\n        if (!ids.size) {`;
const CLOSED = `            } else {\n                channels.delete(channel);\n                deps.post({ type: REQUEST, channel, action: "close" });\n                backgroundOver(channel);\n                signedOver(channel);\n                keepOver(channel);\n`;
const GONE = `            if (of.page === page) {\n                channels.delete(channel);\n                deps.post({ type: REQUEST, channel, action: "close" });\n                backgroundOver(channel);\n                signedOver(channel);\n                keepOver(channel);\n`;
// ---- the dock's answer (carry.ts `signedKeepAnswer`, `signedPost`, `signedWord`) ----
const STOPS = "return () => void keepTold.delete(onEvent);";
const NOT_UP_WHY = "            // (Never asked, over, asked again with other figures, or its page is gone: there is no question to answer.)\n";
const NOT_UP = `${NOT_UP_WHY}            if (!up) return Promise.resolve({ ok: false, why: "not-a-page" });`;
const KEY = "            const key = upKey(up.asked);\n";
const SENT = `return signedPost(up.channel, --answerId, yes ? { action: "signed-keep-yes", ask: up.asked.ask, shown_ms } : { action: "signed-keep-no", ask: up.asked.ask }, undefined, (said) => {`;
const TAKEN = `                if (keepUp.get(key) !== up || !(said.ok || said.why === "not-asked")) return;\n                keepUp.delete(key);\n                if (!said.ok || !yes) return;\n`;
const WORD = "        waits.heard?.(said);\n        waits.resolve(said);\n        return true;\n";
const WORD_CHANNEL = "        const waits = signedWaits.get(id);\n        if (!waits || waits.channel !== channel) return false;";
const NO_WORD = `                signedWaits.delete(id);\n                resolve({ ok: false, why: "no-answer" });\n            }, ASK_WAIT_MS);`;
// ---- the frame's words (signed-wire.ts) ----
const WHYS = `const WHYS: readonly SignedWhy[] = ["not-the-dock", "not-signed-in", "not-this-app", "not-a-line", "too-soon", "not-asked", "unavailable"];`;
const unknown = (why) => [`the frame's refusal "${why}" is not a word the dock knows`, WIRE, WHYS, WHYS.replace(`"${why}", `, "").replace(`, "${why}"]`, "]")];
// ---- the live hooks (hooks-live.ts) ----
const LIVE_ANSWER = `signedKeepAnswer: (of, yes, shown_ms) => (door ? door.signedKeepAnswer(of, yes, shown_ms) : Promise.resolve({ ok: false, why: "no-answer" })),`;
const LIVE_HEARS = "            keepUnheard = now.signedKeepHeard((event) => {\n                for (const hear of [...keepHearers]) hear(event);\n            });\n";
const LIVE_UNHEARD = "            keepUnheard?.();\n";
const LIVE_STOPS = "return () => void keepHearers.delete(onEvent);";
// ---- the keeper of the sheet's question (signed-keep-core.ts) ----
const HOLD = "if (entry.refused !== undefined || shown < SIGNED_HOLD_MS) return false;";
const REFUSED = `                if (word.why !== "too-soon") entry.refused = word.why;`;
const YES_TAKEN = "if (word.ok) return void (entry.taken = true);";
const CLOSING = "if (entry.refused === undefined || !GONE.includes(entry.refused)) void hooks.signedKeepAnswer(asked, false, shown).catch(() => undefined);";
const SAME_APP = "const had = line.find((entry) => entry.shown.app === event.app && entry.shown.account === event.account && entry.refused === undefined);";

const FAULTS = [
    // ---- a page's `signed`, with its marks ----
    ["`whole` is left out and the rest sent on: a reading of that row without its bytes", CARRY, MARKS, without("whole")],
    ["`space` is left out and the rest sent on: a plain reading of rows", CARRY, MARKS, without("space")],
    ["`keep` is left out and the rest sent on: a plain reading of rows", CARRY, MARKS, without("keep")],
    ["the page's press to be asked (`ask`) is left out of a plain reading", CARRY, MARKS, without("ask")],
    ["where a plain reading starts (`before`) is left out", CARRY, MARKS, without("before")],
    ["the row a plain reading names (`name`) is left out", CARRY, MARKS, without("name")],
    ["a request is not held to the page library's shape before it goes", CARRY, HELD, "if (false) return true;"],
    ["a request that is not in shape is answered to the page instead of not carried", CARRY, HELD, `if (!isClientPluginRequest(request) || request.action !== SIGNED) return deps.tell(page, { type: MESSAGE, channel: m.channel, payload: { kind: "signed", id: m.id, ok: false, code: "refused", message: "not a request" } }), true;`],
    ["a change of the settings goes on with everything the page wrote beside its two numbers", CARRY, POSTED, "deps.post(request);"],
    ["a change of the settings goes on with its days only", CARRY, POSTED, "deps.post(request.keep ? { ...request, keep: { keepDays: request.keep.keepDays, quota: 0 } } : request);"],
    ["every reading is sent on as one for the whole row", CARRY, POSTED, "deps.post(request.keep ? { ...request, keep: { keepDays: request.keep.keepDays, quota: request.keep.quota } } : { ...request, whole: true });"],
    // ---- what the frame answers a page ----
    ["a whole row is passed back without the bytes of its actions", CARRY, TO_PAGE, reshaped("{ ...row, actions: row.actions.map(({ data, ...rest }: any) => rest) }")],
    ["a whole row is passed back with the bytes of its actions cut short", CARRY, TO_PAGE, reshaped("{ ...row, actions: row.actions.map((action: any) => (action.data ? { ...action, data: action.data.slice(0, 16) } : action)) }")],
    ["a whole row is passed back with its actions in another order", CARRY, TO_PAGE, reshaped("{ ...row, actions: [...row.actions].reverse() }")],
    ["a whole row is passed back with one action's bytes in the place of another's", CARRY, TO_PAGE, reshaped("{ ...row, actions: row.actions.map((action: any, at: number, all: any[]) => (action.data ? { ...action, data: all[0].data } : action)) }")],
    ["a whole row is passed back without the bytes that were sent", CARRY, TO_PAGE, reshaped("(({ bytes, ...rest }: any) => rest)(row)")],
    ["a whole row is passed back without what the node answered of it", CARRY, TO_PAGE, reshaped("(({ state, ...rest }: any) => rest)(row)")],
    ["a page is told the frame's answer under the frame's name for its channel", CARRY, TO_PAGE, TO_PAGE.replace("channel: channel.own,", "channel: m.channel,")],
    ["the space is passed back without whether everything is kept here", CARRY, TO_PAGE, TO_PAGE.replace("payload: m.payload });", "payload: kind === SIGNED && (m.payload as any).space ? { ...m.payload, space: (({ kept, ...rest }: any) => rest)((m.payload as any).space) } : m.payload });")],
    ["a page is not told that its request waits while the person is asked", CARRY, ANSWERED, `${ANSWERED}\n            if (kind === SIGNED && (m.payload as { asking?: unknown }).asking === true) return;`],
    ["a page is not told the frame's refusal of its request", CARRY, ANSWERED, `${ANSWERED}\n            if (kind === SIGNED && (m.payload as { ok?: unknown }).ok === false) return;`],
    // ---- the question before a limit is lowered ----
    ["the question is heard by nobody", CARRY, TOLD, "void again;"],
    ["the question is handed to the page that asked for the change as well", CARRY, UP, `${UP}        deps.tell(channel.page, { type: MESSAGE, channel: channel.own, payload: asked });\n`],
    ["the dock answers the question yes by itself", CARRY, UP, `${UP}        deps.post({ type: REQUEST, channel: name, id: --answerId, action: "signed-keep-yes", ask: asked.ask, shown_ms: 1200 });\n`],
    ["the question is not looked for among what the frame says by itself", CARRY, ROUTED, `if (m.payload.kind === "dock-signed-keep-over") return keepQuestion(m.channel, m.payload);`],
    ["a question is not held to its shape", CARRY, SHAPE, "const asked = payload as SignedKeepAsked;"],
    ["a question that is not in its shape is dropped and nothing is said in the log", CARRY, NOT_SHAPED, "if (!asked) return;"],
    ["a question for another app than the page's is taken", CARRY, OTHER_APP, "if (false) return;"],
    ["a question for another app than the page's is dropped and nothing is said in the log", CARRY, OTHER_APP, "if (asked.app !== channel.app) return;"],
    ["a question on the terminal page's channel is held to the rule of an app's page", CARRY, NO_PAGE, NO_PAGE.replace("if (!channel || channel.terminal)", "if (!channel)")],
    ["a question on a channel that is no page's is dropped and nothing is said in the log", CARRY, NO_PAGE, "if (!channel || channel.terminal) return;"],
    ["a question said a second time is heard a second time", CARRY, TWICE, ""],
    ["the frame's word that a question is over is taken on any channel", CARRY, OVER_HERE, "if (!over || !keepUp.has(upKey(over))) return;"],
    ["the frame's word that a question is over is taken for one that is not up", CARRY, OVER_HERE, "if (!over) return;"],
    ["a question that is over is still up: it can be answered", CARRY, OVER_GONE, "            return tellKeep(over);"],
    ["nobody is told that a question is over", CARRY, OVER_GONE, "            keepUp.delete(upKey(over));\n            return;"],
    ["a channel that the page closes leaves its question up", CARRY, CLOSED, CLOSED.replace("                keepOver(channel);\n", "")],
    ["a page that is gone leaves its question up", CARRY, GONE, GONE.replace("                keepOver(channel);\n", "")],
    ["a channel that closes takes its question down and nobody is told", CARRY, OVER_TOLD, "            keepUp.delete(key);\n        }\n    };"],
    ["whoever stopped hearing still hears", CARRY, STOPS, "return () => undefined;"],
    ["a question that comes again leaves the one before it up as well", CARRY, REPLACED, "else void 0;"],
    ["one question at a time for the whole dock: another app's takes the place of the one that is up", CARRY, REPLACED, "else if (up.asked.account === asked.account) keepUp.delete(key);"],
    ["a question of a frame that was replaced stays up", CARRY, REPLACED_FRAME, "if (false) {"],
    // ---- the dock's answer ----
    ["a yes is sent without how long the question was in view", CARRY, SENT, SENT.replace(`{ action: "signed-keep-yes", ask: up.asked.ask, shown_ms }`, `{ action: "signed-keep-yes", ask: up.asked.ask }`)],
    ["a yes is sent with a time of the dock's own", CARRY, SENT, SENT.replace(`{ action: "signed-keep-yes", ask: up.asked.ask, shown_ms }`, `{ action: "signed-keep-yes", ask: up.asked.ask, shown_ms: Math.max(shown_ms, 1200) }`)],
    ["a no is sent with a time", CARRY, SENT, SENT.replace(`{ action: "signed-keep-no", ask: up.asked.ask }`, `{ action: "signed-keep-no", ask: up.asked.ask, shown_ms }`)],
    ["a no is sent as a yes", CARRY, SENT, SENT.replace(`{ action: "signed-keep-no", ask: up.asked.ask }`, `{ action: "signed-keep-yes", ask: up.asked.ask, shown_ms }`)],
    ["the answer names the question that was asked first", CARRY, SENT, SENT.replaceAll("ask: up.asked.ask", "ask: 1")],
    ["the answer is sent on the dock's own channel", CARRY, SENT, SENT.replace("signedPost(up.channel,", "signedPost(OWN,")],
    ["the answer is sent under an id a page's own request can have", CARRY, SENT, SENT.replace("--answerId", "-(--answerId)")],
    ["a question that is not up is answered as taken", CARRY, NOT_UP, `${NOT_UP_WHY}            if (!up) return Promise.resolve({ ok: true });`],
    ["a question that is not up is said to have had no answer", CARRY, NOT_UP, `${NOT_UP_WHY}            if (!up) return Promise.resolve({ ok: false, why: "no-answer" });`],
    ["an answer the frame took leaves the question up", CARRY, TAKEN, TAKEN.replace("                keepUp.delete(key);\n", "")],
    ["a refusal takes the question down", CARRY, TAKEN, TAKEN.replace(`if (keepUp.get(key) !== up || !(said.ok || said.why === "not-asked")) return;`, "if (keepUp.get(key) !== up) return;")],
    ["the frame's word that it has no such question leaves it up here", CARRY, TAKEN, TAKEN.replace(` || said.why === "not-asked"`, "")],
    ["the frame's word that it has no such question is told as an end of the question", CARRY, TAKEN, TAKEN.replace("                keepUp.delete(key);\n", `                keepUp.delete(key);\n                if (!said.ok) tellKeep({ kind: "dock-signed-keep-over", session: up.asked.session, ask: up.asked.ask });\n`)],
    ["the frame's word on the dock's answer is passed to the page as well", CARRY, WORD, "        waits.heard?.(said);\n        waits.resolve(said);\n        return false;\n"],
    ["the frame's word on another channel is taken for the answer", CARRY, WORD_CHANNEL, "        const waits = signedWaits.get(id);\n        if (!waits) return false;"],
    ["no word from the frame in time is taken for its yes", CARRY, NO_WORD, NO_WORD.replace(`resolve({ ok: false, why: "no-answer" });`, "resolve({ ok: true });")],
    ["the wait for the frame's word ends before its time", CARRY, NO_WORD, NO_WORD.replace("}, ASK_WAIT_MS);", "}, ASK_WAIT_MS - 1);")],
    ["the wait for the frame's word never ends", CARRY, NO_WORD, NO_WORD.replace("}, ASK_WAIT_MS);", "}, 2 ** 31 - 1);")],
    unknown("not-the-dock"),
    unknown("not-signed-in"),
    unknown("not-a-line"),
    unknown("too-soon"),
    unknown("not-asked"),
    unknown("unavailable"),
    // ---- asked again ----
    ["a question that comes once more after a yes is not marked", CARRY, TOLD, "tellKeep(asked);"],
    ["every question is marked as asked again", CARRY, AGAIN, "const again = true;"],
    ["a yes marks every later question on that channel, not the next one only", CARRY, YES_USED, "        if (!again) keepYesOver(name);\n"],
    ["a no marks the next question as asked again", CARRY, TAKEN, TAKEN.replace("if (!said.ok || !yes) return;", "if (!said.ok) return;")],
    ["a yes marks the next question when it is sent, taken or not", CARRY, KEY, `${KEY}            if (yes) keepYes.set(up.channel, up.asked);\n`],
    ["a question for other settings than the yes was given to is marked", CARRY, AGAIN, AGAIN.replace(" && sameKeep(yes.asked, asked.asked)", "")],
    ["a question from other settings than the yes was given at is marked", CARRY, AGAIN, AGAIN.replace(" && sameKeep(yes.was, asked.was)", "")],
    ["a question about another account's records is marked", CARRY, AGAIN, AGAIN.replace(" && yes.account === asked.account", "")],
    ["the frame's answer to the page's change does not use the yes up", CARRY, ANSWERED, "void keepAnswered;"],
    ["the word that the request waits uses the yes up", CARRY, ANSWERED, ANSWERED.replace("(m.payload as { asking?: unknown }).asking !== true", "true")],
    ["the frame's answer to any request of that page's uses the yes up", CARRY, USED_UP, `        if (typeof id !== "number") return;\n        ids?.delete(id);\n        if (true) {`],
    ["the answer to one change uses up the yes given to another that still waits", CARRY, USED_UP, `        if (typeof id !== "number" || !ids?.delete(id)) return;\n        if (true) {`],
    ["a yes given on one page's channel marks the question on another's", CARRY, YES_READ, "        const yes = keepYes.get(name) ?? [...keepYes.values()][0];\n"],
    ["a yes outlives the channel it was given on", CARRY, OVER_CHANNEL, OVER_CHANNEL.replace("        keepYesOver(channel);\n", "")],
    // ---- when the question a yes was given to is over ----
    ["the question a yes was given to is said to be over at once, though the page's change waits", CARRY, NOTHING_WAITS, "                keepYesOver(up.channel);\n"],
    ["a yes the frame took where nothing waits is never said to be over", CARRY, NOTHING_WAITS, ""],
    ["the frame's answer to the page's change uses the yes up without a word", CARRY, ANSWERED_OVER, ANSWERED_OVER.replace("keepYesOver(channel);", "keepYes.delete(channel);")],
    ["the question that comes once more is said to be over first", CARRY, YES_USED, "        keepYesOver(name);\n"],
    ["another change on the channel leaves the question the yes was given to up", CARRY, YES_USED, "        keepYes.delete(name);\n"],
    ["the yes is forgotten with its channel, without a word", CARRY, OVER_CHANNEL, OVER_CHANNEL.replace("keepYesOver(channel);", "keepYes.delete(channel);")],
    ["the question said to be over after a yes is another than the yes was given to", CARRY, YES_OVER_TOLD, YES_OVER_TOLD.replace("ask: yes.ask", "ask: yes.ask + 1")],
    ["the changes a channel had not been answered outlive it", CARRY, OVER_CHANNEL, OVER_CHANNEL.replace("        keepAsked.delete(channel);\n", "")],
    // ---- the live hooks ----
    ["the live hooks send the answer with no time in view", LIVE, LIVE_ANSWER, LIVE_ANSWER.replace("door.signedKeepAnswer(of, yes, shown_ms)", "door.signedKeepAnswer(of, yes, 0)")],
    ["the live hooks send a no as a yes", LIVE, LIVE_ANSWER, LIVE_ANSWER.replace("door.signedKeepAnswer(of, yes, shown_ms)", "door.signedKeepAnswer(of, true, shown_ms)")],
    ["the live hooks say an answer was taken where there is no supervisor", LIVE, LIVE_ANSWER, LIVE_ANSWER.replace(`Promise.resolve({ ok: false, why: "no-answer" })`, "Promise.resolve({ ok: true })")],
    ["the live hooks hand the frame's questions to nobody", LIVE, LIVE_HEARS, "            keepUnheard = now.signedKeepHeard(() => undefined);\n"],
    ["the live hooks go on hearing the frame they were connected to before", LIVE, LIVE_UNHEARD, ""],
    ["whoever stopped hearing the live hooks still hears", LIVE, LIVE_STOPS, "return () => undefined;"],
    // ---- the keeper of the sheet's question, on the way from the frame's word to the sheet ----
    ["a yes is taken before the question was in view for its moment", KEEPER, HOLD, "if (entry.refused !== undefined) return false;"],
    ["a refusal as too soon is shown as a yes that was not taken", KEEPER, REFUSED, "                entry.refused = word.why;"],
    ["a refusal is not shown: the question stays as if nothing was said", KEEPER, REFUSED, "                void 0;"],
    ["the sheet goes as soon as the frame has taken the yes", KEEPER, YES_TAKEN, "if (word.ok) {\n                    sending = false;\n                    line = line.filter((one) => one !== entry);\n                    return drawn();\n                }"],
    ["closing the sheet that says a yes was not taken tells the frame nothing", KEEPER, CLOSING, "if (entry.refused === undefined) void hooks.signedKeepAnswer(asked, false, shown).catch(() => undefined);"],
    ["another app's question takes the place of the one that is up", KEEPER, SAME_APP, "const had = line.find((entry) => entry.refused === undefined);"],
];

unitFaultRun({ sets: [{ name: "carry", tests: ["src/carry-signed-keep.test.ts"], faults: FAULTS }], scratchName: "carry-signed-keep-faults" });
