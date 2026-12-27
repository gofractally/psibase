// EVERY LINE OF ./request-record.selftest.mjs SEEN RED: for each line, a change to ./request-record.mjs that turns
// it red. Each change is made to a COPY of the module in a run folder, beside a copy of the selftest, which is then
// run there. The module in the tree is read and never written.
//
// A change says which lines it turns red, AND THAT IS HELD EXACTLY: a line it should turn red and does not, or one it
// turns red that it does not list, fails this run. So do: a change whose text is not in the module exactly once (the
// module was changed, and the change no longer says what it takes out); a selftest that does not run to its end
// under a change; a line of the selftest that no change turns red; and a selftest that is not all ok on the module as
// it is.
//
//       node e2e/request-record.plants.mjs
// Its run folder (in the system's temporary directory) is removed when it ends: passed, failed or told to end.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const MODULE = "request-record.mjs";
const SELFTEST = "request-record.selftest.mjs";
const source = fs.readFileSync(path.join(here, MODULE), "utf8");
const folder = fs.mkdtempSync(path.join(os.tmpdir(), "request-record-plants-"));
const tidy = () => fs.rmSync(folder, { recursive: true, force: true });
for (const [signal, number] of [["SIGINT", 2], ["SIGTERM", 15], ["SIGHUP", 1]])
    process.on(signal, () => {
        tidy();
        process.exit(128 + number);
    });

// (The module's own lines, as the changes below name them.)
const STUCK_RULE = "if (w.open.get(entry.key) !== entry || entry.statusAt !== undefined || !ask) return;";
const LEFT_SAID = "if (net && net.left === undefined) return void (net.left = now());";
const STATUS_SAID = "if (entry) statused(entry, status, now());";
const ENDED = "if (closed(key)) w.count.whole += 1;";
const NO_STATUS = "if (entry.statusAt === undefined) {";
const ASKED_PAIR = "pair: `${method} ${whole(url)}`, asker";
const SENT_PAIR = "pair: `${method} ${whole(url)}`, stamp";
const LISTED = "for (const one of waits.slice(0, LISTED_AT_MOST)) {";
const TIMER = "later(() => stuck(w, entry), STUCK_MS);";
const THROWN = "(e) => answered({ error: String(e?.message ?? e).slice(0, 80) }),";
const NOT_OURS = "if (!ours(host)) return void (entry.own = { not: `${host} is not the chain's` });";
const ASKER_SAID = "said.push(ASKER[asker] ?? ";
const OWN_SCRIPT = 'entry.kind === "script" && entry.statusAt !== undefined && w.workers.has(entry.url);';
const WORKER_SAID = "w.workers.add(whole(url));";
const SCRIPT_LINES = "for (const one of scripts.slice(-WORKERS_LISTED)) out.push(";
const ASKED_AGAIN = "try {\n                        said = againSaid(entry, await again(entry.key, entry.url));\n                    } catch (e) {\n                        said = `could not ask: ${String(e?.message ?? e).slice(0, 120)}`;\n                    }";

/** The changes: `what` each is, the text it takes out and what stands there instead (one pair, or several), and the lines of the selftest it turns red. */
const plants = [
    // ---- A: no status, a status, ended, failed
    { what: "a status line Playwright tells of is not taken", change: [STATUS_SAID, "if (entry) void status;"], red: ["A2", "A3", "D8", "I11", "K1", "K2", "K3", "K4", "K5", "K6", "K7", "K9", "K10", "K11", "K12", "K13", "L1", "L2", "L3", "L4"] },
    { what: "a request that has a status is said to have none", change: [NO_STATUS, "if (true) {"], red: ["A2", "A3", "D1", "D2", "D3", "D4", "D5", "D7", "D8", "D10", "E9", "K7", "K9"] },
    { what: "a request that has no status is said to have one", change: [NO_STATUS, "if (false) {"], red: ["A1", "A4", "C1", "C2", "C3", "C4", "E1", "E2", "E3", "E4", "E5", "E6", "E7", "E8", "E10", "E11", "E12", "F2", "I3", "J1", "J4", "K8"] },
    { what: "a status said a second time takes the place of the first", change: ["if (entry.statusAt !== undefined) return;\n            entry.status = status;", "entry.status = status;"], red: ["A2", "A5"] },
    { what: "a request whose body ended stays unanswered", change: [ENDED, "if (w.open.has(key)) w.count.whole += 1;"], red: ["A6", "A9", "A10", "I13", "J1", "J3"] },
    { what: "the end of a request the record was never told of is counted", change: [ENDED, "void closed(key), (w.count.whole += 1);"], red: ["A10"] },
    { what: "the end of a request the record was never told of is not looked for", change: ["if (!entry) return undefined;\n            w.open.delete(key);", "w.open.delete(key);"], red: ["A10"] },
    { what: "the status of a request the record was never told of is not looked for", change: [STATUS_SAID, "statused(entry, status, now());"], red: ["A10"] },
    { what: "the failure of a request the record was never told of is counted", change: ["const entry = closed(key);\n                if (!entry) return;\n                w.count.failed += 1;", "const entry = closed(key);\n                w.count.failed += 1;"], red: ["A10"] },
    { what: "a failed request leaves no line", change: ["w.failedLast.push({ what: entry.what, ms: now() - entry.at, error });", "void entry.what;"], red: ["A8", "H2"] },
    { what: "failures are not counted under the browser's word for each", change: ["w.failedBy.set(error, (w.failedBy.get(error) ?? 0) + 1);", 'w.failedBy.set("failed", (w.failedBy.get("failed") ?? 0) + 1);'], red: ["A7", "A9", "A10", "H1"] },
    // ---- B: which are listed
    { what: "a request is listed AT three seconds, not after them", change: ["at - entry.at > LISTED_OLDER_MS", "at - entry.at >= LISTED_OLDER_MS"], red: ["B1", "B3"] },
    { what: "more than twelve of a window are listed", change: [LISTED, "for (const one of waits) {"], red: ["B2", "B4"] },
    { what: "the NEWEST twelve of a window are listed", change: [LISTED, "for (const one of waits.slice(-LISTED_AT_MOST)) {"], red: ["B4"] },
    { what: "how many more there are is not said", change: ["if (waits.length > LISTED_AT_MOST) out.push(", "if (waits.length > LISTED_AT_MOST + 1) out.push("], red: ["B3"] },
    // ---- C: the browser's record of a request with no status
    { what: "the browser's word that a request was given to a connection is not taken", change: [LEFT_SAID, "if (net && net.left === undefined) return;"], red: ["C1", "E1", "E2", "E4", "E6", "E7", "E8", "F2"] },
    { what: "a request that was to be sent, and no more, is said to have left", change: ['net.left === undefined ? "the browser has not said that it sent it"', 'net.left === undefined && false ? "the browser has not said that it sent it"'], red: ["C2", "E1", "E2", "E10", "E12"] },
    { what: "a request the browser's record has nothing for is said not to have been sent", change: ['said.push(!net ? "the browser\'s own record of it was not matched" : net.left === undefined ? "the browser has not said that it sent it" : ', 'said.push(!net || net.left === undefined ? "the browser has not said that it sent it" : '], red: ["C3", "E3", "E5", "E11", "F2", "J1", "J4"] },
    { what: "a word that came before its id is not kept for the id", change: ["left: early.get(id) };", "left: undefined };"], red: ["C4", "E8", "E10"] },
    // ---- D: the browser's record of a request with a status
    { what: "a status line that only the browser's record told of is not a status", change: ["if (net.entry) statused(net.entry, head.status, net.headAt);", "void net.entry;"], red: ["D1", "D2", "D3", "D4", "D10", "I12"] },
    { what: "a connection that had been used is said to be new, and a new one used", change: ['head.connectionReused ? " (used before)" : " (new)"', 'head.connectionReused ? " (new)" : " (used before)"'], red: ["D2", "D5", "E9"] },
    { what: "the browser's clock is read as milliseconds, which it is not", change: ["Math.round((head.began - net.stamp) * 1000)", "Math.round(head.began - net.stamp)"], red: ["D3"] },
    { what: "a line of times where no time was given", change: ["if (phases.length) said.push(", "if (phases) said.push("], red: ["D6", "D10"] },
    { what: "the bytes as the page has them are not added up", change: ["net.decoded += decoded;", "net.decoded = decoded;"], red: ["D4"] },
    { what: "the bytes as they came are not added up", change: ["net.encoded += encoded;", "net.encoded = encoded;"], red: ["D4"] },
    { what: "no Content-Length is not said as not given", change: ['Content-Length ${head.length ?? "not given"}', "Content-Length ${head.length}"], red: ["D7", "D10"] },
    { what: "a status with nothing of the browser's for it says nothing of protocol and connection", change: ['if (!head) said.push("protocol and connection not known");', "if (!head) void 0;"], red: ["D8"] },
    { what: "no protocol is not said as not said", change: ['${head.protocol ?? "protocol not said"}, connection', "${head.protocol}, connection"], red: ["D10"] },
    { what: "no connection is not said as not said", change: ['connection ${head.connectionId ?? "not said"}', "connection ${head.connectionId}"], red: ["D10"] },
    { what: "a connection of which neither is said is said to be new", change: ['head.connectionReused === undefined ? "" : ', ""], red: ["D10"] },
    { what: "status lines are not counted by protocol", change: ["w.protocols.set(protocol, (w.protocols.get(protocol) ?? 0) + 1);", "w.protocols.set(protocol, 1);"], red: ["D9"] },
    { what: "a status line that names no protocol is counted under one", change: ['const protocol = head.protocol ?? "a protocol not said";', 'const protocol = head.protocol ?? "http/1.1";'], red: ["D9"] },
    { what: "a status line that names no connection is counted as a connection", change: ["if (head.connectionId !== undefined) w.connections.add(head.connectionId);", "w.connections.add(head.connectionId);"], red: ["D9"] },
    { what: "headers for an id the browser never said was to be sent are not looked for", change: ["if (!net) return;\n                net.head = head;", "net.head = head;"], red: ["D11"] },
    { what: "bytes for such an id are not looked for", change: ["if (!net) return;\n                net.decoded += decoded;", "net.decoded += decoded;"], red: ["D11"] },
    { what: "the end of such an id is not looked for", change: ["if (!net) return;\n                ids.delete(id);", "ids.delete(id);"], red: ["D11"] },
    // ---- E: how the two accounts are matched
    { what: "the NEWEST unmatched is matched first", change: ["const one = lists.get(key)?.[0];", "const one = lists.get(key)?.at(-1);"], red: ["E1", "E2"] },
    { what: "matched without the method", changes: [[ASKED_PAIR, "pair: `${whole(url)}`, asker"], [SENT_PAIR, "pair: `${whole(url)}`, stamp"]], red: ["E3"] },
    { what: "matched with the fragment", change: ['const whole = (address) => String(address).split("#")[0];', "const whole = (address) => String(address);"], red: ["E4", "K3", "K4", "K6", "K10", "L1", "L4"] },
    { what: "an account of the browser's that is over is still matched to", change: ["if (!net.entry) drop(unmatched.sent, net.pair, net);", "void net.entry;"], red: ["E5"] },
    { what: "a request that is over is still matched to", change: ["if (!entry.net) drop(unmatched.asked, entry.pair, entry);", "void entry.net;"], red: ["E6"] },
    { what: "the word for the request after a redirect, come before the id is said again, is not kept", change: [LEFT_SAID, "if (net) return void (net.left ??= now());"], red: ["E8"] },
    { what: "a request is said to have left before it was asked", change: ["Math.max(0, net.left - entry.at)", "(net.left - entry.at)"], red: ["E8"] },
    { what: "a status line that came before Playwright told of the request is lost", change: ["if (net.head) statused(entry, net.head.status, net.headAt);", "void net.head;"], red: ["E9"] },
    { what: "a status line is said to have come before the request was asked", change: ["Math.max(0, entry.statusAt - entry.at)", "(entry.statusAt - entry.at)"], red: ["E9"] },
    { what: "the words that came before their ids are never let go", change: ["if (early.size >= 2000) early.clear();", "void early.size;"], red: ["E10"] },
    { what: "an id said again leaves its first account to be matched to", change: ["if (before && !before.entry) drop(unmatched.sent, before.pair, before);", "void before;"], red: ["E11"] },
    { what: "a word that came before its id is used for the next request of that id too", change: ["early.delete(id);\n                ids.set(id, net);", "ids.set(id, net);"], red: ["E12"] },
    // ---- F: how much of an address
    { what: "more of an address is printed", change: ["const SHOWN = 140;", "const SHOWN = 1400;"], red: ["F1"] },
    { what: "matched by the part of the address that is printed", changes: [[ASKED_PAIR, "pair: `${method} ${whole(url).slice(0, SHOWN)}`, asker"], [SENT_PAIR, "pair: `${method} ${whole(url).slice(0, SHOWN)}`, stamp"]], red: ["F2"] },
    // ---- G: the frame that asked
    { what: "the frame is asked when the request is made, not when the line is printed", change: [`${ASKED_PAIR} };`, `${ASKED_PAIR}: ((was) => () => was)((() => { try { return asker?.(); } catch { return undefined; } })()) };`], red: ["G1"] },
    { what: "asking the frame may throw", change: ["try {\n            asker = entry.asker?.();\n        } catch {\n            asker = undefined;\n        }", "asker = entry.asker?.();"], red: ["G1", "G2", "G3", "G4", "G5"] },
    { what: "a frame at another address is said as it was", change: [ASKER_SAID, 'said.push(ASKER[asker === "moved" ? "attached" : asker] ?? '], red: ["G2"] },
    { what: "a frame still attached is said to be gone", change: [ASKER_SAID, 'said.push(ASKER[asker === "attached" ? "gone" : asker] ?? '], red: ["G3", "J1", "J4"] },
    { what: "what is not known of the frame is said as attached", change: ['?? "whether the frame that asked is still attached is not known");', "?? ASKER.attached);"], red: ["G4", "G5"] },
    // ---- H: failed requests
    { what: "all of a window's failed requests are listed", change: ["if (w.failedLast.length > FAILED_LISTED) w.failedLast.shift();", "void FAILED_LISTED;"], red: ["H2"] },
    // ---- I: the walk's own request
    { what: "the walk asks a millisecond before twenty seconds", change: [TIMER, "later(() => stuck(w, entry), STUCK_MS - 1);"], red: ["I1", "I3", "I4", "I5", "I7", "I9", "I10", "I11", "I12", "I13", "I14"] },
    { what: "the walk asks a millisecond after twenty seconds", change: [TIMER, "later(() => stuck(w, entry), STUCK_MS + 1);"], red: ["I2", "I3", "I4", "I5", "I7", "I9", "I10", "I18", "I19"] },
    { what: "the walk's own line does not stand under the request's", change: ["if (one.own) out.push(`     ${one.own}`);", "if (one.own) out.unshift(`     ${one.own}`);"], red: ["I3", "I4", "I5", "I7", "I9", "I10", "I16", "I18"] },
    { what: "how long ago the walk asked is counted from the request", change: ["NOT ANSWERED in the ${at - own.at} ms since", "NOT ANSWERED in the ${at - entry.at} ms since"], red: ["I4"] },
    { what: "how fast it was answered is counted from the request", change: ["own.answer = { ...got, ms: now() - own.at }", "own.answer = { ...got, ms: now() - entry.at }"], red: ["I5", "I7", "I9", "I10"] },
    { what: "the walk asks again every twenty seconds", change: [`${THROWN}\n            );`, `${THROWN}\n            );\n        later(() => stuck(w, entry), STUCK_MS);`], red: ["I6", "I8"] },
    { what: "the walk asks again where it was not answered", change: ["const answered = (got) => void (own.answer = { ...got, ms: now() - own.at });", "const answered = (got) => void ((own.answer = { ...got, ms: now() - own.at }), got.error !== undefined && stuck(w, entry));"], red: ["I7", "I8", "I9", "I10"] },
    { what: "what the walk's own request threw is lost", change: [THROWN, "() => undefined,"], red: ["I9"] },
    { what: "an answer with no status is said as answered", change: ['typeof got?.status === "number" ? { status: got.status }', "got ? { status: got.status }"], red: ["I7", "I10"] },
    { what: "a request that has its status is asked for all the same", change: [STUCK_RULE, "if (w.open.get(entry.key) !== entry || !ask) return;"], red: ["I11", "I12"] },
    { what: "a request that is over is asked for all the same", change: [STUCK_RULE, "if (entry.statusAt !== undefined || !ask) return;"], red: ["I13", "I14"] },
    { what: "more than three in a take", change: ["if (ownAsks >= OWN_ASKS_A_TAKE) return void (entry.own = { not: `${OWN_ASKS_A_TAKE} were made in this take already` });", "void ownAsks;"], red: ["I15", "I16", "I17"] },
    { what: "a host that is not the chain's is asked", change: [NOT_OURS, "void ours;"], red: ["I18", "I19"] },
    { what: "a host that is not the chain's is counted among the three", change: [NOT_OURS, "if (!ours(host)) return void ((ownAsks += 1), (entry.own = { not: `${host} is not the chain's` }));"], red: ["I19"] },
    { what: "a record with no way to ask tries all the same", change: [STUCK_RULE, "if (w.open.get(entry.key) !== entry || entry.statusAt !== undefined) return;"], red: ["I20"] },
    { what: "an address that is no address is not looked for", change: ["try {\n            host = new URL(entry.url).host;\n        } catch {\n            return;\n        }", "host = new URL(entry.url).host;"], red: ["I21"] },
    // ---- J: the list at a walk's end, and where a step failed
    { what: "a window with nothing unanswered has no line of counts", change: ["out.push(`${w.name}: ${w.count.asked} requests asked", "if (w.open.size) out.push(`${w.name}: ${w.count.asked} requests asked"], red: ["H1", "H2", "J1", "J2"] },
    { what: "the window the step stood in does not come first", change: ["for (const w of new Set([...(stood ? [stood] : []), ...windows])) {", "for (const w of windows) {"], red: ["J2", "J3"] },
    { what: "at a walk's end the lines speak of a step", change: ['const where = !stood ? "" : w === stood ?', "const where = w === stood ?"], red: ["J1"] },
    { what: "every line is said to be of the window the step stood in", change: ['w === stood ? ", where the step stood" : ", NOT where the step stood"', '", where the step stood"'], red: ["J3", "K13"] },
    // ---- K: a worker's own script
    { what: "a worker's own script is listed among the unanswered", change: ["!ownScript(w, entry) && at - entry.at > LISTED_OLDER_MS", "at - entry.at > LISTED_OLDER_MS"], red: ["K2", "K4", "K10", "L1", "L2", "L3", "L4"] },
    { what: "a worker's own script is not counted apart", change: ["const apart = scripts.length ? `, ${scripts.length} of a worker's own script, whose end is not told` : \"\";", 'const apart = "";'], red: ["K3"] },
    { what: "a worker's own script is counted among the unanswered", change: ["${w.open.size - scripts.length} unanswered", "${w.open.size} unanswered"], red: ["K4"] },
    { what: 'a worker\'s own script is said with "body not ended"', change: ["${one.status}; a worker's own script: its end is not told to the walk", "${one.status}, body not ended"], red: ["K1", "K2", "K5", "K6"] },
    { what: "when its status line came is not said of a worker's own script", change: ["what: entry.what, status: statusSaid(entry) }", "what: entry.what, status: `status ${entry.status}` }"], red: ["K1", "K5", "K6"] },
    { what: "how long ago a worker's own script was asked is counted from its status line", change: ["({ ms: at - entry.at, what: entry.what, status:", "({ ms: at - entry.statusAt, what: entry.what, status:"], red: ["K1"] },
    { what: "every script that has its status line is taken for a worker's own", change: [OWN_SCRIPT, 'entry.kind === "script" && entry.statusAt !== undefined;'], red: ["K3", "K4", "K7", "K10"] },
    { what: "a worker's own script that has no status line is taken for one that has", change: [OWN_SCRIPT, 'entry.kind === "script" && w.workers.has(entry.url);'], red: ["K3", "K4", "K8", "K10"] },
    { what: "a request of any kind for the address of a worker's script is taken for it", change: [OWN_SCRIPT, "entry.statusAt !== undefined && w.workers.has(entry.url);"], red: ["K3", "K4", "K9", "K10"] },
    { what: "the address the tab names a worker by is kept with its fragment", change: [WORKER_SAID, "w.workers.add(String(url));"], red: ["K3", "K4", "K6", "K10"] },
    { what: "a worker the tab names after a request was told of is not taken", change: [WORKER_SAID, "if (!w.open.size) w.workers.add(whole(url));"], red: ["K3", "K4", "K5", "K10", "K11", "K12", "K13"] },
    { what: "all of a window's workers' own scripts are listed", change: [SCRIPT_LINES, "for (const one of scripts) out.push("], red: ["K11", "K13"] },
    { what: "the FIRST three of a window's workers' own scripts are listed", change: [SCRIPT_LINES, "for (const one of scripts.slice(0, WORKERS_LISTED)) out.push("], red: ["K11", "K13"] },
    { what: "how many more workers' own scripts there are is not said", change: ["if (scripts.length > WORKERS_LISTED) out.push(", "if (scripts.length > WORKERS_LISTED + 2) out.push("], red: ["K12"] },
    { what: "the line of a worker's own script does not say whether it is of the window the step stood in", change: ["asked ${one.ms} ms ago in ${w.name}${where}: ", "asked ${one.ms} ms ago in ${w.name}: "], red: ["K13"] },
    // ---- L: the frame's own fetch
    { what: "a frame's own fetch that was answered is not read as answered", change: ['if (typeof got?.status === "number") fetched =', 'if (typeof got?.status === "string") fetched ='], red: ["L1"] },
    { what: "one that was not answered within its limit is said to have failed", change: ["else if (got?.none) fetched = `was NOT ANSWERED in ${got.ms} ms`;", "else if (got?.none) fetched = `FAILED after ${got.ms} ms: no answer`;"], red: ["L2"] },
    { what: "what asking the frame threw gets out of the list", change: [ASKED_AGAIN, "said = againSaid(entry, await again(entry.key, entry.url));"], red: ["L1", "L2", "L3", "L5", "L6", "L7"] },
    { what: "requests of every kind are asked for again", change: ['listed(at).filter((entry) => entry.kind === "script")', "listed(at)"], red: ["L2", "L3", "L4", "L8"] },
    { what: "more than three are asked for again", change: ["for (const entry of scripts.slice(0, AGAIN_AT_MOST)) {", "for (const entry of scripts) {"], red: ["L3", "L4"] },
    { what: "how many more were not asked for again is not said", change: ["if (scripts.length > AGAIN_AT_MOST) out.push(", "if (scripts.length > AGAIN_AT_MOST + 1) out.push("], red: ["L3"] },
    { what: "the frame is given the address without its query", change: ["await again(entry.key, entry.url)", "await again(entry.key, bare(entry.url))"], red: ["L4"] },
    { what: "the line of a frame's own fetch shows the address's query", change: ["out.push(`GET script ${bare(entry.url)}, unanswered for", "out.push(`GET script ${entry.url}, unanswered for"], red: ["L1"] },
    { what: "how long it has been unanswered is not counted from when it was asked", change: ["unanswered for ${at - entry.at} ms: ${said}", "unanswered for ${at} ms: ${said}"], red: ["L1", "L2", "L3", "L5", "L6", "L7"] },
    { what: "a worker's address is compared with its fragment", change: ["got.workers.map(whole)", "got.workers.map(String)"], red: ["L1"] },
    { what: "every worker of the page is counted as at the script's address", change: ["workers.filter((url) => url === entry.url).length", "workers.length"], red: ["L1"] },
    { what: "a page with no worker is said to have none at the script's address", change: ["${workers.length ? `, ${", "${true ? `, ${"], red: ["L2"] },
    { what: "workers that were not given are said as none", change: ["Array.isArray(got.workers) ? got.workers.map(whole) : undefined;", "Array.isArray(got.workers) ? got.workers.map(whole) : [];"], red: ["L5"] },
    { what: "a frame that is gone is not said as gone", change: ["if (got?.gone) return", "if (got?.gone && false) return"], red: ["L6"] },
    { what: "what cannot be read is said as something fetched", change: ['else throw new Error("it gave nothing that can be read");', 'else fetched = "gave nothing";'], red: ["L7"] },
];

/** The selftest run in a folder of its own against `text` as the module: its lines by id, the red ones, and how it ended. */
const run = (text, n) => {
    const dir = path.join(folder, String(n));
    fs.mkdirSync(dir);
    fs.writeFileSync(path.join(dir, MODULE), text);
    fs.copyFileSync(path.join(here, SELFTEST), path.join(dir, SELFTEST));
    const ran = spawnSync(process.execPath, [path.join(dir, SELFTEST)], { cwd: dir, encoding: "utf8", timeout: 60000 });
    const lines = String(ran.stdout ?? "").split("\n");
    const id = (line) => line.slice(5).split(" ")[0];
    return {
        all: lines.filter((line) => /^(?:ok {3}|FAIL )/.test(line)).map(id),
        red: lines.filter((line) => line.startsWith("FAIL ")).map(id),
        toItsEnd: /^\d+ passed, \d+ failed$/.test(lines.filter(Boolean).at(-1) ?? ""),
        said: String(ran.stderr ?? "").trim().split("\n").at(-1),
    };
};

let bad = 0;
const fail = (line) => {
    bad += 1;
    console.log(`FAIL ${line}`);
};
try {
    const clean = run(source, 0);
    if (!clean.toItsEnd || clean.red.length || !clean.all.length) fail(`the selftest on the module as it is: ${clean.toItsEnd ? `${clean.red.length} red (${clean.red.join(" ")}) of ${clean.all.length} lines` : `it did not run to its end: ${clean.said}`}`);
    else console.log(`ok   the selftest on the module as it is: ${clean.all.length} lines, none red`);
    const twice = clean.all.filter((id, at) => clean.all.indexOf(id) !== at);
    if (twice.length) fail(`the selftest has more than one line of an id: ${twice.join(" ")}`);
    for (const [at, plant] of plants.entries()) {
        const changes = plant.changes ?? [plant.change];
        let text = source;
        const missing = changes.filter(([from]) => source.split(from).length !== 2);
        if (missing.length) {
            fail(`${plant.what}: the module does not have this exactly once: ${JSON.stringify(missing[0][0])}`);
            continue;
        }
        for (const [from, to] of changes) text = text.replace(from, () => to);
        const got = run(text, at + 1);
        const listed = [...plant.red].sort();
        const red = [...got.red].sort();
        if (!got.toItsEnd) fail(`${plant.what}: the selftest did not run to its end under it: ${got.said}`);
        else if (JSON.stringify(red) !== JSON.stringify(listed)) fail(`${plant.what}: red were [${got.red.join(" ")}], and it lists [${plant.red.join(" ")}]`);
        else console.log(`ok   ${plant.what}: red ${got.red.join(" ")}`);
    }
    const never = clean.all.filter((id) => !plants.some((plant) => plant.red.includes(id)));
    if (never.length) fail(`no change turns these lines red: ${never.join(" ")}`);
    const unknown = [...new Set(plants.flatMap((plant) => plant.red))].filter((id) => !clean.all.includes(id));
    if (unknown.length) fail(`changes list lines the selftest does not have: ${unknown.join(" ")}`);
    console.log(bad ? `\n${bad} RED` : `\nall ok: ${plants.length} changes, and every one of the selftest's ${clean.all.length} lines red under at least one`);
} finally {
    tidy();
}
process.exit(bad ? 1 : 0);
