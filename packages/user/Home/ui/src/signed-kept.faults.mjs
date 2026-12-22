// Plants faults, one at a time, in how Home keeps the answer to its question about the record across a load of its
// own page (signed-kept.ts), and says which tests each turns red. How it is run, and what it says: unit-faults.mjs.
//
//   node src/signed-kept.faults.mjs [kept] [a word of a fault's name]      (from packages/user/Home/ui; Node 22, offline)
import { unitFaultRun } from "./unit-faults.mjs";

const KEPT = "src/signed-kept.ts";

const MS = "export const SIGNED_KEPT_MS = 30_000;";
const KEY = "export const signedKeptKey = (account: string) => `psibase-home-signed-kept:${account}`;";
const SHAPE = `return !!kept && typeof kept === "object" && typeof kept.app === "string" && (kept.answer === "allow" || kept.answer === "deny") && typeof kept.shown_ms === "number" && Number.isFinite(kept.shown_ms) && kept.shown_ms >= 0 && typeof kept.at === "number" && Number.isFinite(kept.at);`;
const NO_STORE = "    if (!store) return hooks;\n";
const WRITE = `        try {
            if (kept.length) store.setItem(key, JSON.stringify(kept));
            else store.removeItem(key);
        } catch {
            // Nothing is kept.
        }
`;
const GET = `        try {
            text = store.getItem(key);
        } catch {
            return [];
        }
`;
const PARSE = `        try {
            list = JSON.parse(text);
        } catch {
            list = undefined;
        }
`;
const ALL = "const all = Array.isArray(list) && list.every(isKept) ? (list as Kept[]) : undefined;";
const FRESH = "const kept = (all ?? []).filter((one) => one.at <= now && now - one.at <= SIGNED_KEPT_MS);";
const TIDY = "        if (kept.length !== all?.length) write(kept);\n";
const SAME = "const left = all.filter((one) => !(one.app === kept.app && one.at === kept.at && one.answer === kept.answer));";
const SEND = "hooks.signedAnswer(of, kept.answer, kept.shown_ms).then(";
const TOOK = "            (said) => {\n                drop(kept);\n                return said;\n            },\n";
const FAILED = "            (why: unknown) => {\n                drop(kept);\n                throw why;\n            },\n";
const UNKNOWN = "            if (app === undefined) return hooks.signedAnswer(of, answer, shown_ms);\n";
const AT_PRESS = "            write([...read().filter((one) => one.app !== app), kept]);\n            return send(of, kept);\n";
const STAMP = "const kept: Kept = { app, answer, shown_ms, at: clock() };";
const OVER = "                    for (const one of [...given]) if (one.session === event.session && one.ask === event.ask) given.delete(one);\n                    return onEvent(event);\n";
const NOTE = "                apps.set(whichOf(event), event.app);\n";
const FIND = "const kept = read().find((one) => one.app === event.app);";
const NONE = "                if (!kept) return onEvent(event);\n";
const GIVEN = "                given.add(event);\n";
const AGAIN = "                void send(event, kept)\n";
const AFTER = "                        if (!given.delete(event) || taken) return;\n";

const FAULTS = [
    // ---- how long, whose ----
    ["an answer is kept longer than the supervisor waits before it asks again", KEPT, MS, "export const SIGNED_KEPT_MS = 90_000;"],
    ["an answer is kept for ten seconds", KEPT, MS, "export const SIGNED_KEPT_MS = 10_000;"],
    ["what is kept is everybody's who signs in to the tab", KEPT, KEY, "export const signedKeptKey = (_account: string) => `psibase-home-signed-kept`;"],
    ["an answer too old is given", KEPT, FRESH, "const kept = (all ?? []).filter((one) => one.at <= now);"],
    ["an answer is nothing a millisecond before its time is up", KEPT, FRESH, "const kept = (all ?? []).filter((one) => one.at <= now && now - one.at < SIGNED_KEPT_MS);"],
    ["an answer kept at a time that has not come is given", KEPT, FRESH, "const kept = (all ?? []).filter((one) => now - one.at <= SIGNED_KEPT_MS);"],
    ["what no longer counts is left in the tab", KEPT, TIDY, ""],
    ["the kept answer is given for any app's question", KEPT, FIND, "const kept = read()[0];"],
    ["an answer is kept for the app of the question before", KEPT, NOTE, "                if (!apps.size) apps.set(whichOf(event), event.app);\n                else apps.set(whichOf(event), [...apps.values()][0]);\n"],
    // ---- kept at the press ----
    ["nothing is kept", KEPT, AT_PRESS, "            return send(of, kept);\n"],
    ["an answer is kept only once the frame has said that it took it", KEPT, AT_PRESS, "            return hooks.signedAnswer(of, answer, shown_ms).then((said) => {\n                write([...read().filter((one) => one.app !== app), kept]);\n                return said;\n            });\n"],
    ["an answer is kept after it was handed to the frame", KEPT, AT_PRESS, "            const sent = send(of, kept);\n            write([...read().filter((one) => one.app !== app), kept]);\n            return sent;\n"],
    ["an app's answer, kept, takes every other app's out of the tab", KEPT, AT_PRESS, "            write([kept]);\n            return send(of, kept);\n"],
    ["an answer is kept as pressed at the start of time", KEPT, STAMP, "const kept: Kept = { app, answer, shown_ms, at: 0 };"],
    ["an answer is kept without how long the question was in view", KEPT, STAMP, "const kept: Kept = { app, answer, shown_ms: 0, at: clock() };"],
    ["every answer is kept as a yes", KEPT, STAMP, `const kept: Kept = { app, answer: "allow", shown_ms, at: clock() };`],
    ["an answer to a question that was not heard here is not handed on", KEPT, UNKNOWN, `            if (app === undefined) return Promise.resolve({ ok: false, why: "not-a-page" });\n`],
    // ---- given again ----
    ["the kept answer is given with no time in view", KEPT, SEND, "hooks.signedAnswer(of, kept.answer, 0).then("],
    ["a kept answer is given as a yes whatever was pressed", KEPT, SEND, `hooks.signedAnswer(of, "allow", kept.shown_ms).then(`],
    ["a kept answer is given as a no whatever was pressed", KEPT, SEND, `hooks.signedAnswer(of, "deny", kept.shown_ms).then(`],
    ["where the page was loaded again, a kept yes is given as a no", KEPT, AGAIN, `                void send(event, { ...kept, answer: "deny" })\n`],
    ["where the page was loaded again, the kept answer is given with a longer time in view than it had", KEPT, AGAIN, "                void send(event, { ...kept, shown_ms: kept.shown_ms + 1000 })\n"],
    ["the question is drawn beside the kept answer, at once", KEPT, GIVEN, "                given.add(event);\n                onEvent(event);\n"],
    ["a question with no kept answer is not drawn", KEPT, NONE, "                if (!kept) return;\n"],
    ["a question is drawn though a kept answer waits for it", KEPT, NONE, "                if (kept || !kept) return onEvent(event);\n"],
    // ---- the frame's word ----
    ["the frame's word does not end what is kept", KEPT, TOOK, "            (said) => said,\n"],
    ["where the frame fails, what is kept stays", KEPT, FAILED, "            (why: unknown) => {\n                throw why;\n            },\n"],
    ["the frame's word on one answer ends every answer kept", KEPT, SAME, "const left: Kept[] = [];"],
    ["the frame's word on an app's answer ends a later answer about that app too", KEPT, SAME, "const left = all.filter((one) => one.app !== kept.app);"],
    ["the question is drawn though the frame took the kept answer", KEPT, AFTER, "                        if (!given.delete(event)) return;\n"],
    ["the question is not drawn where the frame did not take the kept answer", KEPT, AFTER, "                        given.delete(event);\n                        return;\n"],
    ["the question is drawn though the frame ended it meanwhile", KEPT, AFTER, "                        if (taken) return;\n"],
    ["the end of a question is not said to the sheet", KEPT, OVER, "                    for (const one of [...given]) if (one.session === event.session && one.ask === event.ask) given.delete(one);\n                    return;\n"],
    ["a question that ended is still given its place when the frame refuses the kept answer", KEPT, OVER, "                    return onEvent(event);\n"],
    // ---- a tab whose storage cannot be used, or holds something else ----
    ["with no storage no question is heard", KEPT, NO_STORE, "    if (!store) return { signedAnswer: hooks.signedAnswer, signedAsks: () => () => undefined };\n"],
    ["a storage that cannot be written loses the answer on its way to the frame", KEPT, WRITE, "        if (kept.length) store.setItem(key, JSON.stringify(kept));\n        else store.removeItem(key);\n"],
    ["a storage that cannot be read stops the question", KEPT, GET, "        text = store.getItem(key);\n"],
    ["what is not a list at all stops the question", KEPT, PARSE, "        list = JSON.parse(text);\n"],
    ["of a list with something else in it, what can be read is taken", KEPT, ALL, "const all = Array.isArray(list) ? (list.filter(isKept) as Kept[]) : undefined;"],
    ["an answer with no app is taken", KEPT, SHAPE, SHAPE.replace(` && typeof kept.app === "string"`, "")],
    ["an answer that is neither a yes nor a no is taken", KEPT, SHAPE, SHAPE.replace(`(kept.answer === "allow" || kept.answer === "deny")`, `typeof kept.answer === "string"`)],
    ["an answer whose time in view is no number is taken", KEPT, SHAPE, SHAPE.replace(` && typeof kept.shown_ms === "number" && Number.isFinite(kept.shown_ms) && kept.shown_ms >= 0`, "")],
    ["an answer with a time in view below nothing is taken", KEPT, SHAPE, SHAPE.replace(" && kept.shown_ms >= 0", "")],
    ["an answer with no time of its press is taken", KEPT, SHAPE, SHAPE.replace(` && typeof kept.at === "number" && Number.isFinite(kept.at)`, "")],
    ["a thing that is no answer at all is taken", KEPT, SHAPE, SHAPE.replace(`return !!kept && typeof kept === "object" && `, "return ")],
];

unitFaultRun({ sets: [{ name: "kept", tests: ["src/signed-kept.test.ts"], faults: FAULTS }], scratchName: "signed-kept-faults" });
