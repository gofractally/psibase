// What the page says and when (site/js/ways.js), and the data layer acting on it (site/js/data.js, run here
// against a library that records what was asked of it).
//   node --test tests/        (from packages/user/Activity)
const test = require("node:test");
const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const vm = require("node:vm");
const ways = require("../site/js/ways.js");

const NOW = new Date(2026, 11, 19, 14, 30, 0).getTime();
const row = (more) => Object.assign({ name: "aa", at: NOW - 1000, actions: [{ sender: "alice", service: "tokens", method: "credit", size: 61 }], actionCount: 1, state: "sent", differs: false }, more || {});

test("only in Home's frame, with Home carrying, is anything asked", () => {
    assert.deepEqual(ways.where(true, { account: "alice", supervisor: true }), { go: true });
    assert.deepEqual(ways.where(false, { account: "alice", supervisor: true }), { ask: true, account: "alice" });
    for (const hello of [null, { account: null, supervisor: false }, { account: "alice", supervisor: false }, { account: "alice" }]) {
        const at = ways.where(false, hello);
        assert.equal(at.ask, undefined, JSON.stringify(hello));
        assert.equal(at.go, undefined, JSON.stringify(hello));
        assert.ok(at.sentence.endsWith("."), JSON.stringify(hello));
    }
    assert.equal(ways.where(false, null).sentence, "Activity opens inside Home.");
    assert.equal(ways.where(false, { account: null, supervisor: true }).sentence, "Sign in to Home to see what you sent.");
});

test("a refusal is a sentence; no leave says where leave is given", () => {
    const none = ways.refusal("no-leave", "This app has not been given leave");
    assert.equal(none.leave, true);
    assert.equal(none.sentence, "Activity has not been given leave to read what you sent.");
    assert.equal(none.more, "Switch it on in Home, under Settings, Apps. Or be asked again; Home asks at most once a minute.");
    // (The minute is the supervisor's: a press said sooner after a no is answered without a question.)
    const asks = readFileSync(join(__dirname, "../../Supervisor/ui/src/host/signed-ask.ts"), "utf8");
    assert.match(asks, /export const ASK_AGAIN_MS = 60_000;/);
    assert.deepEqual(ways.ASKING, { sentence: "Home is asking you.", more: "Activity reads nothing until you answer." });
    assert.equal(ways.refusal("another-account", "x").sentence, "Sign in to Home to see what you sent.");
    // A supervisor from before the log: said in the library's own words, which this page reads.
    const library = readFileSync(join(__dirname, "../../CommonApi/common/packages/common-lib/src/client-plugin.ts"), "utf8");
    const old = (library.match(/"(this supervisor has no call that reads the log[^"]*)"/) || [])[1];
    assert.ok(old, "the library's sentence for a supervisor that keeps no log");
    assert.equal(ways.refusal("unavailable", old).sentence, "Home does not pass the log to apps yet.");
    const down = ways.refusal("unavailable", "the supervisor did not answer");
    assert.equal(down.sentence, "The log could not be read just now.");
    assert.equal(down.detail, "the supervisor did not answer");
    assert.equal(ways.refusal(undefined, undefined).sentence, "The log was not read.");
    for (const said of [none, down, ways.refusal("refused", "no")]) assert.equal(said.leave === true, said === none);
});

test("a row's state is the network's word, and says so", () => {
    const of = (more) => ways.stateOf(row(more), NOW);
    assert.deepEqual(of({ state: "final" }), { key: "final", label: "Final", note: "the network's word", mark: "ok" });
    assert.deepEqual(of({ state: "in-block" }), { key: "in-block", label: "In a block", note: "the network's word", mark: "ok" });
    assert.equal(of({ state: "accepted" }).label, "Accepted");
    assert.equal(of({ state: "unknown" }).label, "Not known");
    // No answer recorded: "Sent" while one may still come, then "No answer".
    assert.equal(of({ state: "sent" }).label, "Sent");
    assert.equal(of({ state: "sent", at: NOW - ways.WAITED_MS - 1 }).label, "No answer");
    assert.equal(of({ state: "sent", at: NOW - ways.WAITED_MS - 1 }).key, "sent");
    // A state this page does not know is not read as good news.
    assert.equal(of({ state: "proven" }).mark, "wait");
});

test("why a transaction is not in: the network's words, else its outcome, else its status", () => {
    const note = (answer) => ways.stateOf(row({ state: "not-in", answer }), NOW).note;
    assert.equal(note({ status: 500, error: "you are not a member of this team" }), "you are not a member of this team");
    assert.equal(note({ status: 200, outcome: "expired" }), "expired");
    assert.equal(note({ status: 200, outcome: "failed" }), "failed in its block");
    assert.equal(note({ status: 200, outcome: "trial_failed" }), "refused");
    assert.equal(note({ status: 502 }), "the network answered 502");
    assert.equal(note(undefined), "refused");
    const long = note({ status: 500, error: `one\n two   ${"x".repeat(200)}` });
    assert.equal(long.length, 60);
    assert.ok(long.startsWith("one two x") && long.endsWith("…"));
});

test("another id than the one sent is said before anything else, whatever the state", () => {
    for (const state of ["final", "in-block", "accepted", "not-in", "unknown", "sent"]) {
        const said = ways.stateOf(row({ state, differs: true, answer: { status: 200, outcome: "ok", block: { number: 5, id: "ab" } } }), NOW);
        assert.deepEqual([said.key, said.label, said.mark], ["differs", "Another id", "alert"], state);
    }
    // And it is not counted as in a block.
    assert.deepEqual(ways.tally([row({ state: "in-block", differs: true })], NOW), { sent: 1, in: 0, notIn: 0, open: 1 });
});

test("what a row is of: its first action, how many more, the block and the page that sent it", () => {
    assert.deepEqual(ways.titleOf(row()), { title: "tokens · credit", more: "" });
    assert.deepEqual(ways.titleOf(row({ actionCount: 3 })), { title: "tokens · credit", more: "+2 more" });
    // (More actions than are listed: the count is the transaction's, not the list's.)
    assert.deepEqual(ways.titleOf(row({ actionCount: 70 })).more, "+69 more");
    assert.deepEqual(ways.titleOf(row({ actions: [], actionCount: 0 })), { title: "Not a transaction", more: "" });
    assert.equal(ways.underOf(row({ app: "wallet", answer: { block: { number: 4812345, id: "ab" } } })), "block 4,812,345 · from wallet");
    assert.equal(ways.underOf(row({ app: "tokens" })), "no block");
    assert.equal(ways.underOf(row({ app: "home", as: "team-treasury" })), "no block · from home · as team-treasury");
    assert.equal(ways.underOf(row({ actions: [], app: "ex" })), "no block · from ex");
});

test("a transaction no page asked for says so, in the list and on its own screen, with the app's own words; one a page asked for says nothing", () => {
    const unasked = row({ app: "mining", shell: "home", background: true, words: "Claim what was mined", answer: { status: 200, outcome: "ok", level: "block", block: { number: 12, id: "ab" } } });
    // (The helper's row is an action of another service than the app: the list says which app it came from, then this.)
    assert.equal(ways.underOf(unasked), `${ways.underOf({ ...unasked, background: undefined })} · in the background`);
    assert.equal(ways.underOf(unasked).startsWith("block 12"), true);
    assert.equal(ways.backgroundOf(unasked), "no page asked for it · the app says: Claim what was mined");
    assert.equal(ways.backgroundOf(row({ app: "mining", background: true })), "no page asked for it");
    assert.equal(ways.backgroundOf(row({ app: "mining" })), "");
    // (Words without the mark are not a background transaction's: nothing is said.)
    assert.equal(ways.backgroundOf(row({ app: "mining", words: "anything" })), "");
    assert.equal(ways.underOf(row({ app: "tokens" })).includes("background"), false);
});

test("whose page sent it: the app, and where it was shown when that was not its own address", () => {
    assert.equal(ways.pageOf(row({ app: "wallet" })), "wallet");
    assert.equal(ways.pageOf(row({ app: "appstore", shell: "home" })), "appstore, shown in Home");
    assert.equal(ways.pageOf(row({ app: "tokens", shell: "cli" })), "tokens, shown in the terminal");
    assert.equal(ways.pageOf(row({ app: "home", shell: "home" })), "home");
    assert.equal(ways.pageOf(row({ app: "" })), "not recorded");
    assert.equal(ways.pageOf(row({ app: "", shell: "home" })), "not recorded");
});

test("the four figures count the rows that are loaded, each once", () => {
    const rows = [row({ state: "final" }), row({ state: "in-block" }), row({ state: "not-in" }), row({ state: "accepted" }), row({ state: "unknown" }), row({ state: "sent" })];
    const t = ways.tally(rows, NOW);
    assert.deepEqual(t, { sent: 6, in: 2, notIn: 1, open: 3 });
    assert.equal(t.in + t.notIn + t.open, t.sent);
    assert.deepEqual(ways.tally([], NOW), { sent: 0, in: 0, notIn: 0, open: 0 });
});

test("an earlier reading is added without repeating a row, and without losing one of the same millisecond", () => {
    const a = { at: 30, name: "a" };
    const b = { at: 20, name: "b" };
    const c = { at: 20, name: "c" };
    const d = { at: 10, name: "d" };
    // The reading starts AT the last row's time: it brings that row again, and its twin of the same millisecond.
    assert.deepEqual(ways.earlier([a, b], [c, b, d]), [a, b, c, d]);
    assert.deepEqual(ways.earlier([a], []), [a]);
    assert.deepEqual(ways.earlier([], [a]), [a]);
    // (The page asks from the last row's time + 1: site/js/app.js.)
    const page = readFileSync(join(__dirname, "../site/js/app.js"), "utf8");
    assert.match(page, /rows\[rows\.length - 1\]\.at \+ 1/);
    assert.match(page, /ways\.earlier\(rows, said\.rows\)/);
});

test("a time: today the clock, this year the day and the clock, earlier the day and the year", () => {
    assert.equal(ways.timeOf(new Date(2026, 11, 19, 9, 5).getTime(), NOW), "09:05");
    assert.equal(ways.timeOf(new Date(2026, 11, 3, 14, 2).getTime(), NOW), "3 Dec 14:02");
    assert.equal(ways.timeOf(new Date(2025, 0, 31, 23, 59).getTime(), NOW), "31 Jan 2025");
});

test("what it was signed with: the block it named, and a time or a sequence", () => {
    assert.deepEqual(ways.signedWith(row()), []);
    assert.deepEqual(ways.signedWith(row({ tapos: { expiration: 1797602408, refBlockIndex: 37, refBlockSuffix: 0x9a3c0001, flags: 0 } })), [
        ["Names block", "slot 37, ending 9a3c0001"],
        ["Good until", "2026-12-18T14:00:08Z"],
    ]);
    // (A suffix with its top bit set read as a signed number is still eight hex digits.)
    assert.equal(ways.signedWith(row({ tapos: { expiration: 1, refBlockIndex: 0, refBlockSuffix: -1, flags: 0 } }))[0][1], "slot 0, ending ffffffff");
    // A sequenced transaction carries its sequence where the time would be: the flag is the library's.
    const tapos = readFileSync(join(__dirname, "../../CommonApi/common/packages/common-lib/src/tapos.ts"), "utf8");
    assert.match(tapos, /SEQUENCED_FLAG = 1 << 1;/);
    assert.deepEqual(ways.signedWith(row({ tapos: { expiration: 1234567, refBlockIndex: 1, refBlockSuffix: 16, flags: 2 } }))[1], ["Sequence", "1,234,567"]);
});

test("a count has separators and is never a word", () => {
    assert.equal(ways.count(4812345), "4,812,345");
    assert.equal(ways.count(999), "999");
    assert.equal(ways.count(undefined), "0");
    assert.equal(ways.count("12.9"), "12");
});

const inBlock = (more) => row(Object.assign({ state: "in-block", answer: { at: NOW, status: 200, level: "block", outcome: "ok", block: { number: 9, id: "cd" } } }, more || {}));
const BILL = { cpuNs: "1234567", netBytes: "312", diskAdded: "2048", diskRemoved: "0", cost: "4100" };
const NOT_HEARD = { key: "none", sentence: "Not heard on this device." };

test("the bill, one bill and one transaction: the figures the supervisor put on the row, as whole numbers", () => {
    assert.deepEqual(ways.billOf(inBlock({ billed: BILL })), { key: "billed", lines: [["CPU time", "1.235 ms"], ["Disk", "+2,048 bytes"], ["Network", "312 bytes"], ["Fuel", "4,100"]] });
    const lines = (more) => Object.fromEntries(ways.billOf(inBlock({ billed: Object.assign({}, BILL, more) })).lines);
    assert.equal(lines({ cpuNs: "0" })["CPU time"], "0 ns");
    assert.equal(lines({ cpuNs: "812" })["CPU time"], "812 ns");
    assert.equal(lines({ cpuNs: "999" })["CPU time"], "999 ns");
    assert.equal(lines({ cpuNs: "1000" })["CPU time"], "0.001 ms");
    assert.equal(lines({ cpuNs: "1499" })["CPU time"], "0.001 ms");
    assert.equal(lines({ cpuNs: "1500" })["CPU time"], "0.002 ms");
    assert.equal(lines({ cpuNs: "999500" })["CPU time"], "1.000 ms");
    assert.equal(lines({ cpuNs: "2000000000" })["CPU time"], "2,000.000 ms");
    assert.equal(lines({ diskAdded: "0", diskRemoved: "0" }).Disk, "none");
    assert.equal(lines({ diskAdded: "1", diskRemoved: "512" }).Disk, "+1 byte, -512 bytes");
    assert.equal(lines({ diskAdded: "0", diskRemoved: "1" }).Disk, "-1 byte");
    assert.equal(lines({ netBytes: "1" }).Network, "1 byte");
    assert.equal(lines({ netBytes: "0" }).Network, "0 bytes");
    // More was paid for bytes given back than was charged: said so, not shown as a cost below nought.
    assert.equal(lines({ cost: "-250" }).Fuel, "250 given back");
    assert.equal(lines({ cost: "-1234567" }).Fuel, "1,234,567 given back");
    assert.equal(lines({ cost: "0" }).Fuel, "0");
    // Above 2^53: every digit.
    assert.equal(lines({ cost: "18446744073709551615" }).Fuel, "18,446,744,073,709,551,615");
    assert.equal(lines({ netBytes: "9007199254740993" }).Network, "9,007,199,254,740,993 bytes");
});

test("the bill, more than one in the block: the row says only that they were not told apart", () => {
    assert.deepEqual(ways.billOf(inBlock({ billShared: { bills: 2, sent: 2 } })), { key: "shared", sentence: "Billed with 1 other of this account in this block: not told apart." });
    assert.equal(ways.billOf(inBlock({ billShared: { bills: 2, sent: 1 } })).sentence, "Billed with 1 other of this account in this block: not told apart.");
    assert.equal(ways.billOf(inBlock({ billShared: { bills: 3, sent: 1 } })).sentence, "Billed with 2 others of this account in this block: not told apart.");
    assert.equal(ways.billOf(inBlock({ billShared: { bills: 1, sent: 4 } })).sentence, "Billed with 3 others of this account in this block: not told apart.");
    assert.equal(ways.billOf(inBlock({ billShared: { bills: 1201, sent: 1 } })).sentence, "Billed with 1,200 others of this account in this block: not told apart.");
    // Figures beside it are not shown.
    assert.deepEqual(Object.keys(ways.billOf(inBlock({ billed: BILL, billShared: { bills: 2, sent: 1 } }))), ["key", "sentence"]);
});

test("the bill, none heard: said, never shown as nought; and with no block named there is no bill to speak of", () => {
    assert.deepEqual(ways.billOf(inBlock()), NOT_HEARD);
    assert.deepEqual(ways.billOf(inBlock({ billShared: { bills: 1, sent: 1 } })), NOT_HEARD);
    assert.deepEqual(ways.billOf(inBlock({ billShared: { bills: "<b>", sent: null } })), NOT_HEARD);
    // A figure that is missing, or is not a whole number as digits, is not nought.
    for (const bad of [{ cpuNs: undefined }, { cpuNs: "1.5" }, { diskAdded: "" }, { netBytes: "-1" }, { cost: "four" }, { diskRemoved: null }, { cpuNs: "-3" }, { diskAdded: "-1" }, { diskRemoved: "-1" }, { cost: 4100 }, { cpuNs: 12 }, { netBytes: "1e3" }, { cost: " 5" }])
        assert.deepEqual(ways.billOf(inBlock({ billed: Object.assign({}, BILL, bad) })), NOT_HEARD, JSON.stringify(bad));
    assert.deepEqual(ways.billOf(inBlock({ billed: "1234" })), NOT_HEARD);
    // A row the network named no block for has no bill at all, whatever is on it.
    assert.equal(ways.billOf(row({ state: "sent" })), null);
    assert.equal(ways.billOf(row({ state: "accepted", answer: { at: NOW, status: 200 }, billed: BILL })), null);
    assert.equal(ways.billOf(row({ state: "not-in", answer: { at: NOW, status: 500, error: "no" }, billShared: { bills: 2, sent: 2 } })), null);
});

test("every i links to a part of the write-up that is there, and the write-up's numbers are the supervisor's", () => {
    const page = readFileSync(join(__dirname, "../site/js/app.js"), "utf8");
    const parts = [...page.matchAll(/\["(how-[a-z]+)", "/g)].map((m) => m[1]);
    assert.ok(parts.length >= 4);
    for (const [key, said] of Object.entries(ways.TIPS)) {
        assert.ok(parts.includes(said.to), `${key} -> ${said.to}`);
        assert.ok(said.text.length <= 100 && said.text.endsWith("."), key);
    }
    for (const link of [...page.matchAll(/#\/how\/(how-[a-z]+)/g)].map((m) => m[1])) assert.ok(parts.includes(link), link);
    // "A transaction of up to 1 MiB is kept whole.": what the supervisor keeps.
    const kept = readFileSync(join(__dirname, "../../Supervisor/ui/src/host/signed-rows.ts"), "utf8");
    // "half of its id": what is remembered of every transaction is the first 32 of its id's 64 hex digits.
    assert.equal(ways.TIPS.space.text, "What is removed for age or space leaves half of its id and its date.");
    assert.ok(kept.includes("hexToBytes(id.slice(0, 32))"));
    const [, a, b] = kept.match(/export const KEPT_BYTES = (\d+) \* (\d+);/) || [];
    const whole = Number(a) * Number(b);
    assert.ok(whole > 0 && whole % (1024 * 1024) === 0);
    assert.ok(page.includes(`A transaction of up to ${whole / (1024 * 1024)} MiB is kept whole.`));
});

// ---------------------------------------------------------------------
// WHAT THIS DEVICE HOLDS, AND THE TWO SETTINGS (issue 3069).
const MIB = 1024 * 1024;
const SPACE = { bytes: 13002547, rowBytes: 12776659, whole: 1180, pruned: 3, remembered: 9412, lines: 10595, oldest: NOW - 61 * 24 * 3600 * 1000, keepDays: 0, quota: 256 * MIB, ceiling: 1024 * MIB, kept: false };
const supervisor = (file) => readFileSync(join(__dirname, "../../Supervisor/ui/src/host", file), "utf8");
const product = (source, name) => {
    const found = source.match(new RegExp(`export const ${name} = ([0-9* ]+);`));
    assert.ok(found, name);
    return found[1].split("*").reduce((n, part) => n * Number(part), 1);
};

test("how much of a transaction this device holds is said in the supervisor's three words, and nothing is said where it does not say", () => {
    assert.equal(ways.keptOf(row({ holds: "whole" })), "the whole transaction");
    assert.equal(ways.keptOf(row({ holds: "pruned" })), "pruned: each large part as its size and hash");
    assert.equal(ways.keptOf(row({ holds: "names" })), "what it names only");
    for (const holds of [undefined, "", "Whole", "<b>", 1]) assert.equal(ways.keptOf(row({ holds })), "", String(holds));
    // (The three words are the page library's.)
    const library = readFileSync(join(__dirname, "../../CommonApi/common/packages/common-lib/src/messaging/client-plugin.ts"), "utf8");
    assert.ok(library.includes('holds?: "whole" | "pruned" | "names";'));
});

test("an action's large part: its hash, and whether this device still has the bytes", () => {
    const hash = "ab".repeat(32);
    assert.deepEqual(ways.largeOf(row({ holds: "whole" }), { size: 70000, hash }), { words: "A large part, in the bytes below. Its SHA-256:", hash });
    assert.deepEqual(ways.largeOf(row({ holds: "pruned" }), { size: 70000, hash }), { words: "A large part, not kept on this device. Its SHA-256:", hash });
    // (A supervisor that does not say what the row holds: nothing is claimed to be below.)
    assert.equal(ways.largeOf(row(), { size: 70000, hash }).words, "A large part, not kept on this device. Its SHA-256:");
    for (const action of [{ size: 61 }, { size: 61, data: "00" }, { size: 70000, hash: "" }, { size: 70000, hash: 7 }, null, undefined]) assert.equal(ways.largeOf(row({ holds: "pruned" }), action), null, JSON.stringify(action));
});

test("JSON is set out over lines with no number read: twenty digits leave as they came, text keeps its brackets", () => {
    assert.equal(ways.setOut('{"to":"bob","amount":{"value":18446744073709551615},"memo":"a {b}, [c]: \\"d\\""}'), '{\n  "to": "bob",\n  "amount": {\n    "value": 18446744073709551615\n  },\n  "memo": "a {b}, [c]: \\"d\\""\n}');
    assert.equal(ways.setOut('{"list":[1,2,[]],"none":{},"t":true}'), '{\n  "list": [\n    1,\n    2,\n    []\n  ],\n  "none": {},\n  "t": true\n}');
    assert.equal(ways.setOut('{ "a" : 1 ,\n "b" : [ ] }'), '{\n  "a": 1,\n  "b": []\n}');
    assert.equal(ways.setOut("{}"), "{}");
    // (A quote inside a text does not end it: what follows it there is still text, comma, colon, bracket and space.)
    assert.equal(ways.setOut('{"m":"say \\"a, b: c\\" {now} [x]"}'), '{\n  "m": "say \\"a, b: c\\" {now} [x]"\n}');
    // What is not JSON's is given back as it is, never mended.
    for (const text of ['{"a":1', '{"a":"b}', '"a"}', "]", '[1,2]"a']) assert.equal(ways.setOut(text), text, text);
});

test("an action's arguments: JSON only as the reader read it, else the bytes with the reason, else why there are none; a large part is left to its own line", () => {
    const sent = row({ holds: "whole" });
    const small = { service: "tokens", method: "credit", size: 2, data: "0a00" };
    assert.deepEqual(ways.argumentsOf(sent, small, { read: true, json: '{"to":"bob"}' }), { json: '{\n  "to": "bob"\n}', note: "as the service's schema reads them today" });
    // Not read: the bytes as they are and the reader's reason; never a JSON.
    for (const why of ["The service publishes no schema, so its arguments cannot be read.", 'The service\'s schema has no action "credit".', 'The arguments do not read as the schema\'s "credit": too short']) assert.deepEqual(ways.argumentsOf(sent, small, { read: false, why }), { hex: "0a00", why });
    assert.deepEqual(ways.argumentsOf(sent, small, { read: false }), { hex: "0a00", why: "The arguments were not read." });
    assert.deepEqual(ways.argumentsOf(sent, small, undefined), { hex: "0a00", why: "The service's schema is being read." });
    // (An action with no bytes of arguments is read as any other.)
    assert.deepEqual(ways.argumentsOf(sent, { ...small, size: 0, data: "" }, { read: true, json: "{}" }), { json: "{}", note: "as the service's schema reads them today" });
    // A reading that does not say `read: true` is not one, whatever else it carries.
    assert.deepEqual(ways.argumentsOf(sent, small, { json: '{"to":"bob"}' }), { hex: "0a00", why: "The arguments were not read." });
    assert.deepEqual(ways.argumentsOf(sent, small, { read: "yes", json: '{"to":"bob"}' }), { hex: "0a00", why: "The arguments were not read." });
    // No bytes were handed: this device does not have them, or the transaction could not be read.
    const bare = { service: "tokens", method: "credit", size: 61 };
    assert.deepEqual(ways.argumentsOf(row({ holds: "names" }), bare, { read: true, json: "{}" }), { why: "Not shown: not kept on this device." });
    assert.deepEqual(ways.argumentsOf(row({ unread: "the bytes are not a signed transaction" }), bare, undefined), { why: "Not shown: the bytes could not be read." });
    // A large part has its own line (its size and hash): nothing more is said of it, read or not.
    const large = { service: "sites", method: "storeSys", size: 70000, hash: "ab".repeat(32) };
    for (const holds of ["whole", "pruned"]) for (const reading of [undefined, { read: true, json: "{}" }]) assert.equal(ways.argumentsOf(row({ holds }), large, reading), null);
});

test("arguments read by a schema this browser kept say so, and since when; that today's could not be had is one more sentence", () => {
    const sent = row({ holds: "whole" });
    const small = { service: "tokens", method: "credit", size: 2, data: "0a00" };
    const json = '{\n  "to": "bob"\n}';
    // Kept earlier today, earlier this year, in another year: the time as a row's time is written.
    assert.deepEqual(ways.argumentsOf(sent, small, { read: true, json: '{"to":"bob"}', kept: new Date(2026, 11, 19, 9, 5).getTime() }, NOW), { json, note: "as the schema kept in this browser reads them · kept 09:05", kept: true });
    assert.equal(ways.argumentsOf(sent, small, { read: true, json: "{}", kept: new Date(2026, 11, 3, 14, 2).getTime() }, NOW).note, "as the schema kept in this browser reads them · kept 3 Dec 14:02");
    assert.equal(ways.argumentsOf(sent, small, { read: true, json: "{}", kept: new Date(2025, 0, 31, 23, 59).getTime() }, NOW).note, "as the schema kept in this browser reads them · kept 31 Jan 2025");
    // Today's was asked for and could not be had: the kept reading stays, with why.
    assert.deepEqual(ways.argumentsOf(sent, small, { read: true, json: '{"to":"bob"}', kept: new Date(2026, 11, 19, 9, 5).getTime(), notAsked: "the node did not answer" }, NOW), {
        json,
        note: "as the schema kept in this browser reads them · kept 09:05",
        kept: true,
        notAsked: "Today's schema could not be asked for: the node did not answer",
    });
    // Without a time it is no kept reading: it is today's, and nothing is said of asking.
    for (const kept of [undefined, null, "1000", true]) assert.deepEqual(ways.argumentsOf(sent, small, { read: true, json: '{"to":"bob"}', kept, notAsked: "x" }, NOW), { json, note: "as the service's schema reads them today" });
    // What was not read is not read, kept or not.
    assert.deepEqual(ways.argumentsOf(sent, small, { read: false, why: "The bytes do not fit.", kept: 1000 }, NOW), { hex: "0a00", why: "The bytes do not fit." });
    // The two "i"s: one for each schema a reading can be by.
    assert.equal(ways.TIPS.read.text, "Read with the schema the service publishes today. It may have published another since this was sent.");
    assert.equal(ways.TIPS.kept.text, "Read with the schema this browser kept. The service may have published another since.");
});

test("a size is cut, never rounded up into the next unit", () => {
    const cases = [[0, "0 bytes"], [1, "1 byte"], [812, "812 bytes"], [1023, "1023 bytes"], [1024, "1.0 KiB"], [1536, "1.5 KiB"], [MIB - 1, "1023.9 KiB"], [MIB, "1.0 MiB"], [13002547, "12.4 MiB"], [1024 * MIB - 1, "1023.9 MiB"], [1024 * MIB, "1.00 GiB"], [1536 * MIB, "1.50 GiB"]];
    for (const [bytes, said] of cases) assert.equal(ways.sizeOf(bytes), said, String(bytes));
    for (const not of [-5, NaN, undefined, "x"]) assert.equal(ways.sizeOf(not), "0 bytes", String(not));
});

test("the choices: the setting in force is always among them, as what it is; a space above the most that may be set here is not offered", () => {
    const names = (choices) => choices.map(([, name]) => name);
    assert.deepEqual(names(ways.keepChoices(0)), ["30 days", "90 days", "1 year", "Always"]);
    assert.deepEqual(names(ways.keepChoices(90)), ["30 days", "90 days", "1 year", "Always"]);
    assert.deepEqual(ways.keepChoices(7), [[7, "7 days"], [30, "30 days"], [90, "90 days"], [365, "1 year"], [0, "Always"]]);
    assert.deepEqual(names(ways.keepChoices(1)), ["1 day", "30 days", "90 days", "1 year", "Always"]);
    assert.deepEqual(names(ways.keepChoices(4000)), ["30 days", "90 days", "1 year", "4,000 days", "Always"]);
    // Where everything is kept there is no most (0), and no limit is offered.
    assert.deepEqual(names(ways.quotaChoices(0, 0)), ["64 MiB", "256 MiB", "1 GiB", "No limit"]);
    assert.deepEqual(ways.quotaChoices(100 * MIB, 0), [[64 * MIB, "64 MiB"], [100 * MIB, "100.0 MiB"], [256 * MIB, "256 MiB"], [1024 * MIB, "1 GiB"], [0, "No limit"]]);
    // In a browser tab: up to the most, and "No limit" is above it.
    assert.deepEqual(names(ways.quotaChoices(256 * MIB, 1024 * MIB)), ["64 MiB", "256 MiB", "1 GiB"]);
    assert.deepEqual(names(ways.quotaChoices(64 * MIB, 256 * MIB)), ["64 MiB", "256 MiB"]);
    // (A setting made where there was no most, seen where there is one: shown as what it is, not as its neighbour.)
    assert.deepEqual(names(ways.quotaChoices(0, 1024 * MIB)), ["64 MiB", "256 MiB", "1 GiB", "No limit"]);
    assert.deepEqual(names(ways.quotaChoices(2048 * MIB, 1024 * MIB)), ["64 MiB", "256 MiB", "1 GiB", "2.00 GiB"]);
    // What a person starts with in a tab, and the most a tab may be set to, are choices: the supervisor's own figures.
    const rows = supervisor("signed-rows.ts");
    const offered = ways.QUOTA_CHOICES.map(([value]) => value);
    assert.ok(offered.includes(product(rows, "TAB_QUOTA")), "TAB_QUOTA");
    assert.ok(offered.includes(product(rows, "TAB_CEILING")), "TAB_CEILING");
    assert.equal(Math.max(...offered), product(rows, "TAB_CEILING"));
});

test("how the dock says it runs is one of its four words or nothing; ONLY \"web\" warns that history may be lost", () => {
    for (const level of ["web", "installed", "light", "full"]) assert.equal(ways.levelOf({ account: "alice", level }), level);
    for (const hello of [null, undefined, {}, { level: "Web" }, { level: "tab" }, { level: 1 }, { level: null }]) assert.equal(ways.levelOf(hello), undefined, JSON.stringify(hello));
    assert.deepEqual(ways.warningOf("web"), { sentence: "In a browser tab, your history may be lost.", more: "Install the app or run a full node to keep it.", press: "Ways to keep it" });
    for (const level of ["installed", "light", "full", undefined, null, "", "Web"]) assert.equal(ways.warningOf(level), null, String(level));
});

test("what this device holds: the figure is all that is counted, the bar is the records' share of the space allowed, and the depths are counted apart", () => {
    const said = ways.spaceOf(SPACE, NOW, "web");
    assert.equal(said.line, "12.4 MiB kept on this device");
    assert.equal(said.used, "12.4 MiB");
    // (The quota is held against the records, not against what is remembered of every transaction.)
    assert.equal(said.share, SPACE.rowBytes / SPACE.quota);
    assert.deepEqual(said.lines, [["Whole", "1,180"], ["Pruned", "3"], ["Hash and date only", "9,412"], ["Oldest", ways.timeOf(SPACE.oldest, NOW)]]);
    assert.equal(ways.spaceOf({ ...SPACE, quota: 0 }, NOW, "web").share, null);
    assert.equal(ways.spaceOf({ ...SPACE, rowBytes: SPACE.quota * 3 }, NOW, "web").share, 1);
    assert.equal(ways.spaceOf({ ...SPACE, rowBytes: 0 }, NOW, "web").share, 0);
    assert.deepEqual(ways.spaceOf({ ...SPACE, oldest: 0 }, NOW, "web").lines[3], ["Oldest", "none"]);
});

test("the storage is spoken of only where somebody said: kept; may be cleared, unless the warning says so already; and NOT KNOWN IS NOT \"may be cleared\"", () => {
    const storage = (kept, level) => (ways.spaceOf(kept === undefined ? (({ kept: _kept, ...rest }) => rest)(SPACE) : { ...SPACE, kept }, NOW, level).lines.find(([label]) => label === "Storage") || [])[1];
    assert.equal(storage(true, "installed"), "kept by this device");
    assert.equal(storage(true, "web"), "kept by this device");
    assert.equal(storage(true, undefined), "kept by this device");
    assert.equal(storage(false, undefined), "this browser may clear it when it is short of space");
    assert.equal(storage(false, "installed"), "this browser may clear it when it is short of space");
    assert.equal(storage(false, "web"), undefined);
    for (const level of ["web", "installed", undefined]) assert.equal(storage(undefined, level), undefined, String(level));
});

test("a change of the settings, before the press: the same is no change; lowering a limit is put to the person by Home; 0, no limit, is the highest, as the supervisor ranks it", () => {
    const from = (keepDays, quota) => ({ ...SPACE, keepDays, quota });
    assert.deepEqual(ways.changeOf(from(30, 100), 30, 100), { same: true, lowers: false, sentence: "" });
    const table = [
        [from(30, 100), 31, 101, false],
        [from(30, 100), 29, 100, true],
        [from(30, 100), 30, 99, true],
        [from(30, 100), 0, 0, false],
        [from(30, 100), 0, 100, false],
        // (One raised, the other as it was: neither is lowered.)
        [from(30, 100), 30, 200, false],
        [from(30, 100), 365, 100, false],
        [from(0, 100), 3650, 100, true],
        [from(30, 0), 30, 1024 * MIB, true],
        [from(30, 100), 365, 50, true],
        [from(30, 100), 7, 0, true],
    ];
    for (const [space, keepDays, quota, lowers] of table) {
        const said = ways.changeOf(space, keepDays, quota);
        assert.deepEqual([said.same, said.lowers], [false, lowers], `${space.keepDays}/${space.quota} -> ${keepDays}/${quota}`);
        assert.equal(said.sentence, lowers ? "Home asks you first, and shows what would be removed." : "Nothing is removed by this.");
    }
    // (The supervisor decides the same way: this page's sentence is a forecast of it, not the rule.)
    const keep = supervisor("signed-keep.ts");
    assert.ok(keep.includes("const rank = (limit: number) => (limit === 0 ? Infinity : limit);"));
    assert.ok(keep.includes("rank(asked.keepDays) < rank(was.keepDays) || rank(asked.quota) < rank(was.quota)"));
});

test("why the settings were not changed: the supervisor's own sentence for a change it refused, and a sentence of the page's for the rest", () => {
    // (The sentences the supervisor hands for a lowering that was not taken are for the app to show.)
    const keep = supervisor("signed-keep.ts");
    for (const sentence of ["Your records are kept as they were.", "You said no a moment ago. Try again in a minute.", "A question about these settings is already open."]) {
        assert.ok(keep.includes(`"${sentence}"`), sentence);
        assert.deepEqual(ways.keepRefusal("refused", sentence), { sentence });
    }
    assert.deepEqual(ways.keepRefusal("refused", ""), { sentence: "The settings were not changed." });
    assert.equal(ways.keepRefusal("refused", "x".repeat(400)).sentence.length, 160);
    assert.deepEqual(ways.keepRefusal("no-leave", "no"), { sentence: "Activity has not been given leave to read what you sent." });
    assert.deepEqual(ways.keepRefusal("another-account", "x"), { sentence: "Sign in to Home to change this." });
    // (The rest is one sentence: this screen shows no more of a fault than that.)
    assert.deepEqual(ways.keepRefusal("unavailable", "the supervisor did not answer"), { sentence: "The settings could not be reached just now." });
    assert.deepEqual(ways.keepRefusal(undefined, undefined), { sentence: "The settings could not be reached just now." });
});

// THE DATA LAYER, run as the page runs it, with a library that records what was asked.
const layer = readFileSync(join(__dirname, "../site/js/data.js"), "utf8");
class RPCError extends Error {
    constructor(status) {
        super(`status ${status}`);
        this.status = status;
    }
}
const run = async ({ top = false, hello = { account: "alice", supervisor: true }, answer, space, keep, improve, schema, reader, store, clock = 0 } = {}) => {
    const asked = [];
    const fetched = [];
    const loaded = [];
    const made = { plugin: 0, ready: 0 };
    const window = { ActivityWays: ways, dispatchEvent: (event) => made.events.push(event.type) };
    made.events = [];
    const library = {
        onlyInHome: () => top,
        account: {
            get ready() {
                ++made.ready;
                return Promise.resolve();
            },
        },
        dock: Object.assign({ ready: Promise.resolve(hello) }, improve ? { improve } : {}),
        RPCError,
        proxyUrl: (service, path) => `proxy:${service}${path}`,
        getText: (url) => {
            fetched.push(url);
            return schema ? schema(url) : Promise.resolve("{}");
        },
        clientPlugin: () => {
            ++made.plugin;
            return {
                signedLog: (account, query) => {
                    asked.push([account, query]);
                    return answer ? answer(query) : Promise.resolve({ rows: [], more: false });
                },
                signedSpace: (...given) => {
                    asked.push(["space", ...given]);
                    return space ? space() : Promise.resolve(SPACE);
                },
                signedKeep: (...given) => {
                    asked.push(["keep", ...given]);
                    return keep ? keep(...given) : Promise.resolve(SPACE);
                },
            };
        },
    };
    // (The page's own reader, js/arguments.js, is built: a stand-in is loaded in its place, and says what it was handed.)
    const __reader = () => {
        loaded.push(1);
        return reader ? reader() : Promise.resolve({ readArgumentsJson: (schema, method, data) => ({ shown: true, json: JSON.stringify({ schema, method, data }) }) });
    };
    // (`store`: this page's own storage, played. Without one the page has none, as where a browser closes it to a page.)
    const context = vm.createContext({ window, __library: library, __reader, Event: class { constructor(type) { this.type = type; } }, Promise, Object, Error, Date: { now: () => clock }, ...(store ? { localStorage: store } : {}) });
    const named = layer.replace(/^import (\{[^}]+\}) from "\/common\/common-lib\.js";$/m, "const $1 = __library;");
    assert.notEqual(named, layer, "the layer imports the network's library, and nothing else");
    const source = named.replace('import("./arguments.js")', "__reader()");
    assert.notEqual(source, named, "the layer loads its own reader by its name");
    assert.equal((layer.match(/^import /gm) || []).length, 1);
    vm.runInContext(`(() => {${source}\n})()`, context);
    return { data: window.ActivityData, asked, made, fetched, loaded };
};
// (What the layer makes is made in its own realm: compared here by what it says, as plain data.)
const plain = (value) => (value === undefined ? undefined : JSON.parse(JSON.stringify(value)));
const shownOf = (promise) => promise.then(() => assert.fail("it was read"), (error) => plain(error.shown));

test("in Home and signed in: the log is asked of the supervisor for that account, fifty rows at a time", async () => {
    const { data, asked, made } = await run({ answer: (query) => Promise.resolve(query.name ? { rows: [{ at: 5, name: "ab", bytes: "00" }], more: false } : { rows: [{ at: 9, name: "x" }], more: true }) });
    assert.deepEqual(made.events, ["activity-data"]);
    assert.equal(await data.who(), "alice");
    assert.deepEqual(plain(await data.rows()), { rows: [{ at: 9, name: "x" }], more: true });
    await data.rows(1234);
    assert.deepEqual(plain(await data.row(5, "ab")), { at: 5, name: "ab", bytes: "00" });
    assert.deepEqual(plain(asked), [["alice", { limit: 50 }], ["alice", { limit: 50, before: 1234 }], ["alice", { at: 5, name: "ab", whole: true }]]);
    assert.equal(made.plugin, 1);
});

test("ONLY THE PERSON'S PRESS is said to Home as a press; a reading that waits on Home's question tells the page", async () => {
    let waits = 0;
    const { data, asked } = await run({
        answer: (query) => {
            if (query.onAsking) query.onAsking();
            return Promise.resolve({ rows: [], more: false });
        },
    });
    await data.rows();
    await data.rows(77);
    await data.rows(undefined, { pressed: false, asking: () => void ++waits });
    await data.rows(undefined, { pressed: true, asking: () => void ++waits });
    await data.rows(undefined, { pressed: "yes" });
    assert.deepEqual(asked.map(([, query]) => query.ask), [undefined, undefined, undefined, true, undefined]);
    assert.equal(waits, 2);
    // The page: the first reading, a reading again, a return to the page and the reading after a change of the
    // settings say no press; one button does.
    const page = readFileSync(join(__dirname, "../site/js/app.js"), "utf8");
    assert.deepEqual([...page.matchAll(/\bload\((false|true)(, true)?\)/g)].map((m) => m[0]).sort(), ["load(false)", "load(false)", "load(false)", "load(false)", "load(false, true)", "load(true)"]);
    assert.match(page, /text: loading \? "Asking…" : "Ask me again", disabled: loading, onclick: \(\) => load\(false, true\)/);
    // And one row is never asked for with a press.
    assert.ok(!/row: \(at, name\) => read\(\{[^}]*ask/.test(layer));
});

test("one row that is not there is null, not a fault", async () => {
    const { data } = await run();
    assert.equal(await data.row(5, "ab"), null);
});

test("a refusal reaches the page as what it shows", async () => {
    const refuse = (code, message) => () => Promise.reject(Object.assign(new Error(message), { code }));
    const none = await shownOf((await run({ answer: refuse("no-leave", "no") })).data.rows());
    assert.equal(none.leave, true);
    const down = await shownOf((await run({ answer: refuse("unavailable", "the supervisor did not answer") })).data.rows());
    assert.deepEqual(down, { sentence: "The log could not be read just now.", detail: "the supervisor did not answer" });
    // (Something thrown that is no error at all is still a sentence.)
    const odd = await shownOf((await run({ answer: () => Promise.reject(undefined) })).data.rows());
    assert.equal(odd.sentence, "The log was not read.");
});

test("not signed in, or Home not carrying: the supervisor is not asked, and the page has its sentence", async () => {
    for (const [hello, sentence] of [
        [{ account: null, supervisor: true }, "Sign in to Home to see what you sent."],
        [{ account: "alice", supervisor: false }, "Home does not pass this app's requests on this page."],
        [null, "Activity opens inside Home."],
    ]) {
        const { data, asked, made } = await run({ hello });
        assert.equal(await data.who(), null);
        assert.deepEqual(await shownOf(data.rows()), { sentence });
        assert.deepEqual(asked, []);
        assert.equal(made.plugin, 0);
    }
});

test("at its own address nothing is asked of anybody: the tab is on its way to Home", async () => {
    const { asked, made } = await run({ top: true });
    await new Promise((resolve) => setImmediate(resolve));
    assert.deepEqual(asked, []);
    assert.equal(made.plugin, 0);
    assert.equal(made.ready, 0);
});

test("what this device holds is asked of the supervisor for the account; a change hands over the two numbers and nothing else, and says when it waits on the person", async () => {
    let waits = 0;
    const { data, asked } = await run({
        keep: (_account, _keep, options) => {
            if (options.onAsking) options.onAsking();
            return Promise.resolve({ ...SPACE, keepDays: 30 });
        },
    });
    assert.deepEqual(plain(await data.space()), SPACE);
    assert.deepEqual(plain(await data.keep({ keepDays: 30, quota: 256 * MIB, account: "bob", extra: true }, { asking: () => void ++waits })), { ...SPACE, keepDays: 30 });
    await data.keep({ keepDays: 0, quota: 0 });
    assert.deepEqual(plain(asked.map((given) => given.slice(0, 3))), [["space", "alice"], ["keep", "alice", { keepDays: 30, quota: 256 * MIB }], ["keep", "alice", { keepDays: 0, quota: 0 }]]);
    assert.equal(waits, 1);
    // (With nothing to tell, nothing is handed to be called.)
    assert.deepEqual(plain(asked[2][3]), {});
});

test("a refusal of the space or of a change reaches the page as its sentence; not signed in, the supervisor is not asked", async () => {
    const refuse = (code, message) => () => Promise.reject(Object.assign(new Error(message), { code }));
    assert.deepEqual(await shownOf((await run({ keep: refuse("refused", "Your records are kept as they were.") })).data.keep({ keepDays: 7, quota: 0 })), { sentence: "Your records are kept as they were." });
    assert.deepEqual(await shownOf((await run({ space: refuse("no-leave", "no") })).data.space()), { sentence: "Activity has not been given leave to read what you sent." });
    assert.equal((await shownOf((await run({ space: () => Promise.reject(undefined) })).data.space())).sentence, "The settings could not be reached just now.");
    const { data, asked, made } = await run({ hello: { account: null, supervisor: true } });
    assert.deepEqual(await shownOf(data.space()), { sentence: "Sign in to Home to see what you sent." });
    assert.deepEqual(await shownOf(data.keep({ keepDays: 7, quota: 0 })), { sentence: "Sign in to Home to see what you sent." });
    assert.deepEqual([asked, made.plugin], [[], 0]);
});

test("how the dock runs is its hello's word; its sheet of the ways to keep history is asked for only where the dock has one", async () => {
    assert.equal(await (await run({ hello: { account: "alice", supervisor: true, level: "web" } })).data.level(), "web");
    assert.equal(await (await run({ hello: { account: "alice", supervisor: true, level: "installed" } })).data.level(), "installed");
    assert.equal(await (await run()).data.level(), undefined);
    assert.equal(await (await run({ hello: { account: "alice", supervisor: true, level: "banana" } })).data.level(), undefined);
    assert.equal((await run()).data.improve, null);
    let shown = 0;
    const { data } = await run({ improve: () => ++shown });
    assert.equal(data.improve(), undefined);
    assert.equal(shown, 1);
});

test("an action's arguments are read with the schema its service publishes: asked of the network once for a service, and only when asked for", async () => {
    const { data, fetched, loaded } = await run({ schema: (url) => Promise.resolve(`{"of":"${url}"}`) });
    await data.rows();
    // (The list needs neither: the reader is not loaded and nothing is fetched until a transaction is looked at.)
    assert.deepEqual([fetched, loaded], [[], []]);
    const read = await data.read("tokens", "credit", "0a00");
    assert.equal(read.read, true);
    assert.deepEqual(JSON.parse(read.json), { schema: { state: "published", text: '{"of":"proxy:packages/schema?service=tokens"}' }, method: "credit", data: "0a00" });
    await data.read("tokens", "debit", "0b");
    await data.read("ex", "order", "0c");
    assert.deepEqual(fetched, ["proxy:packages/schema?service=tokens", "proxy:packages/schema?service=ex"]);
    assert.equal(loaded.length, 1);
    // (A service's name is one value in the address, whatever is in it.)
    await data.read("a b&c=d/e", "x", "00");
    assert.equal(fetched[2], "proxy:packages/schema?service=a%20b%26c%3Dd%2Fe");
});

test("what the reader says is handed on as it is: read with its JSON, or not read with its reason", async () => {
    const said = [{ shown: true, json: '{"to":"bob"}', more: 1 }, { shown: false, why: 'The service\'s schema has no action "credit".' }, { shown: "yes", json: "{}", why: "not said to be shown" }];
    const { data } = await run({ reader: () => Promise.resolve({ readArgumentsJson: () => said.shift() }) });
    assert.deepEqual(plain(await data.read("tokens", "credit", "0a")), { read: true, json: '{"to":"bob"}' });
    assert.deepEqual(plain(await data.read("tokens", "credit", "0a")), { read: false, why: 'The service\'s schema has no action "credit".' });
    // (Only `shown: true` is a reading.)
    assert.deepEqual(plain(await data.read("tokens", "credit", "0a")), { read: false, why: "not said to be shown" });
});

test("a service that publishes no schema is an answer and is not asked again; a schema that could not be asked for is asked again", async () => {
    // (Only the library's own "not found" is the answer "publishes none": another fault that carries that number is a fault.)
    const answers = [() => Promise.reject(new RPCError(404)), () => Promise.reject(new RPCError(500)), () => Promise.reject(Object.assign(new Error("the node did not answer"), { status: 404 })), () => Promise.reject(undefined), () => Promise.resolve("{}")];
    const { data, fetched } = await run({ schema: () => answers.shift()() });
    const schemaOf = async (service) => JSON.parse((await data.read(service, "m", "00")).json).schema;
    assert.deepEqual(await schemaOf("none"), { state: "none" });
    assert.deepEqual(await schemaOf("none"), { state: "none" });
    assert.equal(fetched.length, 1);
    // (A refusal that is not "not found" is not "publishes none".)
    assert.deepEqual(await schemaOf("down"), { state: "failed", why: "status 500" });
    assert.deepEqual(await schemaOf("down"), { state: "failed", why: "the node did not answer" });
    assert.deepEqual(await schemaOf("down"), { state: "failed", why: "undefined" });
    assert.deepEqual(await schemaOf("down"), { state: "published", text: "{}" });
    assert.deepEqual(await schemaOf("down"), { state: "published", text: "{}" });
    assert.equal(fetched.length, 5);
});

// THE KEPT SCHEMAS (gofractally/psibase#3176): the page's own storage, played as a list of names and texts.
const storage = (held = [], refuses = {}) => {
    const kept = new Map(held);
    return {
        kept,
        getItem: (name) => {
            if (refuses.reading) throw new Error("the storage is closed to this page");
            return kept.has(name) ? kept.get(name) : null;
        },
        setItem: (name, text) => {
            if (refuses.writing) throw new Error("no room");
            kept.set(name, text);
        },
    };
};
const TOKENS = "proxy:packages/schema?service=tokens";

test("the schema the network gave is kept under the service's name, with when; a page opened later reads by it and asks the network nothing", async () => {
    const store = storage();
    const first = await run({ store, clock: 1000, schema: () => Promise.resolve('{"v":1}') });
    // (Asked of the network: the reading is today's, and says nothing of a kept one.)
    assert.deepEqual(plain(await first.data.read("tokens", "credit", "0a")), { read: true, json: JSON.stringify({ schema: { state: "published", text: '{"v":1}' }, method: "credit", data: "0a" }) });
    assert.deepEqual(first.fetched, [TOKENS]);
    // What is kept: the text and the time. Nothing of the action that was looked at.
    assert.deepEqual([...store.kept], [["schema:tokens", '{"text":"{\\"v\\":1}","read":1000}']]);
    // The page opened again, later: another action of that service.
    const later = await run({ store, clock: 5000, schema: () => Promise.resolve('{"v":2}') });
    assert.deepEqual(plain(await later.data.read("tokens", "debit", "0b")), { read: true, json: JSON.stringify({ schema: { state: "published", text: '{"v":1}' }, method: "debit", data: "0b" }), kept: 1000 });
    assert.deepEqual(plain(await later.data.read("tokens", "credit", "0a")).kept, 1000);
    assert.deepEqual(later.fetched, []);
    assert.deepEqual([...store.kept], [["schema:tokens", '{"text":"{\\"v\\":1}","read":1000}']]);
    // Another service is asked for, and kept under its own name, whatever is in the name.
    await later.data.read("a b&c=d/e", "x", "00");
    assert.deepEqual(later.fetched, ["proxy:packages/schema?service=a%20b%26c%3Dd%2Fe"]);
    assert.deepEqual([...store.kept.keys()], ["schema:tokens", "schema:a b&c=d/e"]);
    assert.equal(store.kept.get("schema:a b&c=d/e"), '{"text":"{\\"v\\":2}","read":5000}');
});

test("a kept schema that does not read an action: the network is asked once, what it gives is kept in its place, and that service is read by it from then on", async () => {
    const store = storage([["schema:tokens", ways.schemaToKeep('{"v":1}', 1000)]]);
    // (A reader for which the first schema has the action "credit" and no other; the second has them all.)
    const reader = () => Promise.resolve({ readArgumentsJson: (schema, method) => (schema.text === '{"v":1}' && method !== "credit" ? { shown: false, why: `The service's schema has no action "${method}".` } : { shown: true, json: `${method} by ${schema.text}` }) });
    const { data, fetched } = await run({ store, clock: 7000, reader, schema: () => Promise.resolve('{"v":2}') });
    assert.deepEqual(plain(await data.read("tokens", "credit", "0a")), { read: true, json: 'credit by {"v":1}', kept: 1000 });
    assert.deepEqual(fetched, []);
    assert.deepEqual(plain(await data.read("tokens", "mint", "0b")), { read: true, json: 'mint by {"v":2}' });
    assert.deepEqual(fetched, [TOKENS]);
    assert.deepEqual([...store.kept], [["schema:tokens", ways.schemaToKeep('{"v":2}', 7000)]]);
    // What the kept one did read is read by today's too, now that the network gave it: one schema for a service on a screen.
    assert.deepEqual(plain(await data.read("tokens", "credit", "0a")), { read: true, json: 'credit by {"v":2}' });
    assert.deepEqual(plain(await data.read("tokens", "burn", "0c")), { read: true, json: 'burn by {"v":2}' });
    assert.deepEqual(fetched, [TOKENS]);
});

test("TODAY'S SCHEMA IS ASKED FOR BY THE PERSON'S PRESS: once, and kept in place of the other; where it cannot be had the kept one still reads, and says so", async () => {
    const store = storage([["schema:tokens", ways.schemaToKeep('{"v":1}', 1000)], ["schema:ex", ways.schemaToKeep('{"x":1}', 2000)]]);
    const answers = [() => Promise.reject(new Error("the node did not answer")), () => Promise.resolve('{"v":2}')];
    const { data, fetched } = await run({ store, clock: 9000, schema: () => answers.shift()() });
    const by = async (service) => {
        const said = await data.read(service, "m", "00");
        return [JSON.parse(said.json).schema.text, said.kept, said.notAsked];
    };
    assert.deepEqual(await by("tokens"), ['{"v":1}', 1000, undefined]);
    assert.deepEqual(fetched, []);
    // The press, with the node away: nothing is thrown, and nothing is said back; the reading says it.
    assert.equal(await data.today("tokens"), undefined);
    assert.deepEqual(await by("tokens"), ['{"v":1}', 1000, "the node did not answer"]);
    assert.deepEqual(await by("ex"), ['{"x":1}', 2000, undefined]);
    assert.equal(store.kept.get("schema:tokens"), ways.schemaToKeep('{"v":1}', 1000));
    // Pressed again: asked again, and had.
    await data.today("tokens");
    assert.deepEqual(await by("tokens"), ['{"v":2}', undefined, undefined]);
    assert.equal(store.kept.get("schema:tokens"), ways.schemaToKeep('{"v":2}', 9000));
    // (What the network gave while the page is open is today's: another press asks nothing.)
    await data.today("tokens");
    assert.deepEqual(fetched, [TOKENS, TOKENS]);
    // The other service's kept schema is as it was, and it was never asked for.
    assert.equal(store.kept.get("schema:ex"), ways.schemaToKeep('{"x":1}', 2000));
    assert.deepEqual(await by("ex"), ['{"x":1}', 2000, undefined]);
});

test("only what the network gave is kept: not a schema that could not be asked for, and not the answer that a service publishes none", async () => {
    const store = storage([["schema:gone", ways.schemaToKeep('{"v":1}', 1000)]]);
    const answers = [() => Promise.reject(new RPCError(500)), () => Promise.reject(new RPCError(404)), () => Promise.reject(new RPCError(404))];
    const { data, fetched } = await run({ store, clock: 3000, schema: () => answers.shift()() });
    const schemaOf = async (service) => JSON.parse((await data.read(service, "m", "00")).json).schema;
    assert.deepEqual(await schemaOf("down"), { state: "failed", why: "status 500" });
    assert.deepEqual(await schemaOf("none"), { state: "none" });
    assert.deepEqual([...store.kept.keys()], ["schema:gone"]);
    // A service that published one once and publishes none today: said when today's is asked for, and what this
    // browser kept stays kept (a page opened later reads by it again).
    assert.equal((await data.read("gone", "m", "00")).kept, 1000);
    await data.today("gone");
    assert.deepEqual(await schemaOf("gone"), { state: "none" });
    assert.deepEqual([...store.kept], [["schema:gone", ways.schemaToKeep('{"v":1}', 1000)]]);
    assert.equal(fetched.length, 3);
});

test("what is under a service's name and is not a kept schema is as if none were kept: the network is asked, and what it gives is kept over it", async () => {
    for (const not of ["", "not json", "null", '"text"', "[]", '{"text":5,"read":1000}', '{"text":"{}"}', '{"text":"{}","read":"1000"}', '{"text":"{}","read":null}']) {
        assert.equal(ways.keptSchema(not), null, not);
        const store = storage([["schema:tokens", not]]);
        const { data, fetched } = await run({ store, clock: 4000, schema: () => Promise.resolve('{"v":2}') });
        assert.deepEqual(plain(await data.read("tokens", "credit", "0a")), { read: true, json: JSON.stringify({ schema: { state: "published", text: '{"v":2}' }, method: "credit", data: "0a" }) }, not);
        assert.deepEqual(fetched, [TOKENS], not);
        assert.equal(store.kept.get("schema:tokens"), ways.schemaToKeep('{"v":2}', 4000), not);
    }
    for (const not of [undefined, null, 5, {}]) assert.equal(ways.keptSchema(not), null);
    // What is kept is the text as it was given, whatever it is, and the time; read back as those two and nothing more.
    assert.deepEqual(ways.keptSchema(ways.schemaToKeep('{"a":"\u2028 \\" <b>"}', 1797897005123)), { text: '{"a":"\u2028 \\" <b>"}', read: 1797897005123 });
    assert.deepEqual(ways.keptSchema('{"text":"{}","read":7,"more":true}'), { text: "{}", read: 7 });
});

test("a browser that gives this page no storage, or has no room: every reading is as before, by what the network gives, and nothing is thrown", async () => {
    const TODAY = { read: true, json: JSON.stringify({ schema: { state: "published", text: '{"v":2}' }, method: "credit", data: "0a" }) };
    // Closed to reading and to writing.
    const closed = storage([["schema:tokens", ways.schemaToKeep('{"v":1}', 1000)]], { reading: true, writing: true });
    const one = await run({ store: closed, schema: () => Promise.resolve('{"v":2}') });
    assert.deepEqual(plain(await one.data.read("tokens", "credit", "0a")), TODAY);
    assert.deepEqual(plain(await one.data.read("tokens", "credit", "0a")), TODAY);
    assert.deepEqual(one.fetched, [TOKENS]);
    // No room for what the network gave: read by it all the same; what was kept before stays, for the next time.
    const full = storage([["schema:ex", ways.schemaToKeep('{"x":1}', 2000)]], { writing: true });
    const two = await run({ store: full, schema: () => Promise.resolve('{"v":2}') });
    assert.deepEqual(plain(await two.data.read("tokens", "credit", "0a")), TODAY);
    assert.equal((await two.data.read("ex", "order", "0c")).kept, 2000);
    assert.equal(await two.data.today("tokens"), undefined);
    assert.deepEqual([...full.kept.keys()], ["schema:ex"]);
    // No storage at all (the name is not there): as before.
    const none = await run({ schema: () => Promise.resolve('{"v":2}') });
    assert.deepEqual(plain(await none.data.read("tokens", "credit", "0a")), TODAY);
    assert.equal(await none.data.today("tokens"), undefined);
    assert.deepEqual(none.fetched, [TOKENS]);
});

test("the page's reader could not be loaded: that is said, nothing is thrown, and it is loaded again next time", async () => {
    const tries = [() => Promise.reject(new Error("js/arguments.js was not found")), () => Promise.reject(undefined), () => Promise.resolve({ readArgumentsJson: () => ({ shown: true, json: "{}" }) })];
    const { data, loaded } = await run({ reader: () => tries.shift()() });
    assert.deepEqual(plain(await data.read("tokens", "credit", "0a")), { read: false, why: "The arguments could not be read: js/arguments.js was not found" });
    assert.deepEqual(plain(await data.read("tokens", "credit", "0a")), { read: false, why: "The arguments could not be read: undefined" });
    assert.deepEqual(plain(await data.read("tokens", "credit", "0a")), { read: true, json: "{}" });
    assert.deepEqual(plain(await data.read("tokens", "credit", "0a")), { read: true, json: "{}" });
    assert.equal(loaded.length, 3);
});

test("NOTHING IS SAID OF AN ACTION'S ARGUMENTS BEFORE THE ONE ROW WAS READ, and only its bytes are handed to the reader", () => {
    const page = readFileSync(join(__dirname, "../site/js/app.js"), "utf8");
    assert.equal((page.match(/data\.read\(/g) || []).length, 1);
    assert.match(page, /if \(typeof action\.data === "string"\) data\.read\(action\.service, action\.method, action\.data\)\.then\(show\);/);
    assert.match(page, /loaded \? argumentsView\(row, a, again\) : null,/);
    // TODAY'S SCHEMA IS ASKED FOR ONLY BY THE PERSON'S PRESS on the button beside a reading by a kept one; the
    // transaction is then drawn again, so that every action of that service is read by what the network gave.
    assert.equal((page.match(/data\.today\(/g) || []).length, 1);
    assert.match(page, /const today = \(event\) => \{\s+event\.target\.disabled = true;\s+data\.today\(action\.service\)\.then\(again\);\s+\};/);
    assert.match(page, /shown\.kept \? el\("button", \{ class: "btn", type: "button", text: "Ask for today's", onclick: today \}\) : null,/);
    assert.match(page, /row\.actions\.map\(\(a, i\) => actionLine\(row, a, i, loaded, \(\) => draw\(row, bytes, loaded\)\)\)/);
    assert.match(page, /shown\.note \? el\("span", \{ class: "s" \}, \[el\("span", \{ text: shown\.note \}\), tip\(shown\.kept \? "kept" : "read"\)\]\) : null,/);
    assert.match(page, /shown\.notAsked \? el\("span", \{ class: "s", text: shown\.notAsked \}\) : null,/);
    // The write-up says what is kept and names the button by the words on it.
    assert.ok(page.includes('the first time you open a transaction of that service, and keeps it in this browser.", "After that it reads with the schema it kept, and says since when. It asks the network again when the kept one does not read an action, or when you press \\"Ask for today\'s\\"."'));
    // (The list's own row is drawn first, without its bytes: `loaded` is false for it, and true only for a row the reading handed.)
    assert.match(page, /draw\(found, null, false\);/);
    assert.match(page, /data\.row\(at, name\)\.then\(\(row\) => draw\(row \|\| found, row && row\.bytes, Boolean\(row\)\), \(\) => undefined\);/);
});

test("ONLY THE PERSON'S PRESS ON \"Save\" asks for a change, and only a press asks the dock for its sheet; the space is read after the rows, never before", () => {
    const page = readFileSync(join(__dirname, "../site/js/app.js"), "utf8");
    assert.equal((page.match(/data\.keep\(/g) || []).length, 1);
    assert.match(page, /text: "Save",\s+disabled: true,\s+onclick: \(\) => \{[\s\S]{0,700}data\.keep\(next, \{ asking: waits \}\)/);
    // (A change that is no change, or one while another is being asked, asks nothing.)
    assert.match(page, /if \(change \|\| ways\.changeOf\(space, next\.keepDays, next\.quota\)\.same\) return;/);
    assert.equal((page.match(/data\.improve\(\)/g) || []).length, 1);
    assert.match(page, /text: said\.press, onclick: \(\) => data\.improve\(\)/);
    assert.equal((page.match(/data\.space\(/g) || []).length, 1);
    assert.equal((page.match(/readSpace\(\)/g) || []).length, 1);
    assert.match(page, /shown = null;\s+if \(!earlier\) readSpace\(\);/);
    // (The line under the list leads to the screen that has the settings.)
    assert.match(page, /el\("a", \{ href: "#\/storage", text: ways\.spaceOf\(space, now, level\)\.line \}\)/);
    assert.match(page, /parts\[0\] === "storage" \? storageView\(\) : listView\(\)/);
});

test("a plain press on a link to a place of the page is gone to by the page; any other press is the browser's", () => {
    const plain = { button: 0, metaKey: false, ctrlKey: false, shiftKey: false, altKey: false, defaultPrevented: false };
    assert.deepEqual(ways.placeOf(plain, "#/tx/1700000000000/aa", "#/"), { to: "#/tx/1700000000000/aa", same: false });
    assert.deepEqual(ways.placeOf(plain, "#/", ""), { to: "#/", same: false });
    // (At that place already: nothing is written, the place is drawn again.)
    assert.deepEqual(ways.placeOf(plain, "#/how/how-word", "#/how/how-word"), { to: "#/how/how-word", same: true });
    // A key held, another button, a press something else took already: the browser's own.
    for (const held of ["metaKey", "ctrlKey", "shiftKey", "altKey", "defaultPrevented"]) assert.equal(ways.placeOf({ ...plain, [held]: true }, "#/how/how-word", "#/"), undefined, held);
    for (const button of [1, 2]) assert.equal(ways.placeOf({ ...plain, button }, "#/how/how-word", "#/"), undefined, `button ${button}`);
    // Not a place of this page: nothing of the page's.
    for (const href of ["https://elsewhere.example/", "/other", "#top", "", null, undefined]) assert.equal(ways.placeOf(plain, href, "#/"), undefined, String(href));
    assert.equal(ways.placeOf(undefined, "#/how/how-word", "#/"), undefined);
});
